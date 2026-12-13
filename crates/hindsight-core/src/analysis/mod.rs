//! Offline analysis of completed takes (ADR 0004/0005/0007).
//!
//! Everything here is a pure function of its inputs: single-threaded, f64 math, fixed FFT sizes
//! and no randomness (ADR 0007).

pub(crate) mod align;
pub(crate) mod confidence;
pub(crate) mod digest;
pub(crate) mod onset;
pub mod pipeline;
pub(crate) mod pyin;
pub(crate) mod refine;
pub(crate) mod segment;
pub(crate) mod tuning;

pub(crate) use crate::media::decode::SAMPLE_RATE;

/// The sample rate as a float.
pub(crate) const SR: f64 = SAMPLE_RATE as f64;
/// Analysis hop in samples: pitch frames and onset-envelope frames share it.
pub(crate) const HOP: usize = 256;

/// Absolute cents (MIDI number x 100, so A4 = 440 Hz is 6900) of a frequency.
pub(crate) fn hz_to_cents(hz: f64) -> f64 {
    6900.0 + 1200.0 * (hz / 440.0).log2()
}

/// The frequency of an absolute pitch in cents (used by the synthetic tones of the unit tests).
#[cfg(test)]
pub(crate) fn cents_to_hz(cents: f64) -> f64 {
    440.0 * ((cents - 6900.0) / 1200.0).exp2()
}

/// Time of analysis frame `i` in seconds.
pub(crate) fn frame_seconds(i: usize) -> f64 {
    (i * HOP) as f64 / SR
}

/// Synthetic tones for the unit tests (a minimal harmonic generator with a linear envelope).
#[cfg(test)]
pub(crate) mod testutil {
    use super::{SR, cents_to_hz};

    /// One synthetic note. `start` is the ground-truth onset: the amplitude is zero there and
    /// rises linearly over `attack`.
    #[derive(Clone, Debug)]
    pub struct Note {
        pub start: f64,
        pub dur: f64,
        pub cents: f64,
        pub amp: f64,
        pub attack: f64,
        pub release: f64,
        pub vibrato_cents: f64,
        pub vibrato_hz: f64,
        pub harmonics: usize,
    }

    impl Note {
        /// A note of `dur` seconds at `cents` from `start`, with default envelope and a few
        /// harmonics.
        pub fn new(start: f64, dur: f64, cents: f64) -> Note {
            Note {
                start,
                dur,
                cents,
                amp: 0.3,
                attack: 0.03,
                release: 0.04,
                vibrato_cents: 0.0,
                vibrato_hz: 5.5,
                harmonics: 6,
            }
        }
        /// Set the vibrato depth in cents.
        pub fn vibrato(mut self, cents: f64) -> Note {
            self.vibrato_cents = cents;
            self
        }
        /// Set the attack time in seconds.
        pub fn attack(mut self, secs: f64) -> Note {
            self.attack = secs;
            self
        }
        /// Set the release time in seconds.
        pub fn release(mut self, secs: f64) -> Note {
            self.release = secs;
            self
        }
        /// Set the amplitude.
        pub fn amp(mut self, a: f64) -> Note {
            self.amp = a;
            self
        }
    }

    /// Render the notes into `total` seconds of mono audio at the analysis rate.
    pub fn render(notes: &[Note], total: f64) -> Vec<f32> {
        let n = (total * SR) as usize;
        let mut out = vec![0.0f64; n];
        for note in notes {
            let first = (note.start * SR).floor().max(0.0) as usize;
            let last = (((note.start + note.dur + note.release) * SR).ceil() as usize).min(n);
            let weights: Vec<f64> = (1..=note.harmonics).map(|k| 1.0 / k as f64).collect();
            let norm: f64 = weights.iter().sum();
            let mut phase = 0.0f64;
            for (i, o) in out.iter_mut().enumerate().take(last).skip(first) {
                let t = i as f64 / SR - note.start;
                let env = if t < 0.0 {
                    0.0
                } else if t < note.attack {
                    t / note.attack
                } else if t <= note.dur {
                    1.0
                } else {
                    (1.0 - (t - note.dur) / note.release).max(0.0)
                };
                let cents = note.cents
                    + note.vibrato_cents * (2.0 * std::f64::consts::PI * note.vibrato_hz * t).sin();
                phase += 2.0 * std::f64::consts::PI * cents_to_hz(cents) / SR;
                let tone: f64 = weights
                    .iter()
                    .enumerate()
                    .map(|(k, w)| w * (phase * (k + 1) as f64).sin())
                    .sum();
                *o += note.amp * env * tone / norm;
            }
        }
        out.into_iter().map(|v| v as f32).collect()
    }

    /// A small deterministic generator for noise in tests.
    pub struct Lcg(pub u64);

    impl Lcg {
        /// Uniform in [-1, 1).
        pub fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
        }
    }

    /// Add white noise of the given amplitude.
    pub fn add_noise(x: &mut [f32], amp: f64, seed: u64) {
        let mut g = Lcg(seed);
        for v in x.iter_mut() {
            *v += (amp * g.next()) as f32;
        }
    }
}
