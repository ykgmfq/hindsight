//! Performance planner for the analysis and report tests (research R18).
//!
//! `plan` takes a public-API [`Score`] (from `Engine::score(&id, Include::ALL)`, so it has the
//! unfolded events and the notes) and a [`PerformanceSpec`], and produces a [`Performance`]: mono
//! samples plus a serialisable [`Truth`] with, for every played note, the unfolded event, the onset,
//! the true pitch in cents and the true deviation from the reference.
//!
//! The ground truth comes from the spec and from this file only. The reference pitch of a written
//! note is computed here by [`reference`], an independent implementation of research R10
//! ("melodic-pythagorean-a"); nothing in `src/` is called.
//!
//! # Quick start
//!
//! ```ignore
//! let engine = test_engine();
//! let score = import_full(&engine, "scale_g_major.musicxml");
//! // plain take: 96 qpm, small seeded deviations, vibrato, noise
//! let perf = presets::clean(1).perform(&score);
//! let wav = perf.to_temp_wav("clean");          // keep `wav` alive until attach_media returns
//! engine.attach_media(&take.id, &wav.path)?;
//! // perf.truth.notes[i].true_cents, .onset_s, .event_index ...
//! ```
//!
//! # Concepts
//!
//! - **Bars** are numbered from 0 as occurrences in the unfolded playing order (`Anchor::Measure(8)`
//!   is the 9th bar played). In `presets`, bar numbers are 1-based, as printed (`restart_at_bar(1, 9, 2)`).
//! - **Runs** are the stretches of the unfolded score the player plays without a jump. The default is one
//!   run over the whole piece. A restart is two runs, `[Start, stumble)` then `[Measure(8), End)`. A
//!   skip is `[Start, Measure(12))` then `[Measure(16), End)`.
//! - **Pitch** is in cents from A4 = 440 Hz. A played note sounds at
//!   `reference_cents + deviation + tuning_offset` (a wrong note at `reference + 100 * semitones + offset`).
//!   `Truth` records `true_cents` (the sum), `true_deviation_cents` (the per-note deviation the analysis
//!   should report once it has removed the tuning offset) and the offset itself.
//! - **Grace notes** are never played and never count as missed.
//! - **Randomness** (deviation noise, onset jitter) comes from one `ChaCha8Rng` seeded from `spec.seed`,
//!   always drawn in the same order, so changing one parameter never reshuffles the others.
//!
//! # Extending
//!
//! Add a field to [`PerformanceSpec`] (and its `Default`), a `with_*` builder, a function in
//! [`presets`], and use the field in `plan`. The `etude_*` presets (T067) show the pattern: they are
//! `clean` takes with `Deviations::per_pitch` entries ("C#4 is about -18 cents").

use super::synth::{self, Ramp, SynthConfig, TempWav, TempoCurve, Tone, Vibrato};
use hindsight_core::{ExcludedReason, JumpKind, NoteKind, Score, ScoreNote};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

// ----- the reference (research R10), implemented independently of src/ ---------------------------

/// The intonation reference "melodic-pythagorean-a", version 1 (research R10), written again here so
/// the expected values never come from the code under test.
pub mod reference {
    /// Reference name.
    pub const NAME: &str = "melodic-pythagorean-a";
    /// Reference version.
    pub const VERSION: u32 = 1;
    /// Cents added per fifth from A on the line of fifths (3 pure fifths minus 1 octave differ from
    /// equal temperament by about 1.955 cents each).
    pub const CENTS_PER_FIFTH: f64 = 1.955;

    /// Distance in fifths from A for a written spelling: F=-1, C=0, G=1, D=2, A=3, E=4, B=5, plus 7
    /// per sharp (minus 7 per flat), minus 3 so that A is 0.
    pub fn fifths_from_a(step: char, alter: i32) -> i32 {
        let base = match step {
            'F' => -1,
            'C' => 0,
            'G' => 1,
            'D' => 2,
            'A' => 3,
            'E' => 4,
            'B' => 5,
            other => panic!("not a note letter: {other}"),
        };
        base + 7 * alter - 3
    }

    /// Reference pitch in cents from A4 = 440 Hz: equal temperament from the MIDI number plus
    /// 1.955 cents per fifth from A.
    pub fn cents(step: char, alter: i32, midi: i32) -> f64 {
        f64::from(midi - 69) * 100.0 + CENTS_PER_FIFTH * f64::from(fifths_from_a(step, alter))
    }

    /// Offset of the reference from equal temperament, in cents (the R10 examples: C# +7.8, F -7.8).
    pub fn offset_from_et(step: char, alter: i32) -> f64 {
        CENTS_PER_FIFTH * f64::from(fifths_from_a(step, alter))
    }
}

// ----- the spec -------------------------------------------------------------------------------------

