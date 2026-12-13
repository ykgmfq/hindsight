//! Note segmentation (ADR 0004).
//!
//! A new note starts at a voicing onset, at a pitch change of more than 50 cents held for at
//! least 3 frames, or at an onset-envelope peak inside a voiced stretch (which catches re-bowed
//! repeated pitches). The onset time is traced back to the start of the attack on the fine RMS
//! envelope. Each segment carries its onset, offset, median pitch (over the stable part, ADR 0004) and
//! voiced share.

use super::onset::OnsetEnvelope;
use super::refine::F0Track;
use super::{HOP, SR, frame_seconds};

/// Voiced runs shorter than this many frames are not notes (46 ms).
const MIN_RUN_FRAMES: usize = 4;
/// An unvoiced gap of at most this many frames inside a note is bridged.
const MAX_BRIDGED_GAP: usize = 2;
/// A pitch change must exceed this many cents ...
const PITCH_SPLIT_CENTS: f64 = 50.0;
/// ... and hold for this many frames.
const PITCH_SPLIT_FRAMES: usize = 3;
/// Frames of the current note used as the reference pitch for change detection.
const PITCH_REFERENCE_FRAMES: usize = 8;
/// Smallest note, in frames, between two splits inside a run.
const MIN_NOTE_FRAMES: usize = 5;
/// An envelope peak splits a note only when the fine RMS rises by this factor (+3 dB) within a
/// short window around it: this separates a new bow stroke from vibrato.
const REARTICULATION_RISE: f64 = 1.41;
/// How far before an attack start the search for the preceding minimum reaches.
const ATTACK_LOOK_BACK: f64 = 0.08;
/// How far after the nominal boundary the attack's peak is searched.
const ATTACK_LOOK_AHEAD: f64 = 0.10;
/// An attack must rise by at least this share of its peak, otherwise the boundary is a pitch
/// change in a legato stroke and keeps its nominal time.
const MIN_ATTACK_RISE: f64 = 0.30;
/// The attack starts where the RMS leaves this share of the way from its minimum to its peak.
const ATTACK_START_SHARE: f64 = 0.08;
/// Shortest segment kept.
const MIN_SEGMENT_SECONDS: f64 = 0.05;
/// Segments that are voiced for less than this share are not notes.
const MIN_VOICED_SHARE: f64 = 0.5;

/// A performed note.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Segment {
    /// Start of the attack, in seconds.
    pub onset: f64,
    /// End of the sound, in seconds.
    pub offset: f64,
    /// Median pitch over the stable part, in absolute cents (A4 = 6900).
    pub cents: f64,
    /// Share of the frames inside the note that are voiced.
    pub voiced_share: f64,
}

impl Segment {
    /// Voiced duration in seconds.
    pub fn voiced_seconds(&self) -> f64 {
        (self.offset - self.onset).max(0.0) * self.voiced_share
    }
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n == 0 {
        0.0
    } else if n % 2 == 1 {
        v[n / 2]
    } else {
        0.5 * (v[n / 2 - 1] + v[n / 2])
    }
}

/// Voiced runs `[start, end)` in frames, with short gaps bridged when the pitch is continuous.
fn voiced_runs(f0: &F0Track) -> Vec<(usize, usize)> {
    let n = f0.len();
    let mut raw: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < n {
        if f0.voiced[i] {
            let start = i;
            while i < n && f0.voiced[i] {
                i += 1;
            }
            raw.push((start, i));
        } else {
            i += 1;
        }
    }
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (s, e) in raw {
        if let Some(last) = runs.last_mut() {
            let gap = s - last.1;
            if gap <= MAX_BRIDGED_GAP
                && (f0.cents[s] - f0.cents[last.1 - 1]).abs() < PITCH_SPLIT_CENTS
            {
                last.1 = e;
                continue;
            }
        }
        runs.push((s, e));
    }
    runs.into_iter()
        .filter(|&(s, e)| e - s >= MIN_RUN_FRAMES)
        .collect()
}

/// Median-of-5 smoothing of the voiced pitch inside `[start, end)`.
fn smooth(f0: &F0Track, start: usize, end: usize) -> Vec<f64> {
    (start..end)
        .map(|i| {
            let lo = i.saturating_sub(2).max(start);
            let hi = (i + 3).min(end);
            let mut w: Vec<f64> = (lo..hi)
                .filter(|&j| f0.voiced[j])
                .map(|j| f0.cents[j])
                .collect();
            if w.is_empty() {
                f0.cents[i]
            } else {
                median(&mut w)
            }
        })
        .collect()
}

