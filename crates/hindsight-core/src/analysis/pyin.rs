//! Probabilistic YIN pitch tracking (Mauch and Dixon 2014), implemented natively (research R6).
//!
//! Settings: FFT frame 2048 samples, hop 256, fmin 50 Hz, fmax 1 800 Hz, 100 thresholds with a
//! Beta(2, 18) prior, a Boltzmann prior over the rank of the troughs, and an HMM over 10-cent
//! pitch bins with voiced and unvoiced states, decoded by Viterbi with a banded (triangular)
//! transition matrix. librosa's defaults are the reference behaviour.
//!
//! The difference function covers an integration window of 1 024 samples and lags up to 441,
//! computed through a 2 048-point real FFT. The analysis window of frame `i` is centred on
//! `i * HOP` for a lag of half the range, so frame times need no correction beyond a few
//! milliseconds. Frame data comes from a reflect-padded copy of the signal.
//!
//! Besides the decoded pitch the tracker exposes, per frame, the YIN troughs it considered
//! ([`Trough`]), which [`super::refine`] uses for the continuous refinement.

use super::{HOP, SR};
use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

/// FFT length, and the frame length of the specification.
pub(crate) const FRAME: usize = 2048;
/// Integration window of the difference function.
const WIN: usize = 1024;
/// Lowest tracked frequency.
pub(crate) const FMIN: f64 = 50.0;
/// Highest tracked frequency.
#[cfg(test)]
pub(crate) const FMAX: f64 = 1800.0;
/// Shortest and longest lag in samples.
const MIN_LAG: usize = 12; // floor(22050 / 1800)
const MAX_LAG: usize = 441; // ceil(22050 / 50)
/// Offset of the difference window's start before the frame time: half of window plus a mid lag.
const WINDOW_LEAD: usize = (WIN + 220) / 2;
/// Samples of reflect padding on each side.
const PAD: usize = WIN;

const N_THRESHOLDS: usize = 100;
const BOLTZMANN: f64 = 2.0;
const NO_TROUGH_PROB: f64 = 0.01;
const SWITCH_PROB: f64 = 0.01;
const BINS_PER_SEMITONE: usize = 10;
/// Half-width in bins of the pitch transition band (librosa: 51 bins wide at this hop).
const BAND: usize = 25;

/// Number of pitch bins: 10 cents each from FMIN to FMAX.
pub(crate) const N_BINS: usize = 621; // floor(120 * log2(1800 / 50)) + 1

/// Frequency of a pitch bin.
pub(crate) fn bin_hz(bin: usize) -> f64 {
    FMIN * (bin as f64 / (12 * BINS_PER_SEMITONE) as f64).exp2()
}

/// One YIN trough of a frame: the lag, and the normalised difference at the lag and its two
/// neighbours (for parabolic interpolation).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Trough {
    /// Integer lag in samples.
    pub lag: usize,
    /// `d'(lag - 1)`, `d'(lag)`, `d'(lag + 1)`.
    pub y: [f64; 3],
}

impl Trough {
    /// The normalised difference at the trough.
    pub fn height(&self) -> f64 {
        self.y[1]
    }

    /// The lag with the parabolic offset applied.
    pub fn refined_lag(&self) -> f64 {
        self.lag as f64 + super::refine::parabolic_shift(self.y)
    }
}

/// The decoded pitch track.
#[derive(Debug, Clone, Default)]
pub(crate) struct PyinTrack {
    /// Whether the Viterbi path is voiced at the frame.
    pub voiced: Vec<bool>,
    /// The observation probability that the frame is voiced.
    pub voiced_prob: Vec<f64>,
    /// Frequency of the decoded pitch bin (0 when unvoiced).
    pub bin_hz: Vec<f64>,
    /// The troughs considered at each frame, by increasing lag.
    pub troughs: Vec<Vec<Trough>>,
}

impl PyinTrack {
    /// Number of frames.
    pub fn len(&self) -> usize {
        self.voiced.len()
    }
}

/// Number of frames for `n` samples: one per hop, the first centred on sample 0.
pub(crate) fn frame_count(n: usize) -> usize {
    if n == 0 { 0 } else { 1 + n / HOP }
}

