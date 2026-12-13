//! Onset detection (ADR 0004): log-magnitude spectral flux, half-wave rectified, with an
//! adaptive median threshold and peak picking.
//!
//! The flux envelope has one value per analysis frame, the same frames as the pitch track. A
//! finer envelope of short-time RMS is computed alongside it: segmentation uses it to trace an
//! onset back to the start of the attack, which the coarse flux frames cannot place to within
//! 20 ms.

use super::{HOP, SR};
use realfft::RealFftPlanner;

/// FFT length of the flux spectrogram.
const N_FFT: usize = 1024;
/// Scale applied to spectral amplitudes before the logarithm.
const LOG_SCALE: f64 = 1000.0;
/// Frequency range of the flux.
const FLUX_LO_HZ: f64 = 50.0;
const FLUX_HI_HZ: f64 = 6000.0;
/// Half-width of the median threshold window, in frames.
const MEDIAN_HALF: usize = 43;
/// Half-width of the peak-picking neighbourhood, in frames.
const PEAK_HALF: usize = 3;
/// Minimum distance between two peaks, in frames.
const MIN_PEAK_GAP: usize = 5;
/// A peak must exceed the local median by this many robust standard deviations, plus the floor.
const THRESHOLD_SIGMAS: f64 = 6.0;
const THRESHOLD_FLOOR: f64 = 0.02;

/// Hop and window of the fine RMS envelope.
pub(crate) const FINE_HOP: usize = 64;
const FINE_WIN: usize = 256;

/// The onset envelope with its peaks.
#[derive(Debug, Clone, Default)]
pub(crate) struct OnsetEnvelope {
    /// Spectral flux at each analysis frame (kept for inspection in tests).
    #[allow(dead_code)]
    pub flux: Vec<f64>,
    /// The adaptive threshold at each frame (kept for inspection in tests).
    #[allow(dead_code)]
    pub threshold: Vec<f64>,
    /// Frames of the picked peaks, increasing.
    pub peaks: Vec<usize>,
    /// Short-time RMS at hop [`FINE_HOP`], centred on sample `j * FINE_HOP`.
    pub rms: Vec<f64>,
}

impl OnsetEnvelope {
    /// Time of the fine envelope sample `j`.
    pub fn rms_seconds(j: usize) -> f64 {
        (j * FINE_HOP) as f64 / SR
    }

    /// Index of the fine envelope sample nearest to `t` seconds.
    pub fn rms_index(&self, t: f64) -> usize {
        ((t * SR / FINE_HOP as f64).round().max(0.0) as usize).min(self.rms.len().saturating_sub(1))
    }
}

/// The median of `v`, which is sorted in place; 0 for an empty slice.
fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        0.5 * (v[n / 2 - 1] + v[n / 2])
    }
}

/// The half-wave rectified log-magnitude spectral flux of `samples`, one value per frame.
fn spectral_flux(samples: &[f32], n_frames: usize) -> Vec<f64> {
    let mut planner = RealFftPlanner::<f64>::new();
    let fft = planner.plan_fft_forward(N_FFT);
    let mut input = fft.make_input_vec();
    let mut spectrum = fft.make_output_vec();
    let mut scratch = fft.make_scratch_vec();
    let window: Vec<f64> = (0..N_FFT)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / N_FFT as f64).cos())
        .collect();
    let norm = 2.0 / window.iter().sum::<f64>();
    let lo = (FLUX_LO_HZ * N_FFT as f64 / SR).ceil() as usize;
    let hi = ((FLUX_HI_HZ * N_FFT as f64 / SR).floor() as usize).min(N_FFT / 2);
    let n = samples.len() as isize;

    let mut previous = vec![0.0f64; hi - lo + 1];
    let mut flux = vec![0.0; n_frames];
    for (f, flux_f) in flux.iter_mut().enumerate() {
        let centre = (f * HOP) as isize;
        for (k, slot) in input.iter_mut().enumerate() {
            let idx = centre + k as isize - (N_FFT / 2) as isize;
            // Reflect at the edges, so that the start of the file is not an onset.
            let m = if n > 1 {
                let period = 2 * (n - 1);
                let r = idx.rem_euclid(period);
                if r >= n { period - r } else { r }
            } else {
                0
            };
            let x = f64::from(samples[m as usize]);
            *slot = x * window[k];
        }
        if fft
            .process_with_scratch(&mut input, &mut spectrum, &mut scratch)
            .is_err()
        {
            continue;
        }
        let mut sum = 0.0;
        for (slot, bin) in previous.iter_mut().zip(lo..=hi) {
            let l = (1.0 + LOG_SCALE * spectrum[bin].norm() * norm).ln();
            if f > 0 {
                sum += (l - *slot).max(0.0);
            }
            *slot = l;
        }
        *flux_f = sum / (hi - lo + 1) as f64;
    }
    flux
}

/// Short-time RMS over `FINE_WIN` samples centred every `FINE_HOP` samples.
fn fine_rms(samples: &[f32]) -> Vec<f64> {
    let n = samples.len();
    let mut cum = Vec::with_capacity(n + 1);
    cum.push(0.0f64);
    for &s in samples {
        let last = *cum.last().unwrap_or(&0.0);
        cum.push(last + f64::from(s) * f64::from(s));
    }
    let count = 1 + n / FINE_HOP;
    (0..count)
        .map(|j| {
            let c = j * FINE_HOP;
            let a = c.saturating_sub(FINE_WIN / 2);
            let b = (c + FINE_WIN / 2).min(n);
            if b <= a {
                0.0
            } else {
                ((cum[b] - cum[a]) / (b - a) as f64).max(0.0).sqrt()
            }
        })
        .collect()
}

