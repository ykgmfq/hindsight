//! The tempo model (ADR 0009, FR-014).
//!
//! Notes are fitted per group of one run and one section pass. A pass that was played in several
//! groups (a restart inside the section) pools their span for its mean tempo and takes start and
//! end from its longest group.

use super::intonation::MeasuredNote;
use crate::types::{SectionPassTempo, Tempo};

/// The outcome of the rhythm fit.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rhythm {
    /// Overall tempo and per-pass drift.
    pub tempo: Tempo,
    /// Notes in groups too short to fit (`ExcludedCounts.rhythm_unfitted`).
    pub unfitted: usize,
}

/// A fitted group.
struct Fit {
    section_id: String,
    pass: usize,
    n: usize,
    start_qpm: f64,
    end_qpm: f64,
    /// Beats spanned and seconds taken, from the fit.
    span_beats: f64,
    span_seconds: f64,
    /// Sums for the pooled overall slope.
    sxx: f64,
    sxt: f64,
}

/// Solve `A x = y` for a small system by Gaussian elimination with partial pivoting.
fn solve(mut a: Vec<Vec<f64>>, mut y: Vec<f64>) -> Option<Vec<f64>> {
    let n = y.len();
    for col in 0..n {
        let pivot = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-12 {
            return None;
        }
        a.swap(col, pivot);
        y.swap(col, pivot);
        for row in col + 1..n {
            let f = a[row][col] / a[col][col];
            for k in col..n {
                a[row][k] -= f * a[col][k];
            }
            y[row] -= f * y[col];
        }
    }
    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let s: f64 = (row + 1..n).map(|k| a[row][k] * x[k]).sum();
        x[row] = (y[row] - s) / a[row][row];
    }
    Some(x)
}

/// Fit one group, set its residuals and return the fit summary.
fn fit_group(group: &mut [&mut MeasuredNote]) -> Option<Fit> {
    let n = group.len();
    if n < 3 {
        return None;
    }
    let beats: Vec<f64> = group.iter().map(|m| m.beat).collect();
    let times: Vec<f64> = group.iter().map(|m| m.m.onset_seconds).collect();
    let mean_x = beats.iter().sum::<f64>() / n as f64;
    let mean_t = times.iter().sum::<f64>() / n as f64;
    let (lo, hi) = beats
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &b| {
            (l.min(b), h.max(b))
        });
    if hi - lo < 1e-9 {
        return None;
    }
    let scale = (hi - lo) / 2.0;
    let xs: Vec<f64> = beats.iter().map(|b| (b - mean_x) / scale).collect();

    // Coefficients in the scaled, centred variable: t = c0 + c1 u + c2 u^2.
    let degree = if n >= 4 { 2 } else { 1 };
    let dim = degree + 1;
    let mut a = vec![vec![0.0; dim]; dim];
    let mut y = vec![0.0; dim];
    for (u, t) in xs.iter().zip(&times) {
        let powers: Vec<f64> = (0..dim).map(|p| u.powi(p as i32)).collect();
        for r in 0..dim {
            for c in 0..dim {
                a[r][c] += powers[r] * powers[c];
            }
            y[r] += powers[r] * t;
        }
    }
    let coef = solve(a, y)?;
    let eval = |u: f64| -> f64 {
        coef.iter()
            .enumerate()
            .map(|(p, c)| c * u.powi(p as i32))
            .sum()
    };
    let slope = |u: f64| -> f64 {
        // dt/dx in seconds per quarter note.
        coef.iter()
            .enumerate()
            .skip(1)
            .map(|(p, c)| p as f64 * c * u.powi(p as i32 - 1))
            .sum::<f64>()
            / scale
    };

    let (u_lo, u_hi) = ((lo - mean_x) / scale, (hi - mean_x) / scale);
    let span_seconds = eval(u_hi) - eval(u_lo);
    let mean_spb = span_seconds / (hi - lo);
    // A quadratic can turn over outside its data; keep the tempo meaningful at the ends.
    let end_spb = |u: f64| {
        let s = slope(u);
        if s > 1e-6 { s } else { mean_spb }
    };
    if mean_spb <= 1e-6 {
        // Time does not advance with the beat: no tempo can be given.
        for m in group.iter_mut() {
            m.m.onset_deviation_ms = None;
            m.m.onset_deviation_beats = None;
        }
        return None;
    }
    // The residual in seconds, and in quarter notes at the curve's own tempo at the note, so the
    // two figures agree (FR-029).
    for (m, (u, t)) in group.iter_mut().zip(xs.iter().zip(&times)) {
        let residual = t - eval(*u);
        m.m.onset_deviation_ms = Some(residual * 1000.0);
        m.m.onset_deviation_beats = Some(residual / end_spb(*u));
    }
    let (sxx, sxt) = beats
        .iter()
        .zip(&times)
        .fold((0.0, 0.0), |(sxx, sxt), (b, t)| {
            (
                sxx + (b - mean_x).powi(2),
                sxt + (b - mean_x) * (t - mean_t),
            )
        });
    Some(Fit {
        section_id: group[0].section_id.clone(),
        pass: group[0].section_pass,
        n,
        start_qpm: 60.0 / end_spb(u_lo),
        end_qpm: 60.0 / end_spb(u_hi),
        span_beats: hi - lo,
        span_seconds,
        sxx,
        sxt,
    })
}