/// A place in the unfolded score, used to cut the played path and to place tempo drifts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// Before the first event.
    Start,
    /// After the last event.
    End,
    /// An unfolded event by index (`UnfoldedEvent.index`).
    Event(usize),
    /// The first event of a bar, counted from 0 in the unfolded playing order
    /// (`Unfolded.measure_order`); `End` if the bar has no event.
    Measure(usize),
    /// The `k`-th event (0-based) counted from the first event of bar `bar` (0-based), so
    /// `InMeasure(8, 2)` is the third note of the 9th bar. It may run on into later bars.
    InMeasure(usize, usize),
}

/// A stretch of the unfolded score played without a jump: events from `from` up to, not including, `to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    /// First event played.
    pub from: Anchor,
    /// First event not played.
    pub to: Anchor,
}

impl Run {
    /// A run from `from` to `to`.
    pub fn new(from: Anchor, to: Anchor) -> Run {
        Run { from, to }
    }
}

/// A tempo drift over part of the piece.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drift {
    /// Where the change starts.
    pub from: Anchor,
    /// Where it is complete.
    pub to: Anchor,
    /// Change of tempo in percent; +10 is a 10 % speed-up.
    pub percent: f64,
    /// Keep the new tempo afterwards (true) or snap back to the base tempo (false).
    pub hold: bool,
}

/// A wrong note: the event sounds `semitones` away from the written pitch (never 0). It is applied
/// every time the event is played, and to every note of a double stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrongNote {
    /// Unfolded event.
    pub event: usize,
    /// Distance in semitones, for example +2 or -1.
    pub semitones: i32,
}

/// How a double stop (an event with several simultaneous notes) is played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoubleStops {
    /// All notes sound (the default).
    Both,
    /// Only the lowest note sounds.
    Lowest,
    /// Nothing sounds; the event counts as missed.
    Skip,
}

/// How each note's pitch departs from the reference (and from the tuning offset).
///
/// The deviation of a played note is `explicit + random`. `explicit` is `per_event[event]` if given,
/// else `per_pitch[written name]` (for example "C#4") if given, else `default_cents`. `random` is a
/// seeded Gaussian draw with standard deviation `random_sd_cents`, clipped at `random_clip_cents`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Deviations {
    /// Deviation of every note without a more specific entry.
    pub default_cents: f64,
    /// Standard deviation of the random part (0 = none).
    pub random_sd_cents: f64,
    /// Largest random deviation in either direction.
    pub random_clip_cents: f64,
    /// Deviation by unfolded event index (wins over `per_pitch`).
    pub per_event: BTreeMap<usize, f64>,
    /// Deviation by written pitch name such as "C#4" or "Bb2".
    pub per_pitch: BTreeMap<String, f64>,
}

impl Deviations {
    /// No deviation at all: every note sits exactly on the reference.
    pub fn none() -> Deviations {
        Deviations::default()
    }
    /// Random deviations only: `sd` cents standard deviation, clipped at `clip`.
    pub fn random(sd: f64, clip: f64) -> Deviations {
        Deviations {
            random_sd_cents: sd,
            random_clip_cents: clip,
            ..Deviations::default()
        }
    }
}

/// Everything that defines a performance. All fields are public; start from `Default` (a perfect,
/// noiseless, steady take of the whole piece at 96 qpm) or from a function in [`presets`] and
/// adjust with the `with_*` builders.
#[derive(Debug, Clone)]
pub struct PerformanceSpec {
    /// Seeds the planner's random draws and the synthesiser's noise.
    pub seed: u64,
    /// Samples per second of the generated audio.
    pub sample_rate: u32,
    /// Base tempo in quarter notes per minute.
    pub qpm: f64,
    /// The whole take is out of tune by this many cents from A4 = 440 Hz (`tuning_offset_cents`).
    pub tuning_offset_cents: f64,
    /// The played path. Empty means one run over the whole piece.
    pub runs: Vec<Run>,
    /// Repeat the whole path (as restarts) until the take lasts at least this long: a long take.
    pub repeat_until_s: Option<f64>,
    /// Silence before a backward jump (a restart): the player stops and breathes.
    pub restart_pause_s: f64,
    /// Silence before a forward jump (a skip). Usually 0: the player just carries on.
    pub skip_pause_s: f64,
    /// Extra silence before the first play of an event, by unfolded event index.
    pub pauses_s: BTreeMap<usize, f64>,
    /// Silence at the start of the take.
    pub lead_in_s: f64,
    /// Silence at the end of the take.
    pub tail_s: f64,
    /// Cut the take at this time (0.4 gives the "too short" take).
    pub truncate_s: Option<f64>,
    /// Tempo drifts.
    pub drifts: Vec<Drift>,
    /// Standard deviation of the onset jitter in milliseconds (0 = a metronome).
    pub onset_jitter_ms: f64,
    /// Largest onset jitter in either direction, in milliseconds.
    pub onset_jitter_clip_ms: f64,
    /// Per-note pitch deviations.
    pub deviations: Deviations,
    /// Wrong notes.
    pub wrong_notes: Vec<WrongNote>,
    /// How double stops are played.
    pub double_stops: DoubleStops,
    /// Vibrato on notes at least `vibrato_min_note_s` long.
    pub vibrato: Option<Vibrato>,
    /// Shortest note that gets vibrato.
    pub vibrato_min_note_s: f64,
    /// Silence at the end of every note, so repeated pitches have a clear onset (capped at 20 % of the note).
    pub articulation_gap_s: f64,
    /// RMS level of the white noise in the take.
    pub noise_rms: f64,
    /// Peak level of one tone.
    pub gain: f64,
    /// Relative partial amplitudes, see [`SynthConfig::harmonics`].
    pub harmonics: Vec<f64>,
}