/// Frames at which a new note starts because the pitch changed.
fn pitch_splits(f0: &F0Track, start: usize, end: usize) -> Vec<usize> {
    let sm = smooth(f0, start, end);
    let at = |f: usize| sm[f - start];
    let mut splits = Vec::new();
    let mut seg_start = start;
    let mut f = start;
    while f < end {
        if f >= seg_start + PITCH_SPLIT_FRAMES && f + PITCH_SPLIT_FRAMES <= end {
            let from = f.saturating_sub(PITCH_REFERENCE_FRAMES).max(seg_start);
            let mut reference: Vec<f64> = (from..f).map(at).collect();
            let r = median(&mut reference);
            let moved = (f..f + PITCH_SPLIT_FRAMES).all(|g| (at(g) - r).abs() > PITCH_SPLIT_CENTS)
                && (f..f + PITCH_SPLIT_FRAMES).all(|g| (at(g) - at(f)).abs() <= PITCH_SPLIT_CENTS);
            if moved {
                splits.push(f);
                seg_start = f;
                f += 1;
                continue;
            }
        }
        f += 1;
    }
    splits
}

/// Min and max of the RMS envelope over `[t0, t1]` (clamped to the envelope).
fn rms_range(env: &OnsetEnvelope, t0: f64, t1: f64) -> (usize, usize) {
    let a = env.rms_index(t0.max(0.0));
    let b = env.rms_index(t1.max(0.0));
    (a.min(b), a.max(b))
}

/// Trace an attack back to its start. `nominal` is the boundary time found from the pitch or
/// voicing, `lower` and `upper` bound the search. Returns the nominal time when there is no
/// energy attack to trace (a legato pitch change).
fn attack_start(env: &OnsetEnvelope, nominal: f64, lower: f64, upper: f64) -> f64 {
    if env.rms.is_empty() {
        return nominal;
    }
    let search_from = lower.max(nominal - 0.03);
    let search_to = upper.min(nominal + ATTACK_LOOK_AHEAD).max(search_from);
    let (a, b) = rms_range(env, search_from, search_to);
    let peak = (a..=b).fold(
        a,
        |best, j| if env.rms[j] > env.rms[best] { j } else { best },
    );
    let level = env.rms[peak];
    if level < 1e-5 {
        return nominal;
    }
    let (m0, _) = rms_range(env, lower.max(nominal - ATTACK_LOOK_BACK), nominal);
    let floor = (m0..=peak)
        .map(|j| env.rms[j])
        .fold(f64::INFINITY, f64::min);
    if level - floor < MIN_ATTACK_RISE * level {
        return nominal;
    }
    let limit = floor + ATTACK_START_SHARE * (level - floor);
    let start = (m0..=peak)
        .rev()
        .find(|&j| env.rms[j] <= limit)
        .unwrap_or(m0);
    OnsetEnvelope::rms_seconds(start)
}

/// True when the fine RMS rises by [`REARTICULATION_RISE`] around `t`, comparing with the
/// minimum since `earliest` (the end of the previous attack).
fn rises_at(env: &OnsetEnvelope, t: f64, earliest: f64) -> bool {
    if env.rms.is_empty() || t - earliest < 0.03 {
        return false;
    }
    let (a, b) = rms_range(env, (t - 0.12).max(earliest), t);
    let before = env.rms[a..=b].iter().copied().fold(f64::INFINITY, f64::min);
    let (c, d) = rms_range(env, t, t + 0.10);
    let after = env.rms[c..=d].iter().copied().fold(0.0, f64::max);
    after > 1e-5 && after >= REARTICULATION_RISE * before
}

/// A nominal note boundary.
struct Boundary {
    time: f64,
    frame: usize,
}