struct Engine {
    fft: Arc<dyn RealToComplex<f64>>,
    ifft: Arc<dyn realfft::ComplexToReal<f64>>,
    time: Vec<f64>,
    freq_a: Vec<Complex<f64>>,
    freq_b: Vec<Complex<f64>>,
    scratch_f: Vec<Complex<f64>>,
    scratch_i: Vec<Complex<f64>>,
    cum: Vec<f64>,
}

impl Engine {
    fn new() -> Engine {
        let mut planner = RealFftPlanner::<f64>::new();
        let fft = planner.plan_fft_forward(FRAME);
        let ifft = planner.plan_fft_inverse(FRAME);
        Engine {
            time: fft.make_input_vec(),
            freq_a: fft.make_output_vec(),
            freq_b: fft.make_output_vec(),
            scratch_f: fft.make_scratch_vec(),
            scratch_i: ifft.make_scratch_vec(),
            fft,
            ifft,
            cum: vec![0.0; WIN + MAX_LAG + 3],
        }
    }

    /// The cumulative-mean-normalised difference `d'(0..=MAX_LAG + 1)` of the segment, or `None`
    /// for a silent segment.
    fn yin(&mut self, seg: &[f64]) -> Option<Vec<f64>> {
        let used = WIN + MAX_LAG + 2;
        debug_assert!(seg.len() >= used);
        // Prefix sums of the squares, for the energy terms.
        self.cum[0] = 0.0;
        for k in 0..used {
            self.cum[k + 1] = self.cum[k] + seg[k] * seg[k];
        }
        let e0 = self.cum[WIN];
        if e0 / (WIN as f64) < 1e-10 {
            return None; // below -100 dBFS: nothing to track
        }
        // r(tau) = sum_{j<WIN} x[j] x[j + tau], by circular cross-correlation. The longest
        // index is WIN - 1 + MAX_LAG + 1 < FRAME, so nothing wraps.
        self.time[..WIN].copy_from_slice(&seg[..WIN]);
        self.time[WIN..].fill(0.0);
        self.fft
            .process_with_scratch(&mut self.time, &mut self.freq_a, &mut self.scratch_f)
            .ok()?;
        self.time[..used].copy_from_slice(&seg[..used]);
        self.time[used..].fill(0.0);
        self.fft
            .process_with_scratch(&mut self.time, &mut self.freq_b, &mut self.scratch_f)
            .ok()?;
        for (b, a) in self.freq_b.iter_mut().zip(&self.freq_a) {
            *b *= a.conj();
        }
        // The inverse transform requires real DC and Nyquist bins.
        self.freq_b[0].im = 0.0;
        let last = self.freq_b.len() - 1;
        self.freq_b[last].im = 0.0;
        self.ifft
            .process_with_scratch(&mut self.freq_b, &mut self.time, &mut self.scratch_i)
            .ok()?;

        let scale = 1.0 / FRAME as f64;
        let mut d_prime = vec![1.0; MAX_LAG + 2];
        let mut running = 0.0;
        for tau in 1..=MAX_LAG + 1 {
            let energy = self.cum[tau + WIN] - self.cum[tau];
            let d = (e0 + energy - 2.0 * self.time[tau] * scale).max(0.0);
            running += d;
            d_prime[tau] = if running > 0.0 {
                d * tau as f64 / running
            } else {
                1.0
            };
        }
        Some(d_prime)
    }
}

/// `Beta(2, 18)` cumulative distribution (closed form for integer parameters).
fn beta_2_18_cdf(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(19) - 19.0 * x * (1.0 - x).powi(18)
}

/// Probability of each of the 100 thresholds (0.00, 0.01, ... 0.99) under the Beta prior.
fn threshold_weights() -> Vec<f64> {
    (0..N_THRESHOLDS)
        .map(|k| {
            beta_2_18_cdf((k + 1) as f64 / N_THRESHOLDS as f64)
                - beta_2_18_cdf(k as f64 / N_THRESHOLDS as f64)
        })
        .collect()
}