impl Default for PerformanceSpec {
    fn default() -> Self {
        PerformanceSpec {
            seed: 1,
            sample_rate: synth::DEFAULT_SAMPLE_RATE,
            qpm: 96.0,
            tuning_offset_cents: 0.0,
            runs: Vec::new(),
            repeat_until_s: None,
            restart_pause_s: 1.2,
            skip_pause_s: 0.0,
            pauses_s: BTreeMap::new(),
            lead_in_s: 0.6,
            tail_s: 0.6,
            truncate_s: None,
            drifts: Vec::new(),
            onset_jitter_ms: 0.0,
            onset_jitter_clip_ms: 15.0,
            deviations: Deviations::none(),
            wrong_notes: Vec::new(),
            double_stops: DoubleStops::Both,
            vibrato: None,
            vibrato_min_note_s: 0.35,
            articulation_gap_s: 0.03,
            noise_rms: 0.0,
            gain: 0.35,
            harmonics: SynthConfig::default().harmonics,
        }
    }
}

impl PerformanceSpec {
    /// Set the seed.
    pub fn with_seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }
    /// Set the sample rate.
    pub fn with_sample_rate(mut self, sample_rate: u32) -> Self {
        self.sample_rate = sample_rate;
        self
    }
    /// Set the base tempo.
    pub fn with_qpm(mut self, qpm: f64) -> Self {
        self.qpm = qpm;
        self
    }
    /// Set the global tuning offset in cents from A4 = 440 Hz.
    pub fn with_offset(mut self, cents: f64) -> Self {
        self.tuning_offset_cents = cents;
        self
    }
    /// Replace the played path.
    pub fn with_runs(mut self, runs: Vec<Run>) -> Self {
        self.runs = runs;
        self
    }
    /// Restart: play up to (not including) `stumble`, then go back and play on from `restart_at`
    /// to the end. Replaces the path.
    pub fn with_restart(self, stumble: Anchor, restart_at: Anchor) -> Self {
        self.with_runs(vec![
            Run::new(Anchor::Start, stumble),
            Run::new(restart_at, Anchor::End),
        ])
    }
    /// Skipped passage: play up to `skip_from`, then jump forward to `skip_to` and play on to the end.
    /// Replaces the path.
    pub fn with_skip(self, skip_from: Anchor, skip_to: Anchor) -> Self {
        self.with_runs(vec![
            Run::new(Anchor::Start, skip_from),
            Run::new(skip_to, Anchor::End),
        ])
    }
    /// Repeat the path until the take lasts at least `seconds`.
    pub fn with_repeat_until(mut self, seconds: f64) -> Self {
        self.repeat_until_s = Some(seconds);
        self
    }
    /// Cut the take after `seconds`.
    pub fn with_truncate(mut self, seconds: f64) -> Self {
        self.truncate_s = Some(seconds);
        self
    }
    /// Add a tempo drift.
    pub fn with_drift(mut self, from: Anchor, to: Anchor, percent: f64, hold: bool) -> Self {
        self.drifts.push(Drift {
            from,
            to,
            percent,
            hold,
        });
        self
    }
    /// Set the onset jitter (standard deviation in ms; clipped at 2.5 standard deviations).
    pub fn with_jitter_ms(mut self, sd_ms: f64) -> Self {
        self.onset_jitter_ms = sd_ms;
        self.onset_jitter_clip_ms = 2.5 * sd_ms;
        self
    }
    /// Replace the pitch deviations.
    pub fn with_deviations(mut self, deviations: Deviations) -> Self {
        self.deviations = deviations;
        self
    }
    /// Give every note written as `pitch` (such as "C#4") this deviation in cents.
    pub fn with_pitch_deviation(mut self, pitch: &str, cents: f64) -> Self {
        self.deviations.per_pitch.insert(pitch.to_string(), cents);
        self
    }
    /// Give the event this deviation in cents (every time it is played).
    pub fn with_event_deviation(mut self, event: usize, cents: f64) -> Self {
        self.deviations.per_event.insert(event, cents);
        self
    }
    /// Play these events `semitones` away from the written pitch.
    pub fn with_wrong_notes(mut self, wrong: &[(usize, i32)]) -> Self {
        for &(event, semitones) in wrong {
            assert_ne!(
                semitones, 0,
                "a wrong note must differ from the written one"
            );
            self.wrong_notes.push(WrongNote { event, semitones });
        }
        self
    }
    /// Set how double stops are played.
    pub fn with_double_stops(mut self, how: DoubleStops) -> Self {
        self.double_stops = how;
        self
    }
    /// Set or remove the vibrato.
    pub fn with_vibrato(mut self, vibrato: Option<Vibrato>) -> Self {
        self.vibrato = vibrato;
        self
    }
    /// Set the noise level (RMS).
    pub fn with_noise(mut self, rms: f64) -> Self {
        self.noise_rms = rms;
        self
    }
    /// Add silence of `seconds` before the first play of `event`.
    pub fn with_pause_before(mut self, event: usize, seconds: f64) -> Self {
        self.pauses_s.insert(event, seconds);
        self
    }

    /// Plan and render this spec against `score`. Same as [`plan`].
    pub fn perform(&self, score: &Score) -> Performance {
        plan(score, self)
    }
}

