//! Continuous pitch refinement (ADR 0004).
//!
//! For each voiced frame the YIN trough nearest the pYIN period is refined by parabolic
//! interpolation, which gives a continuous f0 in cents.

use super::pyin::PyinTrack;
use super::{SR, hz_to_cents};

/// A trough further than this from the pYIN period (in cents) is not the pitch pYIN decoded.
const MAX_TROUGH_DISTANCE_CENTS: f64 = 60.0;

/// The refined pitch track.
#[derive(Debug, Clone, Default)]
pub(crate) struct F0Track {
    /// Absolute cents (A4 = 6900) at each frame; 0 where unvoiced.
    pub cents: Vec<f64>,
    /// Voiced flag at each frame.
    pub voiced: Vec<bool>,
    /// The voiced probability of each frame (weights for the tuning estimate).
    pub voiced_prob: Vec<f64>,
}

impl F0Track {
    /// Number of frames.
    pub fn len(&self) -> usize {
        self.cents.len()
    }
}

/// The offset in lags of the vertex of the parabola through `y = [d(-1), d(0), d(+1)]`, in
/// `[-1, 1]`. Zero when the three points do not form a minimum.
pub(crate) fn parabolic_shift(y: [f64; 3]) -> f64 {
    let denom = y[0] - 2.0 * y[1] + y[2];
    if denom <= 0.0 || !denom.is_finite() {
        return 0.0;
    }
    ((y[0] - y[2]) / (2.0 * denom)).clamp(-1.0, 1.0)
}

/// Refine the decoded pitch of every voiced frame.
pub(crate) fn refine(track: &PyinTrack) -> F0Track {
    let n = track.len();
    let mut cents = vec![0.0; n];
    for (i, c) in cents.iter_mut().enumerate() {
        if !track.voiced[i] {
            continue;
        }
        let decoded_hz = track.bin_hz[i];
        let decoded_lag = SR / decoded_hz;
        let nearest = track.troughs[i]
            .iter()
            .map(|t| {
                let lag = t.refined_lag();
                (t, lag, (1200.0 * (lag / decoded_lag).log2()).abs())
            })
            .filter(|&(_, _, d)| d <= MAX_TROUGH_DISTANCE_CENTS)
            .min_by(|a, b| a.2.total_cmp(&b.2));
        *c = match nearest {
            Some((_, lag, _)) => hz_to_cents(SR / lag),
            None => hz_to_cents(decoded_hz),
        };
    }
    F0Track {
        cents,
        voiced: track.voiced.clone(),
        voiced_prob: track.voiced_prob.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::pyin::track;
    use super::super::testutil::{Note, add_noise, render};
    use super::*;

    /// Median and 10-to-90 percentile spread of the voiced refined pitch in `[t0, t1]` seconds.
    fn stable_median(f0: &F0Track, t0: f64, t1: f64) -> (f64, f64) {
        let mut v: Vec<f64> = (0..f0.len())
            .filter(|&i| {
                let t = super::super::frame_seconds(i);
                f0.voiced[i] && t >= t0 && t <= t1
            })
            .map(|i| f0.cents[i])
            .collect();
        assert!(v.len() > 10, "too few voiced frames");
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let med = v[v.len() / 2];
        let spread = v[v.len() * 9 / 10] - v[v.len() / 10];
        (med, spread)
    }

    #[test]
    fn the_parabola_vertex_is_exact_for_a_parabola() {
        for shift in [-0.4, -0.1, 0.0, 0.25, 0.49] {
            let f = |x: f64| (x - shift).powi(2) + 0.3;
            let got = parabolic_shift([f(-1.0), f(0.0), f(1.0)]);
            assert!((got - shift).abs() < 1e-12, "{got} vs {shift}");
        }
        assert_eq!(parabolic_shift([0.1, 0.1, 0.1]), 0.0, "flat");
        assert_eq!(
            parabolic_shift([0.1, 0.2, 0.1]),
            0.0,
            "a peak, not a trough"
        );
    }

    #[test]
    fn steady_tones_are_recovered_well_inside_five_cents() {
        // Pitches off the bin grid and off integer lags, across the cello range and above.
        let targets = [
            6500.0 + 13.0,
            5000.0 - 37.0,
            6900.0 + 3.0,
            7600.0 - 22.0,
            8300.0 + 41.0,
        ];
        for cents in targets {
            let x = render(&[Note::new(0.1, 1.0, cents)], 1.4);
            let f0 = refine(&track(&x));
            let (med, spread) = stable_median(&f0, 0.3, 1.0);
            assert!(
                (med - cents).abs() < 2.0,
                "{cents}: got {med} (spread {spread})"
            );
            assert!(spread < 4.0, "{cents}: frame-to-frame spread {spread}");
        }
    }

    #[test]
    fn a_noisy_tone_stays_within_the_tolerance() {
        for (i, cents) in [4300.0 - 18.0, 6000.0 + 27.0, 7200.0 + 9.0]
            .into_iter()
            .enumerate()
        {
            let mut x = render(&[Note::new(0.1, 1.0, cents)], 1.4);
            add_noise(&mut x, 0.03, 100 + i as u64); // about 20 dB signal-to-noise
            let f0 = refine(&track(&x));
            let (med, _) = stable_median(&f0, 0.3, 1.0);
            assert!((med - cents).abs() < 4.0, "{cents}: got {med}");
        }
    }

    #[test]
    fn vibrato_is_centred_by_the_median() {
        let cents = 5500.0 + 11.0;
        let x = render(&[Note::new(0.1, 1.5, cents).vibrato(30.0)], 1.9);
        let f0 = refine(&track(&x));
        let (med, spread) = stable_median(&f0, 0.4, 1.5);
        assert!((med - cents).abs() < 5.0, "{med}");
        assert!(spread > 30.0, "the track follows the vibrato ({spread})");
    }

    #[test]
    fn unvoiced_frames_stay_zero() {
        let f0 = refine(&track(&vec![0.0f32; 11_025]));
        assert!(f0.cents.iter().all(|&c| c == 0.0));
        assert!(f0.voiced.iter().all(|v| !v));
    }
}