/// Boltzmann prior over the rank of a trough among `n` candidates.
fn boltzmann_pmf(rank: usize, n: usize) -> f64 {
    (1.0 - (-BOLTZMANN).exp()) * (-BOLTZMANN * rank as f64).exp()
        / (1.0 - (-BOLTZMANN * n as f64).exp())
}

/// Probability that each trough is the pitch, summed over the thresholds (pYIN, step 1).
fn trough_probabilities(troughs: &[Trough], weights: &[f64]) -> Vec<f64> {
    let m = troughs.len();
    let mut probs = vec![0.0; m];
    if m == 0 {
        return probs;
    }
    let global_min = troughs.iter().enumerate().fold(0, |best, (i, t)| {
        if t.height() < troughs[best].height() {
            i
        } else {
            best
        }
    });
    for (k, &w) in weights.iter().enumerate() {
        let threshold = k as f64 / N_THRESHOLDS as f64;
        let below = troughs.iter().filter(|t| t.height() < threshold).count();
        if below == 0 {
            probs[global_min] += NO_TROUGH_PROB * w;
            continue;
        }
        let mut rank = 0;
        for (i, t) in troughs.iter().enumerate() {
            if t.height() < threshold {
                probs[i] += w * boltzmann_pmf(rank, below);
                rank += 1;
            }
        }
    }
    probs
}

fn bin_of(hz: f64) -> usize {
    let b = (12 * BINS_PER_SEMITONE) as f64 * (hz / FMIN).log2();
    b.round().clamp(0.0, (N_BINS - 1) as f64) as usize
}

/// The per-frame observation: voiced-bin probabilities (sparse) and the voiced probability.
struct Observation {
    /// `(bin, probability)` sorted by bin.
    voiced: Vec<(usize, f64)>,
    voiced_prob: f64,
}

/// Natural log of the banded transition weights `t(j -> i)` without the row normalisation.
fn band_weights() -> Vec<f64> {
    (0..=2 * BAND)
        .map(|k| {
            let d = k.abs_diff(BAND);
            ((BAND + 1 - d) as f64 / (BAND + 1) as f64).ln()
        })
        .collect()
}

/// `ln` of the row sums of the triangular band, truncated at the ends of the bin range.
fn row_log_norms(weights: &[f64]) -> Vec<f64> {
    (0..N_BINS)
        .map(|j| {
            let lo = j.saturating_sub(BAND);
            let hi = (j + BAND).min(N_BINS - 1);
            (lo..=hi)
                .map(|i| weights[i + BAND - j].exp())
                .sum::<f64>()
                .ln()
        })
        .collect()
}