// ----- the ground truth -------------------------------------------------------------------------------

/// One note the performer played. All times are seconds from the start of the take.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TruthNote {
    /// Position in `Truth.notes` (notes are in time order, a double stop's notes side by side).
    pub played_index: usize,
    /// The unfolded event this note belongs to.
    pub event_index: Option<usize>,
    /// The score note id.
    pub note_id: Option<String>,
    /// Written pitch name, for example "F#3".
    pub pitch: String,
    /// Which run of the path this note belongs to (0-based; a restart or skip starts a new run).
    pub run_index: usize,
    /// When the attack starts (includes the onset jitter). This is what the analysis must find.
    pub onset_s: f64,
    /// Where the tempo model puts the onset, before the jitter.
    pub scheduled_onset_s: f64,
    /// Length of the tone including its release.
    pub duration_s: f64,
    /// R10 reference of the written note, in cents from A4.
    pub reference_cents: f64,
    /// The sounding centre pitch in cents from A4: `reference + deviation + tuning offset`.
    pub true_cents: f64,
    /// The deviation the analysis should report: `true_cents - tuning offset - reference`. `None` for
    /// a wrong note.
    pub true_deviation_cents: Option<f64>,
    /// The note was played a number of semitones away from the written one.
    pub wrong_pitch: bool,
    /// True when the analysis should measure this note for intonation (a single, correct,
    /// non-ornament, non-harmonic note).
    pub measured: bool,
    /// Why it is not measured: "simultaneous", "ornament", "harmonic" or "wrong_pitch".
    pub excluded: Option<String>,
}

/// A jump in the played path (a restart or a skip).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TruthJump {
    /// `restart` or `skip_forward`.
    pub kind: JumpKind,
    /// Onset of the first note after the jump.
    pub at_s: f64,
    /// Last event played before the jump.
    pub from_event: usize,
    /// First event played after the jump.
    pub to_event: usize,
    /// Index in `Truth.notes` of the first note after the jump.
    pub played_index: usize,
}

/// What actually happened in the generated take.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Truth {
    /// The spec's seed.
    pub seed: u64,
    /// Sample rate of the samples and the WAV.
    pub sample_rate: u32,
    /// Title of the score the performer played (a different piece has a different title).
    pub score_title: String,
    /// Reference name ("melodic-pythagorean-a").
    pub reference: String,
    /// Reference version.
    pub reference_version: u32,
    /// The global tuning offset in cents from A4 = 440 Hz.
    pub tuning_offset_cents: f64,
    /// Base tempo in quarter notes per minute.
    pub qpm: f64,
    /// Length of the take.
    pub duration_s: f64,
    /// Every played note.
    pub notes: Vec<TruthNote>,
    /// Restarts and skips.
    pub jumps: Vec<TruthJump>,
    /// Events of the score that were never played (grace notes excluded), ascending.
    pub missed_event_indices: Vec<usize>,
    /// True for a take with no notes at all.
    pub silent: bool,
}

impl Truth {
    /// Notes the analysis should measure for intonation.
    pub fn measured_notes(&self) -> impl Iterator<Item = &TruthNote> {
        self.notes.iter().filter(|n| n.measured)
    }
    /// Wrong notes.
    pub fn wrong_notes(&self) -> impl Iterator<Item = &TruthNote> {
        self.notes.iter().filter(|n| n.wrong_pitch)
    }
    /// Notes of double stops (count them for `excluded_counts.simultaneous`).
    pub fn simultaneous_notes(&self) -> impl Iterator<Item = &TruthNote> {
        self.notes
            .iter()
            .filter(|n| n.excluded.as_deref() == Some("simultaneous"))
    }
    /// Notes played for an event.
    pub fn notes_of_event(&self, event: usize) -> Vec<&TruthNote> {
        self.notes
            .iter()
            .filter(|n| n.event_index == Some(event))
            .collect()
    }
    /// Number of distinct events played (a restart plays some twice).
    pub fn distinct_events_played(&self) -> usize {
        self.notes
            .iter()
            .filter_map(|n| n.event_index)
            .collect::<HashSet<_>>()
            .len()
    }
    /// Pretty JSON.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("serialise truth")
    }
    /// Read a truth back from JSON (floats may differ in the last digit: serde_json is built without
    /// `float_roundtrip`, so compare with a tolerance).
    pub fn from_json(json: &str) -> Truth {
        serde_json::from_str(json).expect("parse truth")
    }
    /// Write the JSON to a file.
    pub fn write_json(&self, path: &Path) {
        std::fs::write(path, self.to_json()).expect("write truth json");
    }
}

