//! Seeded tone synthesiser for the analysis tests.
//!
//! This module knows nothing about scores. It renders a list of [`Tone`]s (start time, length,
//! pitch in cents from A4 = 440 Hz) into mono `f32` samples: harmonic tones with an ADSR envelope
//! and optional vibrato, plus seeded white noise. It also holds the two timing tools the
//! performance planner needs, a [`TempoCurve`] (tempo drift) and [`gaussian`] (onset jitter).
//!
//! Everything is deterministic: the same [`SynthConfig`] and tones give the same samples, bit for
//! bit. Randomness comes only from `rand_chacha` seeded with `SynthConfig::seed`.
//!
//! Pitch convention: every pitch is `cents` away from A4 = 440 Hz, so A4 is 0, A3 is -1200 and
//! G2 is -2600 (the analysis result's `tuning_offset_cents` and `measured_cents` use the same
//! scale).
//!
//! WAV files are written through `hound` as 16-bit mono PCM into a temp directory ([`TempWav`]).
//! Nothing generated is ever committed (`*.wav` is ignored).

use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use std::f64::consts::{PI, TAU};
use std::path::{Path, PathBuf};

/// Sample rate used unless a spec says otherwise; the engine resamples it.
pub const DEFAULT_SAMPLE_RATE: u32 = 44_100;

/// A4 in hertz.
pub const A4_HZ: f64 = 440.0;

/// Frequency of a pitch given in cents from A4 = 440 Hz.
pub fn cents_to_hz(cents_from_a4: f64) -> f64 {
    A4_HZ * (cents_from_a4 / 1200.0).exp2()
}

/// Cents from A4 = 440 Hz of a frequency.
pub fn hz_to_cents(hz: f64) -> f64 {
    1200.0 * (hz / A4_HZ).log2()
}

/// A standard normal draw scaled by `sd` (Box-Muller). Consumes exactly two uniform draws, so the
/// random stream never depends on `sd`.
pub fn gaussian<R: Rng>(rng: &mut R, sd: f64) -> f64 {
    let u1: f64 = rng.random::<f64>().max(1e-12);
    let u2: f64 = rng.random::<f64>();
    sd * (-2.0 * u1.ln()).sqrt() * (TAU * u2).cos()
}

/// Attack, decay, sustain, release. Times are in seconds, `sustain` is a level in 0..=1.
///
/// The envelope lasts exactly as long as the tone: the release is the last `release_s` of it. When
/// `attack + decay + release` exceeds the tone's length the three times are scaled down together,
/// so short notes (sixteenths) keep their shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Adsr {
    /// Rise from silence to full level (a raised cosine).
    pub attack_s: f64,
    /// Fall from full level to `sustain`.
    pub decay_s: f64,
    /// Level held until the release starts.
    pub sustain: f64,
    /// Fall from `sustain` to silence at the end of the tone.
    pub release_s: f64,
}

impl Default for Adsr {
    /// A bowed-string-like shape: 25 ms attack, 60 ms decay to 85 %, 50 ms release.
    fn default() -> Self {
        Adsr {
            attack_s: 0.025,
            decay_s: 0.06,
            sustain: 0.85,
            release_s: 0.05,
        }
    }
}

impl Adsr {
    /// Envelope level at `t` seconds after the tone's start, for a tone `dur` seconds long.
    pub fn level(&self, t: f64, dur: f64) -> f64 {
        if t < 0.0 || t >= dur {
            return 0.0;
        }
        let total = self.attack_s + self.decay_s + self.release_s;
        let k = if total > dur { dur / total } else { 1.0 };
        let (a, d, r) = (self.attack_s * k, self.decay_s * k, self.release_s * k);
        if t < a {
            0.5 - 0.5 * (PI * t / a).cos()
        } else if t < a + d {
            1.0 - (1.0 - self.sustain) * (t - a) / d
        } else if t < dur - r {
            self.sustain
        } else {
            self.sustain * (dur - t) / r
        }
    }
}

/// Vibrato: a sine pitch modulation around the note's centre pitch, so a note's median pitch stays
/// the requested one. It fades in over `delay_s` so the attack is steady.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vibrato {
    /// Modulation rate in hertz.
    pub rate_hz: f64,
    /// Peak excursion in cents.
    pub depth_cents: f64,
    /// Seconds before the vibrato reaches full depth (it ramps up linearly from the tone's start).
    pub delay_s: f64,
}

impl Default for Vibrato {
    /// 5.5 Hz, plus and minus 10 cents, fully developed after 0.15 s.
    fn default() -> Self {
        Vibrato {
            rate_hz: 5.5,
            depth_cents: 10.0,
            delay_s: 0.15,
        }
    }
}

impl Vibrato {
    /// Pitch offset in cents at `t` seconds after the tone's start.
    pub fn offset_cents(&self, t: f64) -> f64 {
        let ramp = if self.delay_s > 0.0 {
            (t / self.delay_s).min(1.0)
        } else {
            1.0
        };
        self.depth_cents * ramp * (TAU * self.rate_hz * t).sin()
    }
}