/// Segment the take into performed notes.
pub(crate) fn segment(f0: &F0Track, env: &OnsetEnvelope) -> Vec<Segment> {
    let runs = voiced_runs(f0);
    // Nominal boundaries (frames at which a new note starts), and for each run its end frame.
    let mut bounds: Vec<Boundary> = Vec::new();
    let mut ends: Vec<usize> = Vec::new(); // end frame (exclusive) of the note starting at bounds[i]
    for &(s, e) in &runs {
        let mut starts = vec![s];
        starts.extend(pitch_splits(f0, s, e));
        // Envelope peaks that are real re-articulations inside the run.
        for &p in &env.peaks {
            if p < s + MIN_NOTE_FRAMES || p + MIN_NOTE_FRAMES > e {
                continue;
            }
            if starts.iter().any(|&b| b.abs_diff(p) < MIN_NOTE_FRAMES) {
                continue;
            }
            let previous = starts.iter().copied().filter(|&b| b < p).max().unwrap_or(s);
            if rises_at(env, frame_seconds(p), frame_seconds(previous) + 0.06) {
                starts.push(p);
                starts.sort_unstable();
            }
        }
        starts.sort_unstable();
        for (k, &b) in starts.iter().enumerate() {
            let time = if k == 0 {
                // A voicing onset: the frame time.
                frame_seconds(b)
            } else {
                // A change between frames b - 1 and b.
                frame_seconds(b) - 0.5 * HOP as f64 / SR
            };
            bounds.push(Boundary { time, frame: b });
            ends.push(starts.get(k + 1).copied().unwrap_or(e));
        }
    }

    let mut segments: Vec<Segment> = Vec::new();
    let mut previous_onset = f64::NEG_INFINITY;
    for (i, b) in bounds.iter().enumerate() {
        let end_frame = ends[i];
        let next_nominal = if end_frame == bounds.get(i + 1).map_or(usize::MAX, |n| n.frame) {
            bounds[i + 1].time
        } else {
            f64::INFINITY
        };
        let lower = (previous_onset + 0.05).max(0.0);
        let upper = (next_nominal - 0.02).max(b.time);
        let onset = attack_start(env, b.time, lower.min(b.time), upper).max(0.0);
        previous_onset = onset;

        // The note ends with the sound: the last time the RMS was above 10 % of the note's peak
        // before the voiced stretch ended, or where the next note starts.
        let voiced_end = frame_seconds(end_frame);
        let offset = if next_nominal.is_finite() {
            attack_start(env, next_nominal, onset, f64::INFINITY).max(onset)
        } else {
            let (a, c) = rms_range(env, onset, voiced_end + 0.04);
            let peak = env.rms[a..=c].iter().copied().fold(0.0, f64::max);
            (a..=c)
                .rev()
                .find(|&j| env.rms[j] >= 0.1 * peak)
                .map_or(voiced_end, OnsetEnvelope::rms_seconds)
                .max(onset)
        };
        if offset - onset < MIN_SEGMENT_SECONDS {
            continue;
        }

        // Pitch: median of the voiced frames in the stable part.
        let duration = offset - onset;
        let stable_from = onset + (0.2 * duration).max(0.05);
        let stable_to = offset - 0.1 * duration;
        let in_note = |t: f64| t >= onset && t <= offset;
        let mut stable: Vec<f64> = Vec::new();
        let mut all_voiced: Vec<f64> = Vec::new();
        let (mut frames, mut voiced) = (0usize, 0usize);
        let f_lo = (onset * SR / HOP as f64).floor() as usize;
        let f_hi = ((offset * SR / HOP as f64).ceil() as usize).min(f0.len().saturating_sub(1));
        for f in f_lo..=f_hi {
            let t = frame_seconds(f);
            if !in_note(t) || f >= end_frame.max(b.frame) && f > f_hi {
                continue;
            }
            frames += 1;
            if f0.voiced[f] {
                voiced += 1;
                all_voiced.push(f0.cents[f]);
                if t >= stable_from && t <= stable_to {
                    stable.push(f0.cents[f]);
                }
            }
        }
        if frames == 0 || voiced == 0 {
            continue;
        }
        let share = voiced as f64 / frames as f64;
        if share < MIN_VOICED_SHARE {
            continue;
        }
        let cents = if stable.is_empty() {
            median(&mut all_voiced)
        } else {
            median(&mut stable)
        };
        segments.push(Segment {
            onset,
            offset,
            cents,
            voiced_share: share,
        });
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::super::hz_to_cents;
    use super::super::onset;
    use super::super::pyin::track;
    use super::super::refine::refine;
    use super::super::testutil::{Note, add_noise, render};
    use super::*;

    fn run(x: &[f32]) -> Vec<Segment> {
        let f0 = refine(&track(x));
        let env = onset::analyse(x);
        segment(&f0, &env)
    }

    fn check(notes: &[Note], segs: &[Segment], onset_tol: f64, cents_tol: f64) {
        assert_eq!(
            segs.len(),
            notes.len(),
            "expected {} notes, got {:?}",
            notes.len(),
            segs
        );
        for (n, s) in notes.iter().zip(segs) {
            assert!(
                (s.onset - n.start).abs() <= onset_tol,
                "onset {} vs truth {} (tol {onset_tol})",
                s.onset,
                n.start
            );
            assert!(
                (s.cents - n.cents).abs() <= cents_tol,
                "pitch {} vs truth {}",
                s.cents,
                n.cents
            );
            assert!(s.voiced_share > 0.8);
        }
    }

    #[test]
    fn separated_notes_have_onsets_within_20_ms_and_pitch_within_5_cents() {
        let a = hz_to_cents(220.0);
        let offsets = [0.0, 203.0, -37.0, 396.0, 12.0, -411.0];
        let notes: Vec<Note> = offsets
            .iter()
            .enumerate()
            .map(|(i, &o)| Note::new(0.25 + 0.55 * i as f64, 0.4, a + o))
            .collect();
        let x = render(&notes, 3.8);
        let segs = run(&x);
        check(&notes, &segs, 0.020, 5.0);
        // Onsets are in fact much closer for a clean attack.
        for (n, s) in notes.iter().zip(&segs) {
            assert!((s.onset - n.start).abs() < 0.012, "{} {}", s.onset, n.start);
        }
    }

    #[test]
    fn slow_bowed_attacks_are_traced_to_their_start() {
        let a = hz_to_cents(110.0);
        let notes: Vec<Note> = [0.0, 700.0, 300.0, 900.0]
            .iter()
            .enumerate()
            .map(|(i, &o)| {
                Note::new(0.3 + 0.8 * i as f64, 0.6, a + o)
                    .attack(0.08)
                    .release(0.1)
            })
            .collect();
        let x = render(&notes, 3.8);
        let segs = run(&x);
        check(&notes, &segs, 0.020, 5.0);
    }

    #[test]
    fn legato_pitch_changes_are_split_by_pitch() {
        // No gap, no dip: the notes join at constant amplitude with an instant pitch change.
        let a = hz_to_cents(247.0);
        let notes: Vec<Note> = [0.0, 200.0, 400.0, 200.0, 0.0]
            .iter()
            .enumerate()
            .map(|(i, &o)| {
                Note::new(0.2 + 0.4 * i as f64, 0.4, a + o)
                    .attack(0.001)
                    .release(0.001)
            })
            .collect();
        let x = render(&notes, 2.6);
        let segs = run(&x);
        check(&notes, &segs, 0.020, 5.0);
    }

    #[test]
    fn repeated_pitches_are_split_by_the_envelope() {
        let a = hz_to_cents(196.0);
        let notes: Vec<Note> = (0..6)
            .map(|i| Note::new(0.2 + 0.3 * i as f64, 0.25, a).release(0.025))
            .collect();
        let x = render(&notes, 2.4);
        let segs = run(&x);
        check(&notes, &segs, 0.020, 5.0);
    }

    #[test]
    fn vibrato_does_not_split_a_note_and_the_median_centres_it() {
        let a = hz_to_cents(294.0) + 17.0;
        let notes = [
            Note::new(0.2, 1.2, a).vibrato(35.0),
            Note::new(1.7, 0.8, a + 300.0).vibrato(25.0),
        ];
        let x = render(&notes, 3.0);
        let segs = run(&x);
        check(&notes, &segs, 0.020, 5.0);
    }

    #[test]
    fn noise_does_not_hide_the_notes() {
        let a = hz_to_cents(130.8);
        let notes: Vec<Note> = [0.0, 200.0, 400.0, 500.0]
            .iter()
            .enumerate()
            .map(|(i, &o)| Note::new(0.3 + 0.6 * i as f64, 0.45, a + o))
            .collect();
        let mut x = render(&notes, 3.2);
        add_noise(&mut x, 0.01, 21);
        let segs = run(&x);
        check(&notes, &segs, 0.020, 5.0);
    }

    #[test]
    fn fast_notes_sixteenths_at_120_bpm() {
        // 125 ms per note with 20 ms of release overlapped by the next attack.
        let a = hz_to_cents(261.63);
        let steps = [0.0, 200.0, 400.0, 500.0, 700.0, 500.0, 400.0, 200.0];
        let notes: Vec<Note> = steps
            .iter()
            .enumerate()
            .map(|(i, &o)| {
                Note::new(0.2 + 0.125 * i as f64, 0.105, a + o)
                    .attack(0.015)
                    .release(0.02)
            })
            .collect();
        let x = render(&notes, 1.6);
        let segs = run(&x);
        check(&notes, &segs, 0.020, 5.0);
    }

    #[test]
    fn silence_has_no_notes() {
        assert!(run(&vec![0.0f32; 22_050]).is_empty());
        assert!(run(&[]).is_empty());
    }
}