/// A rendered take: samples plus the truth they were made from.
#[derive(Debug, Clone)]
pub struct Performance {
    /// Mono samples in [-1, 1].
    pub samples: Vec<f32>,
    /// Samples per second.
    pub sample_rate: u32,
    /// The ground truth.
    pub truth: Truth,
}

impl Performance {
    /// Length in seconds.
    pub fn duration_s(&self) -> f64 {
        self.samples.len() as f64 / f64::from(self.sample_rate)
    }

    /// Write `<name>.wav` and `<name>.truth.json` into a new temp directory. Keep the returned
    /// [`TempWav`] alive until the engine has copied the file (`attach_media` returns); `wav.path` is
    /// the absolute path to hand over.
    pub fn to_temp_wav(&self, name: &str) -> TempWav {
        let wav = TempWav::write(name, &self.samples, self.sample_rate);
        self.truth
            .write_json(&wav.dir().join(format!("{name}.truth.json")));
        wav
    }

    /// A take with nothing in it: `duration_s` seconds of silence, or of noise at `noise_rms`
    /// (0 gives exact zeros). The truth has no notes and `silent = true`.
    pub fn silent(duration_s: f64, noise_rms: f64, seed: u64) -> Performance {
        let cfg = SynthConfig {
            seed,
            noise_rms,
            ..SynthConfig::default()
        };
        Performance {
            samples: cfg.render(&[], duration_s),
            sample_rate: cfg.sample_rate,
            truth: Truth {
                seed,
                sample_rate: cfg.sample_rate,
                score_title: String::new(),
                reference: reference::NAME.to_string(),
                reference_version: reference::VERSION,
                tuning_offset_cents: 0.0,
                qpm: 0.0,
                duration_s,
                notes: Vec::new(),
                jumps: Vec::new(),
                missed_event_indices: Vec::new(),
                silent: true,
            },
        }
    }
}

// ----- planning -----------------------------------------------------------------------------------------

struct Ev<'a> {
    index: usize,
    occurrence: usize,
    beat: f64,
    dur_beats: f64,
    grace: bool,
    notes: Vec<&'a ScoreNote>,
    /// Beat of the start of the event's bar.
    bar_start_beat: f64,
}

fn resolve(anchor: Anchor, events: &[Ev]) -> usize {
    let n = events.len();
    match anchor {
        Anchor::Start => 0,
        Anchor::End => n,
        Anchor::Event(i) => i.min(n),
        Anchor::Measure(occ) => events.iter().position(|e| e.occurrence >= occ).unwrap_or(n),
        Anchor::InMeasure(occ, k) => events
            .iter()
            .position(|e| e.occurrence >= occ)
            .map_or(n, |p| (p + k).min(n)),
    }
}

fn anchor_beat(anchor: Anchor, events: &[Ev]) -> f64 {
    let i = resolve(anchor, events);
    match anchor {
        Anchor::End => events.last().map_or(0.0, |e| e.beat + e.dur_beats),
        Anchor::Measure(_) => events.get(i).map_or(0.0, |e| e.bar_start_beat),
        _ => events.get(i).map_or(0.0, |e| e.beat),
    }
}