/// One tone to render.
#[derive(Debug, Clone, PartialEq)]
pub struct Tone {
    /// When the attack starts, in seconds from the start of the take.
    pub start_s: f64,
    /// Length including the release, in seconds.
    pub duration_s: f64,
    /// Centre pitch in cents from A4 = 440 Hz (fractions allowed).
    pub cents: f64,
    /// Peak level of this tone (the sum of its partials never exceeds it). Default 0.35.
    pub gain: f64,
    /// Optional vibrato.
    pub vibrato: Option<Vibrato>,
    /// Envelope.
    pub adsr: Adsr,
}

impl Tone {
    /// A steady tone with the default envelope and gain 0.35.
    pub fn new(start_s: f64, duration_s: f64, cents: f64) -> Tone {
        Tone {
            start_s,
            duration_s,
            cents,
            gain: 0.35,
            vibrato: None,
            adsr: Adsr::default(),
        }
    }
    /// Set the vibrato.
    pub fn with_vibrato(mut self, v: Option<Vibrato>) -> Tone {
        self.vibrato = v;
        self
    }
    /// Set the gain.
    pub fn with_gain(mut self, gain: f64) -> Tone {
        self.gain = gain;
        self
    }
    /// Set the envelope.
    pub fn with_adsr(mut self, adsr: Adsr) -> Tone {
        self.adsr = adsr;
        self
    }
}

/// Synthesiser settings.
#[derive(Debug, Clone, PartialEq)]
pub struct SynthConfig {
    /// Samples per second.
    pub sample_rate: u32,
    /// Seed of the noise generator.
    pub seed: u64,
    /// RMS level of the added white Gaussian noise (0 = none, so silence is exactly zero).
    pub noise_rms: f64,
    /// Relative amplitudes of partials 1, 2, 3, ... They are normalised to sum to 1, so a tone's
    /// peak is its gain.
    pub harmonics: Vec<f64>,
}

impl Default for SynthConfig {
    /// 44.1 kHz, seed 0, no noise, six partials falling off like a bowed cello.
    fn default() -> Self {
        SynthConfig {
            sample_rate: DEFAULT_SAMPLE_RATE,
            seed: 0,
            noise_rms: 0.0,
            harmonics: vec![1.0, 0.6, 0.4, 0.3, 0.2, 0.12],
        }
    }
}

impl SynthConfig {
    /// Default settings with this seed.
    pub fn seeded(seed: u64) -> SynthConfig {
        SynthConfig {
            seed,
            ..SynthConfig::default()
        }
    }
    /// Only the fundamental (useful for measuring the frequency with a zero-crossing count).
    pub fn pure_sine(mut self) -> SynthConfig {
        self.harmonics = vec![1.0];
        self
    }

    /// Render `tones` into `duration_s` seconds of mono samples. Tones that start after the end are
    /// dropped and tones that run past it are cut. Samples are clamped to [-1, 1].
    pub fn render(&self, tones: &[Tone], duration_s: f64) -> Vec<f32> {
        let sr = self.sample_rate as f64;
        let n = (duration_s * sr).round().max(0.0) as usize;
        let mut buf = vec![0.0f32; n];
        let sum: f64 = self.harmonics.iter().sum();
        let amps: Vec<f64> = self.harmonics.iter().map(|h| h / sum).collect();
        for tone in tones {
            self.render_tone(tone, &amps, &mut buf);
        }
        if self.noise_rms > 0.0 {
            let mut rng = ChaCha8Rng::seed_from_u64(self.seed);
            for s in buf.iter_mut() {
                *s += gaussian(&mut rng, self.noise_rms) as f32;
            }
        }
        for s in buf.iter_mut() {
            *s = s.clamp(-1.0, 1.0);
        }
        buf
    }

    /// Add one tone to `buf`, with the harmonic amplitudes `amps`.
    fn render_tone(&self, tone: &Tone, amps: &[f64], buf: &mut [f32]) {
        let sr = self.sample_rate as f64;
        let first = (tone.start_s * sr).ceil().max(0.0) as usize;
        let last =
            (((tone.start_s + tone.duration_s) * sr).ceil().max(0.0) as usize).min(buf.len());
        if first >= last {
            return;
        }
        let f0 = cents_to_hz(tone.cents);
        let nyquist_guard = 0.45 * sr;
        let mut phase = 0.0f64;
        for (i, out) in buf.iter_mut().enumerate().take(last).skip(first) {
            let t = i as f64 / sr - tone.start_s;
            let cents = tone.vibrato.map_or(0.0, |v| v.offset_cents(t));
            let f = f0 * (cents / 1200.0).exp2();
            phase += TAU * f / sr;
            let mut v = 0.0;
            for (k, a) in amps.iter().enumerate() {
                let partial = (k + 1) as f64;
                if f * partial > nyquist_guard {
                    break;
                }
                v += a * (partial * phase).sin();
            }
            *out += (tone.gain * tone.adsr.level(t, tone.duration_s) * v) as f32;
        }
    }
}