/// Viterbi over `2 * N_BINS` states (voiced bins, then unvoiced bins).
fn viterbi(obs: &[Observation]) -> Vec<Option<usize>> {
    let n_frames = obs.len();
    let w = band_weights();
    let norm = row_log_norms(&w);
    let ln_stay = (1.0 - SWITCH_PROB).ln();
    let ln_switch = SWITCH_PROB.ln();

    // Backpointers. Voiced targets exist only at candidate bins; unvoiced targets at every bin:
    // one byte each (band offset in the low 7 bits, 0x80 when the source is unvoiced).
    let mut voiced_bp: Vec<Vec<(u16, u8)>> = Vec::with_capacity(n_frames);
    let mut unvoiced_bp: Vec<u8> = vec![0; n_frames * N_BINS];

    let mut dv = vec![f64::NEG_INFINITY; N_BINS];
    let mut du = vec![f64::NEG_INFINITY; N_BINS];
    let mut new_dv = vec![f64::NEG_INFINITY; N_BINS];
    let mut new_du = vec![0.0; N_BINS];
    // Best unvoiced-target source for each bin, per previous frame.
    let mut mu = vec![0.0; N_BINS];
    let mut mu_src = vec![false; N_BINS];

    let ln_unvoiced = |o: &Observation| ((1.0 - o.voiced_prob).max(1e-9) / N_BINS as f64).ln();

    for (f, o) in obs.iter().enumerate() {
        if f == 0 {
            dv.fill(f64::NEG_INFINITY);
            for &(b, p) in &o.voiced {
                dv[b] = p.ln();
            }
            du.fill(ln_unvoiced(o));
            voiced_bp.push(Vec::new());
            continue;
        }
        // Source scores for unvoiced targets: the best of voiced (switch) and unvoiced (stay).
        for j in 0..N_BINS {
            let from_v = dv[j] + ln_switch;
            let from_u = du[j] + ln_stay;
            if from_v > from_u {
                mu[j] = from_v;
                mu_src[j] = false;
            } else {
                mu[j] = from_u;
                mu_src[j] = true;
            }
        }
        // Unvoiced targets.
        let lu = ln_unvoiced(o);
        for i in 0..N_BINS {
            let lo = i.saturating_sub(BAND);
            let hi = (i + BAND).min(N_BINS - 1);
            let mut best = f64::NEG_INFINITY;
            let mut arg = lo;
            for j in lo..=hi {
                let s = mu[j] + w[j + BAND - i] - norm[j];
                if s > best {
                    best = s;
                    arg = j;
                }
            }
            new_du[i] = best + lu;
            unvoiced_bp[f * N_BINS + i] =
                (arg + BAND - i) as u8 | if mu_src[arg] { 0x80 } else { 0 };
        }
        // Voiced targets (candidate bins only).
        new_dv.fill(f64::NEG_INFINITY);
        let mut bps = Vec::with_capacity(o.voiced.len());
        for &(i, p) in &o.voiced {
            let lo = i.saturating_sub(BAND);
            let hi = (i + BAND).min(N_BINS - 1);
            let mut best = f64::NEG_INFINITY;
            let mut arg = lo;
            let mut from_unvoiced = false;
            for j in lo..=hi {
                let tr = w[j + BAND - i] - norm[j];
                let sv = dv[j] + ln_stay + tr;
                let su = du[j] + ln_switch + tr;
                if sv > best {
                    best = sv;
                    arg = j;
                    from_unvoiced = false;
                }
                if su > best {
                    best = su;
                    arg = j;
                    from_unvoiced = true;
                }
            }
            new_dv[i] = best + p.ln();
            bps.push((arg as u16, if from_unvoiced { 1 } else { 0 }));
        }
        voiced_bp.push(bps);
        std::mem::swap(&mut dv, &mut new_dv);
        std::mem::swap(&mut du, &mut new_du);
    }

    // The best final state: voiced bins first, so that ties go to the lowest index.
    let mut best = f64::NEG_INFINITY;
    let mut state = (false, 0usize);
    for (b, &v) in dv.iter().enumerate() {
        if v > best {
            best = v;
            state = (true, b);
        }
    }
    for (b, &v) in du.iter().enumerate() {
        if v > best {
            best = v;
            state = (false, b);
        }
    }

    let mut path = vec![None; n_frames];
    let (mut voiced, mut bin) = state;
    for f in (0..n_frames).rev() {
        path[f] = voiced.then_some(bin);
        if f == 0 {
            break;
        }
        if voiced {
            let idx = obs[f].voiced.partition_point(|&(b, _)| b < bin);
            let (prev, from_unvoiced) = voiced_bp[f][idx];
            voiced = from_unvoiced == 0;
            bin = prev as usize;
        } else {
            let code = unvoiced_bp[f * N_BINS + bin];
            voiced = code & 0x80 == 0;
            bin = bin + usize::from(code & 0x7f) - BAND;
        }
    }
    path
}