/// Plan the performance `spec` of `score` and render it. `score` must have been fetched with
/// `Include::ALL` (or at least notes and unfolded events).
pub fn plan(score: &Score, spec: &PerformanceSpec) -> Performance {
    let notes = score
        .notes
        .as_ref()
        .expect("score needs notes (Include::ALL)");
    let unfolded = score
        .unfolded
        .as_ref()
        .expect("score needs the unfolded events (Include::ALL)");
    let by_id: HashMap<&str, &ScoreNote> = notes.iter().map(|n| (n.id.as_str(), n)).collect();

    let events: Vec<Ev> = unfolded
        .events
        .iter()
        .map(|e| {
            let ns: Vec<&ScoreNote> = e.note_ids.iter().map(|id| by_id[id.as_str()]).collect();
            let first = ns[0];
            let beat = e.beat.to_f64();
            Ev {
                index: e.index,
                occurrence: e.occurrence,
                beat,
                dur_beats: ns.iter().map(|n| n.duration.to_f64()).fold(0.0, f64::max),
                grace: ns.iter().all(|n| n.kind == NoteKind::Grace),
                bar_start_beat: beat - first.offset.to_f64(),
                notes: ns,
            }
        })
        .collect();

    // Tempo.
    let max_beat = events.last().map_or(0.0, |e| e.beat + e.dur_beats) + 1.0;
    let ramps: Vec<Ramp> = spec
        .drifts
        .iter()
        .map(|d| Ramp {
            from_beat: anchor_beat(d.from, &events),
            to_beat: anchor_beat(d.to, &events),
            percent: d.percent,
            hold: d.hold,
        })
        .collect();
    let curve = TempoCurve::new(spec.qpm, ramps, max_beat);

    // Path.
    let runs: Vec<Run> = if spec.runs.is_empty() {
        vec![Run::new(Anchor::Start, Anchor::End)]
    } else {
        spec.runs.clone()
    };
    let resolved: Vec<(usize, usize)> = runs
        .iter()
        .map(|r| (resolve(r.from, &events), resolve(r.to, &events)))
        .filter(|(a, b)| a < b)
        .collect();

    let mut rng = ChaCha8Rng::seed_from_u64(spec.seed ^ 0x9E37_79B9_7F4A_7C15);
    let mut tones: Vec<Tone> = Vec::new();
    let mut truth_notes: Vec<TruthNote> = Vec::new();
    let mut jumps: Vec<TruthJump> = Vec::new();
    let mut played_events: HashSet<usize> = HashSet::new();
    let mut paused: HashSet<usize> = HashSet::new();
    let wrong: HashMap<usize, i32> = spec
        .wrong_notes
        .iter()
        .map(|w| (w.event, w.semitones))
        .collect();
    let jitter_clip = spec.onset_jitter_clip_ms / 1000.0;

    let mut clock = spec.lead_in_s;
    let mut run_index = 0usize;
    let mut prev_last_event: Option<usize> = None;
    let mut pass = 0usize;
    'passes: loop {
        for &(a, b) in &resolved {
            // Events of this run that are played (grace notes never are).
            let evs: Vec<&Ev> = events[a..b].iter().filter(|e| !e.grace).collect();
            if evs.is_empty() {
                continue;
            }
            let first = evs[0];
            let backward = prev_last_event.is_some_and(|p| first.index <= p);
            let mut onset0 = clock;
            if prev_last_event.is_some() {
                onset0 += if backward {
                    spec.restart_pause_s
                } else {
                    spec.skip_pause_s
                };
            }
            let mut shift = onset0 - curve.seconds_at(first.beat);
            let jump_note_index = truth_notes.len();
            let mut first_onset = 0.0;
            for (k, ev) in evs.iter().enumerate() {
                if let Some(p) = spec.pauses_s.get(&ev.index)
                    && paused.insert(ev.index)
                {
                    shift += p;
                }
                let sched = shift + curve.seconds_at(ev.beat);
                let dur_s = curve.seconds_between(ev.beat, ev.beat + ev.dur_beats);
                // Drawn for every played event, in the same order, whatever the spec.
                let jitter = synth::gaussian(&mut rng, spec.onset_jitter_ms / 1000.0)
                    .clamp(-jitter_clip, jitter_clip);
                let onset = (sched + jitter).max(0.0);
                if k == 0 {
                    first_onset = onset;
                }
                let gap = spec.articulation_gap_s.min(0.2 * dur_s);
                let tone_dur = (dur_s - gap).max(0.05);
                played_events.insert(ev.index);
                clock = sched + dur_s;

                let mut sounding: Vec<&ScoreNote> = ev.notes.clone();
                if sounding.len() > 1 {
                    match spec.double_stops {
                        DoubleStops::Both => {}
                        DoubleStops::Lowest => {
                            sounding.sort_by_key(|n| n.pitch.midi);
                            sounding.truncate(1);
                        }
                        DoubleStops::Skip => {
                            played_events.remove(&ev.index);
                            sounding.clear();
                        }
                    }
                }
                for note in sounding {
                    let reference_cents = reference::cents(
                        note.pitch.step.letter(),
                        note.pitch.alter,
                        note.pitch.midi,
                    );
                    let explicit = spec
                        .deviations
                        .per_event
                        .get(&ev.index)
                        .or_else(|| spec.deviations.per_pitch.get(&note.pitch.name))
                        .copied()
                        .unwrap_or(spec.deviations.default_cents);
                    let random = synth::gaussian(&mut rng, spec.deviations.random_sd_cents).clamp(
                        -spec.deviations.random_clip_cents,
                        spec.deviations.random_clip_cents,
                    );
                    let deviation = explicit + random;
                    let semitones = wrong.get(&ev.index).copied();
                    let (true_cents, true_dev) = match semitones {
                        Some(s) => (
                            reference_cents + 100.0 * f64::from(s) + spec.tuning_offset_cents,
                            None,
                        ),
                        None => (
                            reference_cents + deviation + spec.tuning_offset_cents,
                            Some(deviation),
                        ),
                    };
                    let excluded = if semitones.is_some() {
                        Some("wrong_pitch".to_string())
                    } else if note.kind == NoteKind::Simultaneous {
                        Some("simultaneous".to_string())
                    } else {
                        match note.measure_excluded_reason {
                            Some(ExcludedReason::Ornament) => Some("ornament".to_string()),
                            Some(ExcludedReason::Harmonic) => Some("harmonic".to_string()),
                            None => None,
                        }
                    };
                    let vibrato = if tone_dur >= spec.vibrato_min_note_s {
                        spec.vibrato
                    } else {
                        None
                    };
                    tones.push(
                        Tone::new(onset, tone_dur, true_cents)
                            .with_gain(spec.gain)
                            .with_vibrato(vibrato),
                    );
                    truth_notes.push(TruthNote {
                        played_index: truth_notes.len(),
                        event_index: Some(ev.index),
                        note_id: Some(note.id.clone()),
                        pitch: note.pitch.name.clone(),
                        run_index,
                        onset_s: onset,
                        scheduled_onset_s: sched,
                        duration_s: tone_dur,
                        reference_cents,
                        true_cents,
                        true_deviation_cents: true_dev,
                        wrong_pitch: semitones.is_some(),
                        measured: excluded.is_none(),
                        excluded,
                    });
                }
            }
            // Jump classification: a restart goes back to (or before) the last event played; a
            // skip leaves at least one real event out.
            if let Some(prev) = prev_last_event {
                let kind = if first.index <= prev {
                    Some(JumpKind::Restart)
                } else if events[prev + 1..first.index].iter().any(|e| !e.grace) {
                    Some(JumpKind::SkipForward)
                } else {
                    None
                };
                if let Some(kind) = kind {
                    jumps.push(TruthJump {
                        kind,
                        at_s: first_onset,
                        from_event: prev,
                        to_event: first.index,
                        played_index: jump_note_index,
                    });
                }
            }
            prev_last_event = evs.last().map(|e| e.index);
            run_index += 1;
        }
        pass += 1;
        match spec.repeat_until_s {
            Some(target) if clock < target && pass < 10_000 && !resolved.is_empty() => {
                continue 'passes;
            }
            _ => break,
        }
    }

    // Render.
    let tones_end = tones
        .iter()
        .map(|t| t.start_s + t.duration_s)
        .fold(0.0, f64::max);
    let mut duration_s = tones_end + spec.tail_s;
    if let Some(cut) = spec.truncate_s {
        duration_s = cut;
        tones.retain(|t| t.start_s < cut);
        truth_notes.retain(|n| n.onset_s < cut);
        jumps.retain(|j| j.at_s < cut);
        played_events = truth_notes.iter().filter_map(|n| n.event_index).collect();
    }
    let cfg = SynthConfig {
        sample_rate: spec.sample_rate,
        seed: spec.seed,
        noise_rms: spec.noise_rms,
        harmonics: spec.harmonics.clone(),
    };
    let samples = cfg.render(&tones, duration_s);

    let missed: Vec<usize> = events
        .iter()
        .filter(|e| !e.grace && !played_events.contains(&e.index))
        .map(|e| e.index)
        .collect();
    Performance {
        samples,
        sample_rate: spec.sample_rate,
        truth: Truth {
            seed: spec.seed,
            sample_rate: spec.sample_rate,
            score_title: score.summary.title.clone(),
            reference: reference::NAME.to_string(),
            reference_version: reference::VERSION,
            tuning_offset_cents: spec.tuning_offset_cents,
            qpm: spec.qpm,
            duration_s,
            silent: truth_notes.is_empty(),
            notes: truth_notes,
            jumps,
            missed_event_indices: missed,
        },
    }
}