/// Fit the tempo model to the matched notes (in performed order), filling every note's
/// `onset_deviation_ms` and `onset_deviation_beats`.
pub(crate) fn fit(measured: &mut [MeasuredNote]) -> Rhythm {
    // Split into groups of equal (run, section, pass).
    let mut boundaries = vec![0usize];
    for i in 1..measured.len() {
        let (p, c) = (&measured[i - 1], &measured[i]);
        if (p.run, &p.section_id, p.section_pass) != (c.run, &c.section_id, c.section_pass) {
            boundaries.push(i);
        }
    }
    boundaries.push(measured.len());

    let mut fits: Vec<Fit> = Vec::new();
    let mut unfitted = 0usize;
    for w in boundaries.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a == b {
            continue;
        }
        let mut group: Vec<&mut MeasuredNote> = measured[a..b].iter_mut().collect();
        match fit_group(&mut group) {
            Some(f) => fits.push(f),
            None => {
                for m in group {
                    m.m.onset_deviation_ms = None;
                    m.m.onset_deviation_beats = None;
                }
                unfitted += b - a;
            }
        }
    }

    let (sxx, sxt) = fits
        .iter()
        .fold((0.0, 0.0), |(a, b), f| (a + f.sxx, b + f.sxt));
    let overall_qpm = (sxx > 0.0 && sxt > 0.0).then(|| 60.0 * sxx / sxt);

    // Passes in order of first appearance.
    let mut keys: Vec<(String, usize)> = Vec::new();
    for f in &fits {
        let key = (f.section_id.clone(), f.pass);
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    let mut section_passes = Vec::new();
    for (section_id, pass) in keys {
        let group: Vec<&Fit> = fits
            .iter()
            .filter(|f| f.section_id == section_id && f.pass == pass)
            .collect();
        let beats: f64 = group.iter().map(|f| f.span_beats).sum();
        let seconds: f64 = group.iter().map(|f| f.span_seconds).sum();
        if seconds <= 0.0 {
            continue;
        }
        let mean_qpm = 60.0 * beats / seconds;
        let longest = group
            .iter()
            .fold(group[0], |best, f| if f.n > best.n { f } else { best });
        section_passes.push(SectionPassTempo {
            section_id,
            pass,
            mean_qpm,
            ratio_to_overall: overall_qpm.map_or(1.0, |o| mean_qpm / o),
            start_qpm: longest.start_qpm,
            end_qpm: longest.end_qpm,
            drift_percent: (longest.end_qpm / longest.start_qpm - 1.0) * 100.0,
            n: group.iter().map(|f| f.n).sum(),
        });
    }

    Rhythm {
        tempo: Tempo {
            overall_qpm,
            section_passes,
        },
        unfitted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Match, MatchStatus};

    /// A matched note at `beat` with its performed onset in seconds.
    fn note(
        k: usize,
        run: usize,
        section: &str,
        pass: usize,
        beat: f64,
        onset: f64,
    ) -> MeasuredNote {
        MeasuredNote {
            note_index: k,
            run,
            beat,
            section_id: section.to_string(),
            section_pass: pass,
            m: Match {
                event_index: k,
                note_id: format!("n{k}"),
                onset_seconds: onset,
                offset_seconds: onset + 0.2,
                measured_cents: 6000.0,
                reference_cents: 6000.0,
                deviation_cents: Some(0.0),
                onset_deviation_ms: None,
                onset_deviation_beats: None,
                status: MatchStatus::Correct,
                after_shift: false,
            },
        }
    }

    /// Onsets for `beats` when the tempo rises linearly in beats from `q0` by `speedup`
    /// (10 % means the last beat is 10 % faster than the first), starting at `t0`.
    #[allow(clippy::too_many_arguments)]
    fn drifting(
        run: usize,
        section: &str,
        pass: usize,
        k0: usize,
        beats: std::ops::Range<usize>,
        q0: f64,
        speedup: f64,
        t0: f64,
    ) -> Vec<MeasuredNote> {
        let b0 = beats.start as f64;
        let b1 = (beats.end - 1) as f64;
        let tempo = |b: f64| q0 * (1.0 + speedup * (b - b0) / (b1 - b0).max(1.0));
        // Integrate seconds-per-beat by the trapezoid rule at fine steps.
        let time = |b: f64| {
            let steps = 2000;
            let h = (b - b0) / steps as f64;
            t0 + (0..steps)
                .map(|i| 60.0 / tempo(b0 + (i as f64 + 0.5) * h) * h)
                .sum::<f64>()
        };
        beats
            .enumerate()
            .map(|(i, b)| note(k0 + i, run, section, pass, b as f64, time(b as f64)))
            .collect()
    }

    /// The fitted onset deviations in milliseconds.
    fn residuals(m: &[MeasuredNote]) -> Vec<f64> {
        m.iter()
            .map(|n| n.m.onset_deviation_ms.expect("fitted"))
            .collect()
    }

    #[test]
    fn a_steady_tempo_has_zero_residuals_and_no_drift() {
        let mut m = drifting(0, "s1", 1, 0, 0..24, 96.0, 0.0, 1.0);
        let r = fit(&mut m);
        assert!((r.tempo.overall_qpm.unwrap() - 96.0).abs() < 1e-6);
        assert!(residuals(&m).iter().all(|d| d.abs() < 1e-6));
        let p = &r.tempo.section_passes[0];
        assert!(p.drift_percent.abs() < 1e-6 && (p.mean_qpm - 96.0).abs() < 1e-6);
        assert_eq!((p.section_id.as_str(), p.pass, p.n), ("s1", 1, 24));
        assert_eq!(r.unfitted, 0);
    }

    #[test]
    fn a_ten_percent_speed_up_is_absorbed_by_the_fit_and_shows_as_drift() {
        let mut m = drifting(0, "s1", 1, 0, 0..33, 100.0, 0.10, 2.0);
        let r = fit(&mut m);
        let max = residuals(&m).iter().fold(0.0f64, |a, d| a.max(d.abs()));
        // The true onsets follow a logarithm in the beat, which a quadratic only approximates; a
        // plain linear fit would leave residuals of about 200 ms here.
        assert!(
            max < 5.0,
            "residuals up to {max} ms: the drift is not note-by-note error"
        );
        let p = &r.tempo.section_passes[0];
        assert!(
            (p.drift_percent - 10.0).abs() < 0.6,
            "drift {}",
            p.drift_percent
        );
        assert!((p.start_qpm - 100.0).abs() < 1.0 && (p.end_qpm - 110.0).abs() < 1.0);
        // The pass is, on average, a little faster than 100.
        assert!((100.0..110.0).contains(&p.mean_qpm));
        assert!(
            (p.ratio_to_overall - 1.0).abs() < 1e-6,
            "one pass: it is the overall tempo"
        );
    }

    #[test]
    fn short_term_rushing_stays_in_the_residuals() {
        // Steady 80 qpm; every third note is 25 ms early, every fifth 15 ms late.
        let mut m = drifting(0, "s1", 1, 0, 0..30, 80.0, 0.0, 0.5);
        let mut truth = Vec::new();
        for (i, n) in m.iter_mut().enumerate() {
            let d = if i % 3 == 0 { -25.0 } else { 0.0 } + if i % 5 == 0 { 15.0 } else { 0.0 };
            n.m.onset_seconds += d / 1000.0;
            truth.push(d);
        }
        fit(&mut m);
        for (r, t) in residuals(&m).iter().zip(&truth) {
            assert!((r - t).abs() < 8.0, "residual {r} vs injected {t}");
        }
    }

    #[test]
    fn a_restart_never_stretches_a_fit_across_the_jump() {
        // Beats 0..16 at 100 qpm, then a restart at beat 8: beats 8..24 at 80 qpm, 10 s later.
        let mut m = drifting(0, "s1", 1, 0, 0..16, 100.0, 0.0, 1.0);
        m.extend(drifting(1, "s1", 1, 16, 8..24, 80.0, 0.0, 11.0));
        let r = fit(&mut m);
        assert!(
            residuals(&m).iter().all(|d| d.abs() < 1e-6),
            "{:?}",
            residuals(&m)
        );
        // Both groups belong to pass 1 of s1: one entry, from its two groups.
        assert_eq!(r.tempo.section_passes.len(), 1);
        let p = &r.tempo.section_passes[0];
        assert_eq!(p.n, 32);
        // Pooled span: 15 beats at 100 qpm (9 s) and 15 beats at 80 qpm (11.25 s).
        assert!(
            (p.mean_qpm - 60.0 * 30.0 / 20.25).abs() < 1e-6,
            "{}",
            p.mean_qpm
        );
        // The pooled overall slope sits between the two tempi.
        let o = r.tempo.overall_qpm.unwrap();
        assert!(o > 80.0 && o < 100.0);
    }

    #[test]
    fn section_passes_are_split_and_listed_in_order() {
        let mut m = drifting(0, "a", 1, 0, 0..12, 100.0, 0.0, 1.0);
        m.extend(drifting(0, "b", 1, 12, 12..24, 120.0, 0.0, 8.0));
        m.extend(drifting(0, "a", 2, 24, 24..36, 90.0, 0.0, 16.0));
        let r = fit(&mut m);
        let ids: Vec<(&str, usize)> = r
            .tempo
            .section_passes
            .iter()
            .map(|p| (p.section_id.as_str(), p.pass))
            .collect();
        assert_eq!(ids, vec![("a", 1), ("b", 1), ("a", 2)]);
        let q: Vec<f64> = r
            .tempo
            .section_passes
            .iter()
            .map(|p| p.mean_qpm.round())
            .collect();
        assert_eq!(q, vec![100.0, 120.0, 90.0]);
        assert!(r.tempo.section_passes[1].ratio_to_overall > 1.0);
        assert!(r.tempo.section_passes[2].ratio_to_overall < 1.0);
        assert!(residuals(&m).iter().all(|d| d.abs() < 1e-6));
    }

    #[test]
    fn three_notes_fit_a_line_and_fewer_are_unfitted() {
        let mut m = drifting(0, "s1", 1, 0, 0..3, 90.0, 0.0, 1.0);
        let r = fit(&mut m);
        assert_eq!(r.unfitted, 0);
        assert!(residuals(&m).iter().all(|d| d.abs() < 1e-6));
        assert!((r.tempo.overall_qpm.unwrap() - 90.0).abs() < 1e-6);

        let mut m = drifting(0, "s1", 1, 0, 0..2, 90.0, 0.0, 1.0);
        m.extend(drifting(1, "s1", 1, 2, 5..10, 90.0, 0.0, 5.0));
        let r = fit(&mut m);
        assert_eq!(r.unfitted, 2);
        assert!(m[0].m.onset_deviation_ms.is_none() && m[1].m.onset_deviation_ms.is_none());
        assert!(m[2].m.onset_deviation_ms.is_some());

        let mut none: Vec<MeasuredNote> = Vec::new();
        let r = fit(&mut none);
        assert_eq!(r.tempo.overall_qpm, None);
        assert!(r.tempo.section_passes.is_empty());
    }

    /// The fitted onset deviations in quarter notes.
    fn beats_of(m: &[MeasuredNote]) -> Vec<Option<f64>> {
        m.iter().map(|n| n.m.onset_deviation_beats).collect()
    }

    #[test]
    fn beats_are_the_residual_over_the_local_tempo_early_negative_late_positive() {
        // Steady 80 qpm is 0.75 s per beat; one note 30 ms early, one 45 ms late.
        let mut m = drifting(0, "s1", 1, 0, 0..30, 80.0, 0.0, 0.5);
        m[7].m.onset_seconds -= 0.030;
        m[19].m.onset_seconds += 0.045;
        fit(&mut m);
        let (early, late) = (m[7].m.onset_deviation_beats, m[19].m.onset_deviation_beats);
        let (early, late) = (early.expect("fitted"), late.expect("fitted"));
        assert!(early < 0.0 && late > 0.0, "{early} {late}");
        assert!((early + 0.030 / 0.75).abs() < 0.004, "{early}");
        assert!((late - 0.045 / 0.75).abs() < 0.004, "{late}");
        // Every note: milliseconds / 1000 = beats x seconds per beat.
        for n in &m {
            let (ms, b) = (
                n.m.onset_deviation_ms.unwrap(),
                n.m.onset_deviation_beats.unwrap(),
            );
            assert!((ms / 1000.0 - b * 0.75).abs() < 1e-3, "{ms} ms, {b} beats");
        }
    }

    #[test]
    fn the_same_error_is_more_beats_where_the_tempo_is_faster() {
        // 100 qpm rising to 150 qpm: 0.6 s per beat at the start, 0.4 s at the end. The change in
        // each figure caused by one 20 ms error is read against the same run without it, so the
        // quadratic's own misfit to the true curve drops out.
        let mut base = drifting(0, "s1", 1, 0, 0..33, 100.0, 0.5, 2.0);
        let mut m = base.clone();
        m[2].m.onset_seconds += 0.020;
        m[30].m.onset_seconds += 0.020;
        fit(&mut base);
        fit(&mut m);
        let delta_ms =
            |i: usize| m[i].m.onset_deviation_ms.unwrap() - base[i].m.onset_deviation_ms.unwrap();
        let delta_beats = |i: usize| {
            m[i].m.onset_deviation_beats.unwrap() - base[i].m.onset_deviation_beats.unwrap()
        };
        assert!(
            (delta_ms(2) - delta_ms(30)).abs() < 0.2 * delta_ms(2),
            "{} ms and {} ms",
            delta_ms(2),
            delta_ms(30)
        );
        assert!(
            delta_beats(30) > delta_beats(2) * 1.3,
            "slow part {} beats, fast part {} beats",
            delta_beats(2),
            delta_beats(30)
        );
        // Each figure agrees with its milliseconds at the tempo there.
        assert!((delta_beats(2) - delta_ms(2) / 1000.0 / 0.6).abs() < 0.01);
        assert!((delta_beats(30) - delta_ms(30) / 1000.0 / 0.4).abs() < 0.01);
    }

    #[test]
    fn beats_are_absent_exactly_where_milliseconds_are() {
        // Under 3 notes in a group.
        let mut m = drifting(0, "s1", 1, 0, 0..2, 90.0, 0.0, 1.0);
        m.extend(drifting(1, "s1", 1, 2, 5..10, 90.0, 0.0, 5.0));
        fit(&mut m);
        for n in &m {
            assert_eq!(
                n.m.onset_deviation_ms.is_some(),
                n.m.onset_deviation_beats.is_some()
            );
        }
        assert_eq!(&beats_of(&m)[..2], &[None, None]);
        assert!(m[2].m.onset_deviation_beats.is_some());

        // Time does not advance with the beat: no tempo, so no figure.
        let mut m: Vec<MeasuredNote> = (0..5).map(|i| note(i, 0, "s", 1, i as f64, 3.0)).collect();
        fit(&mut m);
        assert!(beats_of(&m).iter().all(Option::is_none));
        assert!(m.iter().all(|n| n.m.onset_deviation_ms.is_none()));
    }

    #[test]
    fn a_turned_over_curve_falls_back_to_the_mean_tempo() {
        // The tempo stalls and reverses at the end, so the quadratic's slope there is not positive.
        let times = [0.0, 1.0, 1.8, 2.4, 2.8, 3.0, 3.0, 2.9];
        let mut m: Vec<MeasuredNote> = times
            .iter()
            .enumerate()
            .map(|(i, t)| note(i, 0, "s", 1, i as f64, *t))
            .collect();
        let r = fit(&mut m);
        let mean_spb = 60.0 / r.tempo.section_passes[0].mean_qpm;
        for n in &m {
            let (ms, b) = (
                n.m.onset_deviation_ms.unwrap(),
                n.m.onset_deviation_beats.unwrap(),
            );
            assert!(b.is_finite());
            assert_eq!(ms.is_sign_negative(), b.is_sign_negative());
        }
        // At the last note the slope is not above 1e-6, so the group's mean tempo is used.
        let last = m.last().unwrap();
        let (ms, b) = (
            last.m.onset_deviation_ms.unwrap(),
            last.m.onset_deviation_beats.unwrap(),
        );
        assert!(
            (b - ms / 1000.0 / mean_spb).abs() < 1e-9,
            "{b} beats, {ms} ms, {mean_spb} s per beat"
        );
    }

    #[test]
    fn notes_on_the_same_beat_cannot_be_fitted() {
        let mut m: Vec<MeasuredNote> = (0..4)
            .map(|i| note(i, 0, "s", 1, 2.0, 1.0 + 0.1 * i as f64))
            .collect();
        let r = fit(&mut m);
        assert_eq!(r.unfitted, 4);
    }
}