/// A tempo change that ramps linearly with the score beat.
#[derive(Debug, Clone, PartialEq)]
pub struct Ramp {
    /// Beat where the change starts.
    pub from_beat: f64,
    /// Beat where the change is complete.
    pub to_beat: f64,
    /// Total change of tempo in percent: +10 is a 10 % speed-up (`drift_percent` = +10).
    pub percent: f64,
    /// Keep the new tempo after `to_beat` (true) or snap back to the base tempo (false).
    pub hold: bool,
}

/// Tempo as a function of beat (ADR 0009), and the seconds it takes to get there.
///
/// The tempo at a score beat is `base_qpm` times the factor of every [`Ramp`], in quarter notes per
/// minute. Beats are quarter notes from the start of the (unfolded) piece, so a passage played
/// twice after a restart has the same tempo both times, as a drift that belongs to the music would.
#[derive(Debug, Clone)]
pub struct TempoCurve {
    base_qpm: f64,
    ramps: Vec<Ramp>,
    /// Cumulative seconds at beat `i / STEPS_PER_BEAT`.
    table: Vec<f64>,
}

const STEPS_PER_BEAT: f64 = 64.0;

impl TempoCurve {
    /// A curve covering beats `0..=max_beat` (later beats keep the tempo at `max_beat`).
    pub fn new(base_qpm: f64, ramps: Vec<Ramp>, max_beat: f64) -> TempoCurve {
        let mut curve = TempoCurve {
            base_qpm,
            ramps,
            table: Vec::new(),
        };
        let cells = (max_beat.max(0.0) * STEPS_PER_BEAT).ceil() as usize + 1;
        let mut table = Vec::with_capacity(cells + 1);
        table.push(0.0);
        for i in 0..cells {
            let mid = (i as f64 + 0.5) / STEPS_PER_BEAT;
            let prev = table[i];
            table.push(prev + 60.0 / curve.qpm_at(mid) / STEPS_PER_BEAT);
        }
        curve.table = table;
        curve
    }

    /// Constant tempo.
    pub fn constant(base_qpm: f64, max_beat: f64) -> TempoCurve {
        TempoCurve::new(base_qpm, Vec::new(), max_beat)
    }

    /// Tempo at `beat`, in quarter notes per minute.
    pub fn qpm_at(&self, beat: f64) -> f64 {
        let mut q = self.base_qpm;
        for r in &self.ramps {
            let p = r.percent / 100.0;
            let f = if beat <= r.from_beat {
                0.0
            } else if beat < r.to_beat {
                (beat - r.from_beat) / (r.to_beat - r.from_beat)
            } else if r.hold {
                1.0
            } else {
                0.0
            };
            q *= 1.0 + p * f;
        }
        q
    }

    /// Seconds from beat 0 to `beat`.
    pub fn seconds_at(&self, beat: f64) -> f64 {
        let x = beat.max(0.0) * STEPS_PER_BEAT;
        let last = self.table.len() - 1;
        let i = x.floor() as usize;
        if i >= last {
            let extra = (x - last as f64) / STEPS_PER_BEAT;
            return self.table[last] + extra * 60.0 / self.qpm_at(last as f64 / STEPS_PER_BEAT);
        }
        let frac = x - i as f64;
        self.table[i] + frac * (self.table[i + 1] - self.table[i])
    }

    /// Seconds from beat `a` to beat `b`.
    pub fn seconds_between(&self, a: f64, b: f64) -> f64 {
        self.seconds_at(b) - self.seconds_at(a)
    }
}

/// Write mono 16-bit PCM WAV through `hound`.
pub fn write_wav(path: &Path, samples: &[f32], sample_rate: u32) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).expect("create wav");
    for s in samples {
        w.write_sample((s.clamp(-1.0, 1.0) * 32767.0).round() as i16)
            .expect("write sample");
    }
    w.finalize().expect("finalise wav");
}

/// A WAV file in its own temp directory; the directory is deleted when this value is dropped, so
/// keep it alive until the engine has copied the file (`attach_media` copies it).
#[derive(Debug)]
pub struct TempWav {
    dir: tempfile::TempDir,
    /// Absolute path of the WAV file.
    pub path: PathBuf,
}

impl TempWav {
    /// Write `samples` to `<new temp dir>/<name>.wav`.
    pub fn write(name: &str, samples: &[f32], sample_rate: u32) -> TempWav {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join(format!("{name}.wav"));
        write_wav(&path, samples, sample_rate);
        TempWav { dir, path }
    }
    /// The temp directory (to write the truth JSON next to the WAV).
    pub fn dir(&self) -> &Path {
        self.dir.path()
    }
}

impl AsRef<Path> for TempWav {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}