// ----- presets ----------------------------------------------------------------------------------------------

/// Ready-made specs for the analysis and report tests. Each returns a [`PerformanceSpec`] you can
/// still adjust (`presets::clean(3).with_qpm(72.0)`), then `.perform(&score)`.
///
/// "Bar" arguments here are 1-based, as printed, counted in the unfolded playing order.
pub mod presets {
    use super::*;

    /// A realistic clean take of the whole piece, quickstart scenario 3.1: 96 qpm, per-note random
    /// deviations (sd 2 cents, at most 4), onset jitter (sd 6 ms, at most 15 ms), vibrato of 10
    /// cents at 5.5 Hz on notes of 0.35 s and more, a little noise.
    pub fn clean(seed: u64) -> PerformanceSpec {
        PerformanceSpec {
            seed,
            onset_jitter_ms: 6.0,
            onset_jitter_clip_ms: 15.0,
            deviations: Deviations::random(2.0, 4.0),
            vibrato: Some(Vibrato::default()),
            noise_rms: 0.002,
            ..PerformanceSpec::default()
        }
    }

    /// Scenario 3.2, restart: the performer plays bars 1 to `bar - 1` and the first `stumble_events`
    /// events of bar `bar`, stops, and starts again from the beginning of bar `bar`. The truth has
    /// one `restart` jump whose `to_event` is the first event of `bar`.
    pub fn restart_at_bar(seed: u64, bar: usize, stumble_events: usize) -> PerformanceSpec {
        clean(seed).with_restart(
            Anchor::InMeasure(bar - 1, stumble_events),
            Anchor::Measure(bar - 1),
        )
    }

    /// Scenario 3.2, skip: bars `first_bar..=last_bar` are not played.
    pub fn skip_bars(seed: u64, first_bar: usize, last_bar: usize) -> PerformanceSpec {
        clean(seed).with_skip(Anchor::Measure(first_bar - 1), Anchor::Measure(last_bar))
    }