/// Track the pitch of mono audio at the analysis sample rate.
pub(crate) fn track(samples: &[f32]) -> PyinTrack {
    let n = samples.len();
    let n_frames = frame_count(n);
    if n_frames == 0 {
        return PyinTrack::default();
    }

    // Reflect-padded copy (mirrors without repeating the edge sample).
    let mut padded = Vec::with_capacity(n + 2 * PAD);
    let at = |i: isize| -> f64 {
        if n == 1 {
            return f64::from(samples[0]);
        }
        let period = 2 * (n as isize - 1);
        let mut m = i.rem_euclid(period);
        if m >= n as isize {
            m = period - m;
        }
        f64::from(samples[m as usize])
    };
    for i in -(PAD as isize)..(n + PAD) as isize {
        padded.push(at(i));
    }

    let weights = threshold_weights();
    let mut engine = Engine::new();
    let mut troughs_all: Vec<Vec<Trough>> = Vec::with_capacity(n_frames);
    let mut observations: Vec<Observation> = Vec::with_capacity(n_frames);

    for f in 0..n_frames {
        // Start of the segment in padded coordinates (the signal starts at PAD).
        let start = f * HOP + PAD - WINDOW_LEAD;
        let seg = &padded[start..start + WIN + MAX_LAG + 2];
        let mut troughs = Vec::new();
        if let Some(d) = engine.yin(seg) {
            for tau in MIN_LAG..=MAX_LAG {
                if d[tau] < d[tau - 1] && d[tau] <= d[tau + 1] {
                    troughs.push(Trough {
                        lag: tau,
                        y: [d[tau - 1], d[tau], d[tau + 1]],
                    });
                }
            }
        }
        let probs = trough_probabilities(&troughs, &weights);
        let mut voiced: Vec<(usize, f64)> = Vec::new();
        for (t, &p) in troughs.iter().zip(&probs) {
            if p <= 0.0 {
                continue;
            }
            let b = bin_of(SR / t.refined_lag());
            match voiced.iter_mut().find(|(bin, _)| *bin == b) {
                Some(entry) => entry.1 += p,
                None => voiced.push((b, p)),
            }
        }
        voiced.sort_by_key(|&(b, _)| b);
        let voiced_prob = voiced.iter().map(|&(_, p)| p).sum::<f64>().clamp(0.0, 1.0);
        observations.push(Observation {
            voiced,
            voiced_prob,
        });
        troughs_all.push(troughs);
    }

    let path = viterbi(&observations);
    PyinTrack {
        voiced: path.iter().map(Option::is_some).collect(),
        voiced_prob: observations.iter().map(|o| o.voiced_prob).collect(),
        bin_hz: path.iter().map(|b| b.map_or(0.0, bin_hz)).collect(),
        troughs: troughs_all,
    }
}

#[cfg(test)]
mod tests {
    use super::super::hz_to_cents;
    use super::super::testutil::{Note, add_noise, render};
    use super::*;

    fn cents_err(hz: f64, expect_cents: f64) -> f64 {
        hz_to_cents(hz) - expect_cents
    }

    /// Median decoded pitch over the frames in `[t0, t1]` seconds (voiced only), in cents.
    fn median_cents(track: &PyinTrack, t0: f64, t1: f64) -> (f64, f64) {
        let mut v: Vec<f64> = (0..track.len())
            .filter(|&i| {
                let t = super::super::frame_seconds(i);
                t >= t0 && t <= t1 && track.voiced[i]
            })
            .map(|i| hz_to_cents(track.bin_hz[i]))
            .collect();
        let total = (0..track.len())
            .filter(|&i| {
                let t = super::super::frame_seconds(i);
                t >= t0 && t <= t1
            })
            .count();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        (v[v.len() / 2], v.len() as f64 / total as f64)
    }

    #[test]
    fn bin_grid_matches_librosa() {
        assert_eq!(N_BINS, (120.0 * (FMAX / FMIN).log2()).floor() as usize + 1);
        assert!((bin_hz(N_BINS - 1) - FMAX).abs() < 5.0);
        assert_eq!(bin_of(FMIN), 0);
        assert_eq!(bin_of(FMIN * 2.0), 120);
        let w = threshold_weights();
        assert!((w.iter().sum::<f64>() - (1.0 - 0.0)).abs() < 1e-9);
        assert!(w[5] > w[50], "the prior favours low thresholds");
    }

    #[test]
    fn steady_tones_are_found_within_a_bin() {
        for (hz, label) in [(110.0, "A2"), (220.0, "A3"), (440.0, "A4"), (987.77, "B5")] {
            let cents = hz_to_cents(hz);
            let x = render(&[Note::new(0.1, 1.0, cents)], 1.4);
            let t = track(&x);
            assert_eq!(t.len(), frame_count(x.len()));
            let (m, share) = median_cents(&t, 0.3, 1.0);
            assert!(share > 0.95, "{label}: voiced share {share}");
            assert!(cents_err(bin_hz(bin_of(hz)), cents).abs() < 6.0);
            assert!((m - cents).abs() <= 6.0, "{label}: {m} vs {cents}");
        }
    }