/// Compute the onset envelope and pick its peaks.
pub(crate) fn analyse(samples: &[f32]) -> OnsetEnvelope {
    if samples.is_empty() {
        return OnsetEnvelope::default();
    }
    let n_frames = super::pyin::frame_count(samples.len());
    let flux = spectral_flux(samples, n_frames);

    // Local median and a robust global spread of the flux around it.
    let mut local = Vec::with_capacity(n_frames);
    let mut buf = Vec::new();
    for i in 0..n_frames {
        buf.clear();
        buf.extend_from_slice(
            &flux[i.saturating_sub(MEDIAN_HALF)..(i + MEDIAN_HALF + 1).min(n_frames)],
        );
        local.push(median(&mut buf));
    }
    let mut dev: Vec<f64> = flux
        .iter()
        .zip(&local)
        .map(|(f, m)| (f - m).abs())
        .collect();
    let sigma = 1.4826 * median(&mut dev);
    let delta = THRESHOLD_SIGMAS * sigma + THRESHOLD_FLOOR;
    let threshold: Vec<f64> = local.iter().map(|m| m + delta).collect();

    // Peaks: local maxima above the threshold, at least MIN_PEAK_GAP frames apart (the larger of
    // two close peaks wins; ties keep the earlier one).
    let mut peaks: Vec<usize> = Vec::new();
    for i in 0..n_frames {
        if flux[i] < threshold[i] {
            continue;
        }
        let lo = i.saturating_sub(PEAK_HALF);
        let hi = (i + PEAK_HALF).min(n_frames - 1);
        let is_max = (lo..=hi).all(|j| flux[j] < flux[i] || (flux[j] == flux[i] && j >= i));
        if !is_max {
            continue;
        }
        match peaks.last().copied() {
            Some(prev) if i - prev < MIN_PEAK_GAP => {
                if flux[i] > flux[prev] {
                    let last = peaks.len() - 1;
                    peaks[last] = i;
                }
            }
            _ => peaks.push(i),
        }
    }

    OnsetEnvelope {
        flux,
        threshold,
        peaks,
        rms: fine_rms(samples),
    }
}

#[cfg(test)]
mod tests {
    use super::super::frame_seconds;
    use super::super::hz_to_cents;
    use super::super::testutil::{Note, add_noise, render};
    use super::*;

    /// The times of the envelope's peaks in seconds.
    fn peak_times(env: &OnsetEnvelope) -> Vec<f64> {
        env.peaks.iter().map(|&p| frame_seconds(p)).collect()
    }

    /// Five notes of 0.45 s with silence between them, cycling through three pitches.
    fn separated_notes() -> Vec<Note> {
        let a = hz_to_cents(220.0);
        [0.2, 0.8, 1.4, 2.0, 2.6]
            .iter()
            .enumerate()
            .map(|(i, &t)| Note::new(t, 0.45, a + 200.0 * (i % 3) as f64))
            .collect()
    }

    #[test]
    fn each_note_gives_one_peak_near_its_attack() {
        let notes = separated_notes();
        let env = analyse(&render(&notes, 3.4));
        let peaks = peak_times(&env);
        assert_eq!(peaks.len(), notes.len(), "peaks at {peaks:?}");
        for (p, n) in peaks.iter().zip(&notes) {
            assert!(
                *p >= n.start - 0.03 && *p <= n.start + 0.08,
                "peak {p} for a note at {}",
                n.start
            );
        }
    }

    #[test]
    fn noise_does_not_create_peaks() {
        let notes = separated_notes();
        let mut x = render(&notes, 3.4);
        add_noise(&mut x, 0.01, 5);
        let env = analyse(&x);
        assert_eq!(env.peaks.len(), notes.len(), "{:?}", peak_times(&env));

        let mut silence = vec![0.0f32; 44_100];
        add_noise(&mut silence, 0.05, 6);
        assert!(analyse(&silence).peaks.is_empty());
        assert!(analyse(&vec![0.0f32; 44_100]).peaks.is_empty());
    }

    #[test]
    fn repeated_notes_without_a_gap_are_found() {
        // Same pitch, back to back: the second attack follows the first note's release.
        let a = hz_to_cents(196.0);
        let notes: Vec<Note> = (0..4)
            .map(|i| Note::new(0.2 + 0.25 * i as f64, 0.2, a).release(0.03))
            .collect();
        let env = analyse(&render(&notes, 1.8));
        assert_eq!(env.peaks.len(), 4, "{:?}", peak_times(&env));
    }

    #[test]
    fn the_fine_envelope_follows_the_amplitude() {
        let x = render(&[Note::new(0.5, 0.5, hz_to_cents(220.0)).amp(0.3)], 1.5);
        let env = analyse(&x);
        let at = |t: f64| env.rms[env.rms_index(t)];
        assert!(at(0.2) < 1e-6);
        assert!(at(0.8) > 0.05);
        assert!(at(1.4) < 1e-6);
        assert!((OnsetEnvelope::rms_seconds(env.rms_index(0.8)) - 0.8).abs() < 0.003);
    }

    #[test]
    fn empty_input_is_fine() {
        let env = analyse(&[]);
        assert!(env.peaks.is_empty() && env.flux.is_empty() && env.rms.is_empty());
    }
}