    /// Scenario 3.3: the given events (unfolded indices) sound a wrong pitch, alternating +2, -1, +1,
    /// -2, +3 semitones.
    pub fn wrong_notes(seed: u64, events: &[usize]) -> PerformanceSpec {
        const STEPS: [i32; 5] = [2, -1, 1, -2, 3];
        let wrong: Vec<(usize, i32)> = events
            .iter()
            .enumerate()
            .map(|(i, &e)| (e, STEPS[i % STEPS.len()]))
            .collect();
        clean(seed).with_wrong_notes(&wrong)
    }

    /// Scenarios 3.4: a clean take that is `cents` out of tune as a whole (-35, +140, -140 ...).
    pub fn tuned(seed: u64, cents: f64) -> PerformanceSpec {
        clean(seed).with_offset(cents)
    }

    /// Scenario 3.5: a clean take where the double stops sound in full (the default). Use with
    /// `double_stops.musicxml`.
    pub fn double_stops(seed: u64) -> PerformanceSpec {
        clean(seed).with_double_stops(DoubleStops::Both)
    }

    /// A clean take whose tempo changes by `percent` over the bars `first_bar..=last_bar` and stays
    /// there until the end (scenario 4.4 uses +10). The deviation noise is small so rhythm tests are
    /// not blurred.
    pub fn drift_over_bars(
        seed: u64,
        first_bar: usize,
        last_bar: usize,
        percent: f64,
    ) -> PerformanceSpec {
        clean(seed).with_drift(
            Anchor::Measure(first_bar - 1),
            Anchor::Measure(last_bar),
            percent,
            false,
        )
    }

    /// Scenario 3.7: take of a different piece. The planner does not care which score it plays, so
    /// the test imports both scores and performs this spec with the OTHER score's `Score`:
    /// `different_piece(1).perform(&other_piece_score)`, then analyses it against the first score.
    pub fn different_piece(seed: u64) -> PerformanceSpec {
        clean(seed)
    }

    /// Scenario 3.8: `seconds` of exact silence (all samples zero).
    pub fn silence(seconds: f64) -> Performance {
        Performance::silent(seconds, 0.0, 0)
    }

    /// Scenario 3.8: `seconds` of low noise and no notes (still `silent` to the engine).
    pub fn quiet_noise(seconds: f64, seed: u64) -> Performance {
        Performance::silent(seconds, 0.0005, seed)
    }

    /// Scenario 3.8: the first 0.4 s of a clean take (it starts after 50 ms, so it holds one note).
    pub fn too_short(seed: u64) -> PerformanceSpec {
        let mut spec = clean(seed).with_truncate(0.4);
        spec.lead_in_s = 0.05;
        spec
    }

    /// A long take (scenario 3.10, and the 5-minute timing case): the piece is played again and
    /// again (each time a restart in the truth) until the take lasts at least `seconds`.
    pub fn long_take(seed: u64, seconds: f64) -> PerformanceSpec {
        clean(seed).with_repeat_until(seconds)
    }

    /// A deliberately perfect take: no deviation, no jitter, no vibrato, no noise. For tests of the
    /// plumbing, where the expected numbers should be exact.
    pub fn perfect(seed: u64) -> PerformanceSpec {
        PerformanceSpec {
            seed,
            ..PerformanceSpec::default()
        }
    }

    // ----- etude_marked.musicxml (User Story 4) --------------------------------------------------

    /// Pitch deviations the `etude_*` presets give (written name, cents): C#4 is the one the report
    /// tests look for (about -18 cents, scenario 4.2). The others are small and distinct.
    pub const ETUDE_C_SHARP_4_CENTS: f64 = -18.0;

    /// A clean take of `etude_marked.musicxml` where every C#4 (ten of them, eight on the A string
    /// right after a shift) is played 18 cents flat, on top of the usual per-note noise (sd 2,
    /// at most 4 cents). Scenario 4.2: several of these seeds make the aggregate.
    pub fn etude_marked(seed: u64) -> PerformanceSpec {
        clean(seed).with_pitch_deviation("C#4", ETUDE_C_SHARP_4_CENTS)
    }

    /// Scenario 4.1: an `etude_marked` take with known deviations for several pitches (C#4 -18,
    /// F#3 +9, G3 -11, B3 +5 cents) and the whole take `offset` cents out of tune.
    pub fn etude_known(seed: u64, offset: f64) -> PerformanceSpec {
        etude_marked(seed)
            .with_pitch_deviation("F#3", 9.0)
            .with_pitch_deviation("G3", -11.0)
            .with_pitch_deviation("B3", 5.0)
            .with_offset(offset)
    }

    /// Scenario 4.4: an `etude_marked` take whose tempo rises by `percent` over bars 5 to 8 (section
    /// B), then returns to the base tempo for section C. Sections A and C stay steady.
    pub fn etude_speedup(seed: u64, percent: f64) -> PerformanceSpec {
        drift_over_bars(seed, 5, 8, percent).with_pitch_deviation("C#4", ETUDE_C_SHARP_4_CENTS)
    }
}