    #[test]
    fn a_low_c2_four_semitones_flat_is_not_an_octave_error() {
        // C2 = 65.41 Hz, played 400 cents flat: 51.9 Hz, near the bottom of the range.
        let c2 = hz_to_cents(65.406) - 400.0;
        let x = render(&[Note::new(0.1, 1.2, c2)], 1.6);
        let t = track(&x);
        let (m, share) = median_cents(&t, 0.4, 1.1);
        assert!(share > 0.9, "voiced share {share}");
        assert!((m - c2).abs() <= 10.0, "{m} vs {c2}");
        // The true trough is among the frame's candidates and is the rank-0 trough.
        let f = (0.7 * SR / HOP as f64) as usize;
        let best = t.troughs[f].first().expect("a trough");
        assert!((SR / best.refined_lag() - cents_to_hz_local(c2)).abs() < 0.2);
    }

    fn cents_to_hz_local(c: f64) -> f64 {
        super::super::cents_to_hz(c)
    }

    #[test]
    fn silence_is_unvoiced_and_noise_mostly_so() {
        let t = track(&vec![0.0f32; 22_050]);
        assert!(t.voiced.iter().all(|v| !v));
        assert!(t.troughs.iter().all(Vec::is_empty));

        let mut x = vec![0.0f32; 44_100];
        add_noise(&mut x, 0.2, 7);
        let t = track(&x);
        let voiced = t.voiced.iter().filter(|&&v| v).count();
        assert!(
            (voiced as f64) < 0.1 * t.len() as f64,
            "{voiced} of {} frames voiced in noise",
            t.len()
        );
    }

    #[test]
    fn a_note_in_noise_is_still_found() {
        let c = hz_to_cents(196.0);
        let mut x = render(&[Note::new(0.2, 1.0, c)], 1.6);
        add_noise(&mut x, 0.02, 11);
        let t = track(&x);
        let (m, share) = median_cents(&t, 0.5, 1.1);
        assert!(share > 0.9);
        assert!((m - c).abs() <= 6.0);
        // And the silence before the note stays unvoiced.
        let (_, early) = {
            let v = (0..t.len())
                .filter(|&i| super::super::frame_seconds(i) < 0.1)
                .filter(|&i| t.voiced[i])
                .count();
            (0, v)
        };
        assert!(early <= 2, "{early} voiced frames before the note");
    }

    #[test]
    fn note_changes_and_gaps_follow_the_notes() {
        let a = hz_to_cents(220.0);
        let notes = [
            Note::new(0.1, 0.5, a),
            Note::new(0.7, 0.5, a + 200.0),
            Note::new(1.4, 0.5, a - 500.0),
        ];
        let x = render(&notes, 2.2);
        let t = track(&x);
        for n in &notes {
            let (m, share) = median_cents(&t, n.start + 0.15, n.start + n.dur - 0.05);
            assert!(share > 0.9, "share {share}");
            assert!((m - n.cents).abs() <= 6.0, "{m} vs {}", n.cents);
        }
        // The gap between the second and third note is unvoiced in its middle.
        let mid = (1.27 * SR / HOP as f64) as usize;
        assert!(!t.voiced[mid]);
    }

    #[test]
    fn analysis_is_deterministic() {
        let c = hz_to_cents(330.0);
        let mut x = render(&[Note::new(0.1, 0.8, c).vibrato(25.0)], 1.2);
        add_noise(&mut x, 0.01, 3);
        let a = track(&x);
        let b = track(&x);
        assert_eq!(a.voiced, b.voiced);
        assert_eq!(a.bin_hz, b.bin_hz);
        assert_eq!(a.voiced_prob, b.voiced_prob);
    }

    #[test]
    fn tiny_inputs_do_not_panic() {
        assert_eq!(track(&[]).len(), 0);
        assert_eq!(track(&[0.5]).len(), 1);
        assert_eq!(track(&vec![0.1f32; 300]).len(), 2);
    }
}
