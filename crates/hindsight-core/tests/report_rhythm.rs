//! US4: rhythm in the take report (FR-014, ADR 0009).
//!
//! A take that speeds up across one section shows that section's drift, and the per-note onset
//! deviations stay small: the drift is not counted as note-by-note error.
mod analysis_common;
mod report_common;
mod support;

use analysis_common::*;
use hindsight_core::*;
use report_common::*;
use support::performance::{Performance, presets};

/// Section B of the etude is bars 5 to 8.
const SPEEDUP_SECTION: &str = "s2";

/// The only pass of `section` in the report's tempo.
fn pass_of<'a>(r: &'a TakeReport, section: &str) -> &'a SectionPassTempo {
    let passes: Vec<_> = r
        .tempo
        .as_ref()
        .expect("tempo")
        .section_passes
        .iter()
        .filter(|p| p.section_id == section)
        .collect();
    assert_eq!(passes.len(), 1, "one pass of {section}");
    assert_eq!(passes[0].pass, 1);
    passes[0]
}

/// The onset deviation the performer actually had, in ms: the jitter around the tempo curve.
fn true_onset_deviation_ms(perf: &Performance, note_id: &str) -> f64 {
    let t = truth_by_note_id(perf)[note_id];
    (t.onset_s - t.scheduled_onset_s) * 1000.0
}

#[test]
fn scenario_4_4_a_10_percent_speed_up_across_a_section_is_drift_not_error() {
    let (engine, id, score) = etude_engine();
    let perf = presets::etude_speedup(1, 10.0).perform(&score);
    let (take, analysis) = analysed_take(&engine, &id, &perf, "speed-up");
    assert_analysed(&analysis, 0.80);
    let r = report_of(&engine, &take);
    assert_eq!(r.outcome, Outcome::Analysed);
    assert_common(&r.common, ReviewStatus::Unreviewed, ReportKind::Take);

    // Drift: about +10 % for the pass through section B, and none elsewhere.
    let b = pass_of(&r, SPEEDUP_SECTION);
    assert!(
        (b.drift_percent - 10.0).abs() <= 3.0,
        "drift of section B is {:+.2} %, expected about +10",
        b.drift_percent
    );
    assert!(b.end_qpm > b.start_qpm, "{b:?}");
    assert!(
        (b.start_qpm - 96.0).abs() < 4.0 && (b.end_qpm - 105.6).abs() < 5.0,
        "tempo goes from about 96 to 105.6 qpm: {b:?}"
    );
    assert_eq!(b.n, 37, "notes in section B");
    for section in ["s1", "s3"] {
        let p = pass_of(&r, section);
        assert!(p.drift_percent.abs() < 3.0, "{section} is steady: {p:?}");
    }
    // The faster section also plays faster than the piece as a whole.
    assert!(b.ratio_to_overall > 1.01, "{b:?}");
    assert!(pass_of(&r, "s1").ratio_to_overall < b.ratio_to_overall);

    // Per-note onset deviations stay within 20 ms of the truth (SC-005), so the drift (about half
    // a second by the end of the section) is not counted as error.
    assert_eq!(r.notes.len(), ETUDE_NOTES);
    let mut worst_vs_truth: f64 = 0.0;
    let mut sum_abs = 0.0;
    let mut largest: f64 = 0.0;
    for n in &r.notes {
        let dev = n
            .onset_deviation_ms
            .unwrap_or_else(|| panic!("{}: no onset deviation", n.note_id));
        let truth = true_onset_deviation_ms(&perf, &n.note_id);
        worst_vs_truth = worst_vs_truth.max((dev - truth).abs());
        sum_abs += dev.abs();
        largest = largest.max(dev.abs());
    }
    assert!(
        worst_vs_truth <= ONSET_TOLERANCE_S * 1000.0,
        "an onset deviation is {worst_vs_truth:.1} ms from the truth"
    );
    assert!(
        largest <= 30.0,
        "largest onset deviation {largest:.1} ms: drift counted as error?"
    );
    assert!(
        sum_abs / r.notes.len() as f64 <= 10.0,
        "mean absolute onset deviation {:.1} ms",
        sum_abs / r.notes.len() as f64
    );
    // The section B notes in particular.
    for n in r.notes.iter().filter(|n| n.section_id == SPEEDUP_SECTION) {
        assert!(n.onset_deviation_ms.unwrap().abs() <= 30.0, "{n:?}");
    }
    let by_section = &r.common.groups.by_section;
    // The figure in beats is the drift-free residual over the local tempo (FR-029), so it stays
    // small too, and milliseconds over beats is a plausible seconds per beat (the take runs
    // between 90 and 110 qpm throughout).
    for n in &r.notes {
        let (ms, beats) = (
            n.onset_deviation_ms.unwrap(),
            n.onset_deviation_beats.unwrap(),
        );
        assert!(
            beats.abs() <= 0.06,
            "{n:?}: drift counted as error in beats?"
        );
        if ms.abs() >= 5.0 {
            assert_eq!(ms.signum(), beats.signum(), "{n:?}");
            let spb = ms / 1000.0 / beats;
            assert!((0.5..=0.72).contains(&spb), "{n:?}: {spb} s per beat");
        }
    }
    assert_eq!(rhythm_beats_n(by_section), ETUDE_NOTES);

    // The rhythm statistics in the groups are the same small figures.
    assert_eq!(rhythm_n(by_section), ETUDE_NOTES);
    for g in by_section {
        let mean = g.rhythm_ms.mean.unwrap();
        assert!(
            mean.abs() <= 10.0,
            "section {} rhythm mean {mean:+.1} ms",
            g.key
        );
    }
}

#[test]
fn a_slow_down_is_negative_drift_and_a_steady_take_has_none() {
    let (engine, id, score) = etude_engine();
    let slow = presets::etude_speedup(2, -10.0).perform(&score);
    let (slow_take, _) = analysed_take(&engine, &id, &slow, "slow-down");
    let r = report_of(&engine, &slow_take);
    let b = pass_of(&r, SPEEDUP_SECTION);
    assert!(
        (b.drift_percent + 10.0).abs() <= 3.0,
        "drift of section B is {:+.2} %, expected about -10",
        b.drift_percent
    );
    assert!(b.end_qpm < b.start_qpm);
    for n in &r.notes {
        let truth = true_onset_deviation_ms(&slow, &n.note_id);
        assert!(
            (n.onset_deviation_ms.unwrap() - truth).abs() <= ONSET_TOLERANCE_S * 1000.0,
            "{n:?}"
        );
    }

    let (steady_take, _) = etude_take(&engine, &id, &score, 3);
    let steady = report_of(&engine, &steady_take);
    for p in &steady.tempo.as_ref().unwrap().section_passes {
        assert!(p.drift_percent.abs() < 3.0, "{p:?}");
        assert!((p.ratio_to_overall - 1.0).abs() < 0.02, "{p:?}");
    }
}

#[test]
fn a_steady_take_with_only_jitter_has_no_rhythm_finding() {
    // Jitter of a few milliseconds is far below the 15 ms a rhythm finding needs (ADR 0009), and
    // every note still counts in the rhythm figures.
    let (engine, id, score) = etude_engine();
    let (take, _) = etude_take(&engine, &id, &score, 4);
    let r = report_of(&engine, &take);
    assert!(
        r.common
            .findings
            .iter()
            .all(|f| f.kind != FindingKind::Rhythm),
        "{:?}",
        r.common.findings
    );
    assert_eq!(rhythm_n(&r.common.groups.by_pitch), ETUDE_NOTES);
}
