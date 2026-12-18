//! US4: the take report (FR-011a, FR-013 to FR-017, SC-008).
//!
//! Every expectation comes from the planner's ground truth (`support::performance::Truth`), from
//! the score model the engine returns, or from the reference and findings rules (ADR 0006,
//! ADR 0009, FR-018).
mod analysis_common;
mod report_common;
mod support;

use analysis_common::*;
use hindsight_core::*;
use report_common::*;
use std::time::{Duration, Instant};
use support::performance::presets;
use support::*;

#[test]
fn scenario_4_1_a_clean_take_reports_the_truth_within_tolerance() {
    let (engine, id, score) = etude_engine();
    let perf = presets::etude_known(2, -12.0).perform(&score);
    let (take, analysis) = analysed_take(&engine, &id, &perf, "known");
    assert_analysed(&analysis, 0.80);
    let r = report_of(&engine, &take);

    // Identity and the named reference (FR-013, SC-008).
    assert_common(&r.common, ReviewStatus::Unreviewed, ReportKind::Take);
    assert_eq!(r.common.score_id, id);
    assert_eq!(r.take_id, take);
    assert_eq!(r.analysis_id, analysis.id);
    assert_eq!(r.outcome, Outcome::Analysed);
    assert!(r.outcome_reason.is_none());
    assert!(r.rating.is_none(), "ear training is off");
    assert_eq!(
        r.common.methods.analysis_versions,
        std::slice::from_ref(&analysis.versions.analysis_version)
    );

    // The tuning offset: the player's A, -12 cents, within 3 cents (SC-005).
    let offset = r.tuning_offset_cents.expect("tuning offset");
    assert!(
        (offset - perf.truth.tuning_offset_cents).abs() <= TUNING_TOLERANCE_CENTS,
        "tuning offset {offset}, truth {}",
        perf.truth.tuning_offset_cents
    );
    assert_eq!(offset, result_of(&analysis).tuning_offset_cents);
    let alignment = r.alignment.as_ref().expect("alignment");
    assert!(alignment.confidence >= 0.80 && !alignment.low_confidence);
    assert_eq!(alignment.threshold, 0.60);

    // Per note: the right score note, pitch deviation within 5 cents, onset deviation within 20 ms.
    let truth = truth_by_note_id(&perf);
    let notes_by_id = score_notes_by_id(&score);
    let measures = score.measures.as_ref().unwrap();
    assert_eq!(r.notes.len(), ETUDE_NOTES);
    for n in &r.notes {
        let t = truth[n.note_id.as_str()];
        let s = notes_by_id[n.note_id.as_str()];
        let who = format!("{} ({})", n.note_id, n.pitch);
        assert_eq!(n.pitch, t.pitch, "{who}");
        assert_eq!(n.pitch, s.pitch.name, "{who}");
        assert_eq!(n.measure_number, measures[s.measure_index].number, "{who}");
        assert_eq!(n.section_id, s.section_id, "{who}");
        assert_eq!(n.pass, 1, "{who}");
        assert_eq!(n.string, s.string, "{who}");
        assert_eq!(n.position, s.position, "{who}");
        assert_eq!(n.subdivision, s.subdivision.as_str(), "{who}");
        assert_eq!(n.status, MatchStatus::Correct, "{who}");
        let dev = n
            .deviation_cents
            .unwrap_or_else(|| panic!("{who}: no deviation"));
        let true_dev = t.true_deviation_cents.unwrap();
        assert!(
            (dev - true_dev).abs() <= PITCH_TOLERANCE_CENTS,
            "{who}: deviation {dev:+.2}, true {true_dev:+.2} cents"
        );
        let onset_dev = n
            .onset_deviation_ms
            .unwrap_or_else(|| panic!("{who}: no onset deviation"));
        let true_onset_dev = (t.onset_s - t.scheduled_onset_s) * 1000.0;
        assert!(
            (onset_dev - true_onset_dev).abs() <= ONSET_TOLERANCE_S * 1000.0,
            "{who}: onset deviation {onset_dev:+.1} ms, true {true_onset_dev:+.1} ms"
        );
    }
    // The onset deviation in beats is there wherever the milliseconds are, with the same sign, and
    // agrees with them at the tempo played (FR-029).
    let spb = 60.0 / tempo_qpm_of(&r);
    for n in &r.notes {
        let ms = n.onset_deviation_ms.expect("milliseconds");
        let b = n
            .onset_deviation_beats
            .unwrap_or_else(|| panic!("{}: milliseconds but no beats", n.note_id));
        assert!(
            (ms / 1000.0 - b * spb).abs() <= 0.003,
            "{}: {ms:+.1} ms and {b:+.4} beats at {spb:.3} s per beat",
            n.note_id
        );
        assert!(
            ms.abs() < 2.0 || ms.signum() == b.signum() || b == 0.0,
            "{n:?}"
        );
    }
    for dim in all_dimensions(&r.common.groups) {
        assert_beats_n_match(dim);
    }
    assert_eq!(rhythm_beats_n(&r.common.groups.by_pitch), ETUDE_NOTES);
    // The per-note list is in playing order.
    let beats: Vec<f64> = r.notes.iter().map(|n| n.beat.to_f64()).collect();
    assert!(beats.windows(2).all(|w| w[0] < w[1]), "beats must ascend");

    // Counts.
    assert_eq!(r.counts.matched, ETUDE_NOTES);
    assert_eq!(r.counts.correct, ETUDE_NOTES);
    assert_eq!(r.counts.wrong_pitch, 0);
    assert_eq!(r.counts.extra, 0);
    assert_eq!(r.counts.missed, 0);
    assert_eq!(r.counts.excluded, ExcludedCounts::default());

    // Tempo: one pass per section, steady, close to the played tempo.
    let tempo = r.tempo.as_ref().expect("tempo");
    assert!((tempo.overall_qpm.unwrap() - 96.0).abs() < 4.0);
    let passes: Vec<(&str, usize)> = tempo
        .section_passes
        .iter()
        .map(|p| (p.section_id.as_str(), p.pass))
        .collect();
    assert_eq!(passes, [("s1", 1), ("s2", 1), ("s3", 1)]);

    // Groups: every dimension, with n, and the totals add up to the notes with that marking.
    let g = &r.common.groups;
    let marks = markings_of(&score);
    assert_eq!(marks.notes, ETUDE_NOTES);
    assert_eq!(intonation_n(&g.by_pitch), ETUDE_NOTES);
    assert_eq!(rhythm_n(&g.by_pitch), ETUDE_NOTES);
    assert_eq!(intonation_n(&g.by_string), marks.with_string);
    assert_eq!(intonation_n(&g.by_position), marks.with_position);
    assert_eq!(intonation_n(&g.by_section), ETUDE_NOTES);
    assert_eq!(intonation_n(&g.by_subdivision), ETUDE_NOTES);
    assert_eq!(keys(&g.by_string), ["A", "D"]);
    assert_eq!(keys(&g.by_section), ["s1", "s2", "s3"]);
    assert_eq!(
        keys(&g.by_subdivision),
        ["beat", "1/2", "1/4", "3/4", "1/3", "2/3"]
    );
    // Known deviations: the C#4 group's mean follows the truth (SC-005 gives 5 cents per note).
    for (pitch, expected) in [("C#4", -18.0), ("F#3", 9.0), ("G3", -11.0), ("B3", 5.0)] {
        let mean = group(&g.by_pitch, pitch).intonation_cents.mean.unwrap();
        assert!(
            (mean - expected).abs() <= 3.0,
            "{pitch}: mean {mean:+.1}, truth {expected:+}"
        );
    }
    let c = group(&g.by_pitch, "C#4");
    assert_eq!((c.intonation_cents.n, c.takes), (ETUDE_C_SHARP_4, 1));

    // The grouping exclusions count notes without a string marking and without a position.
    assert_eq!(
        r.common.grouping_exclusions.no_string_marking,
        marks.no_string()
    );
    assert_eq!(
        r.common.grouping_exclusions.no_position,
        marks.no_position()
    );

    // Findings (FR-016): the C#4 finding, with its sample count and qualifiers.
    assert!(!r.common.low_sample);
    let f = r
        .common
        .findings
        .iter()
        .find(|f| f.group.dimension == "pitch" && f.group.key == "C#4")
        .unwrap_or_else(|| panic!("no C#4 finding in {:?}", r.common.findings));
    assert_eq!(f.kind, FindingKind::Intonation);
    assert_eq!((f.n, f.takes, f.unit), (ETUDE_C_SHARP_4, 1, Unit::Cents));
    assert!((f.mean + 18.0).abs() <= 3.0, "{f:?}");
    assert!(f.text.starts_with("C#4 averages -1"), "{}", f.text);
    assert!(
        f.text.ends_with(&format!(", n=10, {C_SHARP_FINDING_TAIL}")),
        "{}",
        f.text
    );
    assert_eq!(f.qualifiers, ["mostly on the A string", "after a shift"]);

    // The same record by id, and on the wire.
    match engine.report(&r.common.id).expect("report by id") {
        Report::Take(by_id) => assert_eq!(*by_id, r),
        other => panic!("not a take report: {other:?}"),
    }
    assert_serialises_valid("TakeReport", &r);
    assert_json_report_shape(&serde_json::to_value(&r).unwrap());
}

#[test]
fn scenario_4_3_an_unreviewed_score_gives_a_notice_and_old_reports_keep_it() {
    let (engine, id, score) = etude_engine();
    let (take, _) = etude_take(&engine, &id, &score, 1);

    let before = report_of(&engine, &take);
    assert_eq!(before.common.score_review_status, ReviewStatus::Unreviewed);
    let notice = before.common.unreviewed_notice.clone().expect("a notice");
    assert!(notice.contains("unreviewed"), "{notice}");
    assert_common(&before.common, ReviewStatus::Unreviewed, ReportKind::Take);

    // The score is checked: a new report has no notice and says so.
    engine
        .set_review_status(&id, ReviewStatus::Checked)
        .unwrap();
    let after = report_of(&engine, &take);
    assert_ne!(after.common.id, before.common.id, "a new report");
    assert_eq!(after.common.score_review_status, ReviewStatus::Checked);
    assert!(after.common.unreviewed_notice.is_none());
    assert_common(&after.common, ReviewStatus::Checked, ReportKind::Take);
    // The figures are the same: only the status changed.
    assert_eq!(after.analysis_id, before.analysis_id);
    assert_eq!(after.notes, before.notes);
    assert_eq!(after.common.groups, before.common.groups);
    assert_eq!(after.common.findings, before.common.findings);

    // The old report, fetched by id, still has its notice and its status.
    let Report::Take(old) = engine.report(&before.common.id).unwrap() else {
        panic!("not a take report");
    };
    assert_eq!(*old, before);
    assert_eq!(old.common.score_review_status, ReviewStatus::Unreviewed);
    assert_eq!(
        old.common.unreviewed_notice.as_deref(),
        Some(notice.as_str())
    );

    // `corrected` also drops the notice.
    engine
        .set_review_status(&id, ReviewStatus::Corrected)
        .unwrap();
    let corrected = report_of(&engine, &take);
    assert_eq!(
        corrected.common.score_review_status,
        ReviewStatus::Corrected
    );
    assert!(corrected.common.unreviewed_notice.is_none());
    assert_json_report_shape(&serde_json::to_value(&corrected).unwrap());
}

#[test]
fn reports_are_immutable_records_until_the_analysis_or_the_review_status_changes() {
    let (engine, id, score) = etude_engine();
    let (take, first) = etude_take(&engine, &id, &score, 1);

    // Nothing changed: the same record, whole.
    let r1 = report_of(&engine, &take);
    let again = report_of(&engine, &take);
    assert_eq!(again, r1);
    assert_eq!(again.common.id, r1.common.id);
    assert_eq!(again.common.created_at, r1.common.created_at);
    assert_eq!(r1.analysis_id, first.id);

    // The review status changes: a new record. The old one stays as it was.
    engine
        .set_review_status(&id, ReviewStatus::Checked)
        .unwrap();
    let r2 = report_of(&engine, &take);
    assert_ne!(r2.common.id, r1.common.id);
    assert_eq!(r2.analysis_id, first.id);
    assert_eq!(report_of(&engine, &take), r2, "and again the same record");
    let Report::Take(old) = engine.report(&r1.common.id).unwrap() else {
        panic!("not a take report")
    };
    assert_eq!(*old, r1);
    assert_eq!(old.common.score_review_status, ReviewStatus::Unreviewed);

    // A new analysis finishes: a new record for the new analysis. Both earlier ones stay.
    let second = run_analysis(&engine, &take);
    assert_ne!(second.id, first.id);
    assert_eq!(
        second.result_digest, first.result_digest,
        "same input, same result"
    );
    let r3 = report_of(&engine, &take);
    assert_ne!(r3.common.id, r2.common.id);
    assert_ne!(r3.common.id, r1.common.id);
    assert_eq!(r3.analysis_id, second.id);
    assert_eq!(r3.common.score_review_status, ReviewStatus::Checked);
    assert_eq!(
        r3.common.groups, r2.common.groups,
        "the same result gives the same figures"
    );
    assert_eq!(report_of(&engine, &take), r3);
    for old in [&r1, &r2] {
        let Report::Take(fetched) = engine.report(&old.common.id).unwrap() else {
            panic!("not a take report")
        };
        assert_eq!(*fetched, *old);
    }
    assert_eq!(
        engine
            .report(&r2.common.id)
            .map(|r| r.common().score_review_status)
            .unwrap(),
        ReviewStatus::Checked
    );

    // An unknown report id is `not_found`.
    expect_err(engine.report(&ghost_report_id()), ErrorKind::NotFound);
}

#[test]
fn a_take_of_a_different_piece_gives_a_low_confidence_report_without_notes() {
    let (engine, id, _etude) = etude_engine();
    let (_, other) = import(&engine, "other_piece.musicxml");
    let perf = presets::different_piece(1).perform(&other);
    let (take, analysis) = analysed_take(&engine, &id, &perf, "wrong piece");
    assert_eq!(analysis.outcome, Some(Outcome::LowConfidence));

    let r = report_of(&engine, &take);
    assert_common(&r.common, ReviewStatus::Unreviewed, ReportKind::Take);
    assert_eq!(r.outcome, Outcome::LowConfidence);
    let reason = r.outcome_reason.as_ref().expect("a reason");
    assert_eq!(Some(reason), analysis.outcome_reason.as_ref());
    assert!(!reason.code.is_empty() && !reason.message.is_empty());
    assert_eq!(r.analysis_id, analysis.id);

    // FR-011a: no per-note deviations (so no beats figures), no groups, no findings.
    assert!(r.notes.is_empty());
    assert_eq!(rhythm_beats_n(&r.common.groups.by_pitch), 0);
    assert!(
        all_groups(&r.common.groups).is_empty(),
        "{:?}",
        r.common.groups
    );
    assert!(r.common.findings.is_empty());
    assert!(r.common.low_sample);
    assert_eq!(r.common.grouping_exclusions, GroupingExclusions::default());
    // The tuning offset is still given, and the alignment says why the take is left out.
    assert_eq!(
        r.tuning_offset_cents,
        Some(result_of(&analysis).tuning_offset_cents)
    );
    let alignment = r.alignment.as_ref().expect("alignment");
    assert!(alignment.low_confidence);
    assert!(alignment.confidence < alignment.threshold);
    assert_eq!(alignment.threshold, 0.60);

    assert_serialises_valid("TakeReport", &r);
    assert_json_report_shape(&serde_json::to_value(&r).unwrap());
}

#[test]
fn silent_and_too_short_takes_give_a_not_analysable_report_with_only_the_common_fields() {
    let (engine, id, score) = etude_engine();
    let cases = [
        ("silent", presets::silence(5.0), "silent"),
        (
            "too short",
            presets::too_short(1).perform(&score),
            "too_short",
        ),
    ];
    for (name, perf, code) in cases {
        let (take, analysis) = analysed_take(&engine, &id, &perf, name);
        assert_eq!(analysis.outcome, Some(Outcome::NotAnalysable), "{name}");
        let r = report_of(&engine, &take);
        assert_common(&r.common, ReviewStatus::Unreviewed, ReportKind::Take);
        assert_eq!(r.outcome, Outcome::NotAnalysable, "{name}");
        let reason = r.outcome_reason.as_ref().expect("a reason");
        assert_eq!(reason.code, code, "{name}");
        assert!(!reason.message.is_empty());
        assert_eq!(r.analysis_id, analysis.id);
        // Nothing but the common fields, the outcome and the reason.
        assert!(r.tuning_offset_cents.is_none(), "{name}");
        assert!(r.alignment.is_none(), "{name}");
        assert!(r.tempo.is_none(), "{name}");
        assert!(r.notes.is_empty(), "{name}");
        assert!(all_groups(&r.common.groups).is_empty(), "{name}");
        assert!(r.common.findings.is_empty(), "{name}");
        assert_eq!(r.common.grouping_exclusions, GroupingExclusions::default());
        assert_eq!(
            r.counts,
            ReportCounts {
                matched: 0,
                correct: 0,
                wrong_pitch: 0,
                extra: 0,
                missed: 0,
                excluded: ExcludedCounts::default(),
            },
            "{name}"
        );
        assert_serialises_valid("TakeReport", &r);
        assert_json_report_shape(&serde_json::to_value(&r).unwrap());
    }
}

#[test]
fn a_report_before_any_finished_analysis_is_analysis_not_ready() {
    let (engine, id, score) = etude_engine();
    // Not complete: the silence rule comes first.
    let receiving = engine.create_take(&id, None).unwrap();
    expect_err(
        engine.take_report(&receiving.id),
        ErrorKind::TakeNotComplete,
    );
    // Unknown take.
    let ghost: TakeId = "tak_00000000000000000000000000000000".parse().unwrap();
    expect_err(engine.take_report(&ghost), ErrorKind::NotFound);
    // Complete, but never analysed.
    let perf = presets::etude_marked(1).perform(&score);
    let take = take_with(&engine, &id, &perf, "never analysed");
    let e = expect_err(engine.take_report(&take), ErrorKind::AnalysisNotReady);
    assert!(
        e.message.contains(&take.to_string()) || e.message.contains("analysis"),
        "{e}"
    );
    assert_serialises_valid("Error", &e);
}

#[test]
fn analysis_not_ready_while_a_job_is_queued_or_running_carries_state_and_progress() {
    let (engine, id, score) = etude_engine();
    // A take that already has a finished analysis, to see that a queued re-run does not hide it.
    let (done_take, done) = etude_take(&engine, &id, &score, 1);
    let before = report_of(&engine, &done_take);

    // A long take keeps the single worker busy for a while.
    let long = presets::etude_marked(2)
        .with_repeat_until(240.0)
        .perform(&score);
    let long_take = take_with(&engine, &id, &long, "long");
    let short = presets::etude_marked(3).perform(&score);
    let queued_take = take_with(&engine, &id, &short, "waits");

    let long_job = engine.start_analysis(&long_take).unwrap();
    assert_eq!(long_job.state, AnalysisState::Queued);
    let queued_job = engine.start_analysis(&queued_take).unwrap();
    let rerun = engine.start_analysis(&done_take).unwrap();

    // The second job waits behind the first: queued, with a stage and a fraction.
    let e = expect_err(
        engine.take_report(&queued_take),
        ErrorKind::AnalysisNotReady,
    );
    let (state, stage, fraction) = not_ready_state(&e);
    assert_eq!(
        (state.as_str(), stage.as_str(), fraction),
        ("queued", "queued", 0.0),
        "{e}"
    );
    assert_serialises_valid("Error", &e);

    // The first job is running: poll until it is, then ask while it runs.
    let started = Instant::now();
    loop {
        let a = engine.analysis(&long_job.id).unwrap();
        match a.state {
            AnalysisState::Running => break,
            AnalysisState::Queued => {}
            other => panic!("the long job is {other:?} before it was seen running"),
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the job never started"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    let e = expect_err(engine.take_report(&long_take), ErrorKind::AnalysisNotReady);
    let (state, stage, fraction) = not_ready_state(&e);
    assert_eq!(state, "running", "{e}");
    assert!(
        [
            "decoding",
            "pitch",
            "onsets",
            "aligning",
            "reporting",
            "queued"
        ]
        .contains(&stage.as_str()),
        "stage {stage}"
    );
    assert!((0.0..=1.0).contains(&fraction), "fraction {fraction}");
    assert_serialises_valid("Error", &e);

    // A queued re-run of a take with a finished analysis does not hide that analysis: the report
    // is still the one for the latest SUCCESSFUL analysis, and the same record.
    let still = report_of(&engine, &done_take);
    assert_eq!(still, before);
    assert_eq!(still.analysis_id, done.id);

    // When the jobs have finished the reports are there.
    for job in [&long_job.id, &queued_job.id, &rerun.id] {
        let a = wait_for_analysis(&engine, job);
        assert_eq!(a.state, AnalysisState::Succeeded, "{:?}", a.error);
    }
    assert_eq!(report_of(&engine, &long_take).outcome, Outcome::Analysed);
    assert_eq!(report_of(&engine, &queued_take).outcome, Outcome::Analysed);
    let after = report_of(&engine, &done_take);
    assert_eq!(after.analysis_id, rerun.id, "the new analysis has finished");
    assert_ne!(after.common.id, before.common.id);
}

#[test]
fn the_etude_fixture_has_the_structure_the_report_tests_rely_on() {
    let (_, _, score) = etude_engine();
    assert!(score.summary.consistency.consistent);
    assert_eq!(
        (score.summary.measure_count, score.summary.note_count),
        (12, ETUDE_NOTES)
    );
    let sections = score.sections.as_ref().unwrap();
    let labels: Vec<_> = sections
        .iter()
        .map(|s| (s.id.as_str(), s.label.as_str()))
        .collect();
    assert_eq!(labels, [("s1", "A"), ("s2", "B"), ("s3", "C")]);
    let notes = score.notes.as_ref().unwrap();
    // Every subdivision of the beat occurs.
    let mut subs: Vec<&str> = notes.iter().map(|n| n.subdivision.as_str()).collect();
    subs.sort_unstable();
    subs.dedup();
    assert_eq!(subs, ["1/2", "1/3", "1/4", "2/3", "3/4", "beat"]);
    // C#4: ten, eight of them on the A string with a position, two unmarked.
    let c: Vec<_> = notes.iter().filter(|n| n.pitch.name == "C#4").collect();
    assert_eq!(c.len(), ETUDE_C_SHARP_4);
    assert_eq!(
        c.iter()
            .filter(|n| n.string == Some(1) && n.position.is_some())
            .count(),
        8
    );
    assert_eq!(c.iter().filter(|n| n.string.is_none()).count(), 2);
    // Markings: some notes unmarked, two with a string only.
    let m = markings_of(&score);
    assert_eq!((m.no_string(), m.no_position()), (31, 33));
    assert_eq!(
        notes
            .iter()
            .filter(|n| n.string.is_some() && n.position.is_none())
            .count(),
        2
    );
    assert!(
        notes
            .iter()
            .filter(|n| n.string.is_some())
            .all(|n| matches!(n.string, Some(1 | 2)))
    );
}

/// First event of a 1-based bar in the unfolded playing order.
fn first_event_of_bar(score: &Score, bar: usize) -> usize {
    score
        .unfolded
        .as_ref()
        .unwrap()
        .events
        .iter()
        .find(|e| e.occurrence >= bar - 1)
        .unwrap()
        .index
}

/// The first note id of an unfolded event.
fn first_note_of_event(score: &Score, event: usize) -> String {
    score.unfolded.as_ref().unwrap().events[event].note_ids[0].clone()
}

/// True for a pitch name of a letter, optional sharps and an octave, so never a flat.
fn is_sharps_only_name(name: &str) -> bool {
    let rest = name[1..].trim_start_matches('#');
    name.starts_with(|c: char| ('A'..='G').contains(&c)) && rest.parse::<i32>().is_ok()
}

#[test]
fn scenario_4_7_a_restart_take_lists_the_restart_and_numbers_the_replayed_notes() {
    // The player takes bars 1 to 8 and two notes of bar 9, then starts bar 9 again.
    let engine = test_engine();
    let (id, score) = import(&engine, "scale_g_major.musicxml");
    let perf = presets::restart_at_bar(22, 9, 2).perform(&score);
    let (take, _) = analysed_take(&engine, &id, &perf, "restart");
    let r = report_of(&engine, &take);
    assert_eq!(r.outcome, Outcome::Analysed);

    // The lists agree with the counts.
    assert_eq!(r.missed.len(), r.counts.missed);
    assert_eq!(r.extra.len(), r.counts.extra);
    assert_eq!(r.notes.len(), 64 + 2);

    // One restart, from the second note of bar 9 back to its first.
    let bar9 = first_event_of_bar(&score, 9);
    assert_eq!(r.jumps.len(), 1, "{:?}", r.jumps);
    let j = &r.jumps[0];
    assert_eq!(j.kind, JumpKind::Restart);
    assert_eq!(
        (j.from_measure_number.as_str(), j.to_measure_number.as_str()),
        ("9", "9")
    );
    assert_eq!(
        j.from_note_id.as_deref(),
        Some(first_note_of_event(&score, bar9 + 1).as_str())
    );
    assert_eq!(
        j.to_note_id.as_deref(),
        Some(first_note_of_event(&score, bar9).as_str())
    );
    assert!((j.at_seconds - perf.truth.jumps[0].at_s).abs() <= ONSET_TOLERANCE_S);

    // Every note is attempt 1, except the two notes of bar 9 played a second time.
    let replayed = [
        first_note_of_event(&score, bar9),
        first_note_of_event(&score, bar9 + 1),
    ];
    let attempts_of = |note_id: &str| -> Vec<usize> {
        r.notes
            .iter()
            .filter(|n| n.note_id == note_id)
            .map(|n| n.attempt)
            .collect()
    };
    for note_id in &replayed {
        assert_eq!(attempts_of(note_id), [1, 2], "{note_id}");
    }
    let twice = r.notes.iter().filter(|n| n.attempt == 2).count();
    assert_eq!(twice, 2);
    assert!(
        r.notes
            .iter()
            .all(|n| n.attempt == 1 || replayed.contains(&n.note_id))
    );

    // Each extra has a time, a sharps-only name, and a note it follows (null only before the
    // first match).
    let first_onset = perf.truth.notes[0].onset_s;
    for e in &r.extra {
        assert!(e.onset_seconds >= 0.0 && e.onset_seconds <= perf.duration_s());
        assert!(is_sharps_only_name(&e.pitch), "{}", e.pitch);
        if e.after_note_id.is_none() {
            assert!(e.onset_seconds < first_onset, "{e:?}");
        } else {
            assert!(
                r.notes
                    .iter()
                    .any(|n| Some(&n.note_id) == e.after_note_id.as_ref())
            );
        }
    }
    assert_serialises_valid("TakeReport", &r);
}

#[test]
fn scenario_4_7_a_skip_take_lists_the_missed_notes_and_the_skip() {
    // Bars 10 to 13 are not played: bar 14 follows bar 9.
    let engine = test_engine();
    let (id, score) = import(&engine, "scale_g_major.musicxml");
    let perf = presets::skip_bars(1, 10, 13).perform(&score);
    let (take, _) = analysed_take(&engine, &id, &perf, "skip");
    let r = report_of(&engine, &take);
    assert_eq!(r.outcome, Outcome::Analysed);

    assert_eq!(r.counts.missed, 16);
    assert_eq!(r.missed.len(), r.counts.missed);
    assert_eq!(r.extra.len(), r.counts.extra);
    let want: Vec<String> = (10..=13)
        .flat_map(|bar| {
            let first = first_event_of_bar(&score, bar);
            (first..first + 4)
                .map(|e| first_note_of_event(&score, e))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut got: Vec<&str> = r.missed.iter().map(|m| m.note_id.as_str()).collect();
    got.sort_unstable();
    let mut want_sorted: Vec<&str> = want.iter().map(String::as_str).collect();
    want_sorted.sort_unstable();
    assert_eq!(got, want_sorted);
    for m in &r.missed {
        assert!(
            ["10", "11", "12", "13"].contains(&m.measure_number.as_str()),
            "{m:?}"
        );
        assert_eq!((m.section_id.as_str(), m.pass), ("s1", 1));
    }

    assert_eq!(r.jumps.len(), 1, "{:?}", r.jumps);
    let j = &r.jumps[0];
    assert_eq!(j.kind, JumpKind::SkipForward);
    assert_eq!(
        (j.from_measure_number.as_str(), j.to_measure_number.as_str()),
        ("9", "14")
    );
    assert_eq!(
        j.from_note_id.as_deref(),
        Some(first_note_of_event(&score, first_event_of_bar(&score, 10) - 1).as_str())
    );
    assert_eq!(
        j.to_note_id.as_deref(),
        Some(first_note_of_event(&score, first_event_of_bar(&score, 14)).as_str())
    );
    assert!(r.notes.iter().all(|n| n.attempt == 1));
    assert_serialises_valid("TakeReport", &r);
}

#[test]
fn a_clean_take_has_empty_jumps_and_every_attempt_is_1() {
    let (engine, id, score) = etude_engine();
    let (take, _) = etude_take(&engine, &id, &score, 5);
    let r = report_of(&engine, &take);
    assert!(r.jumps.is_empty() && r.missed.is_empty() && r.extra.is_empty());
    assert!(r.notes.iter().all(|n| n.attempt == 1));
}

/// The overall tempo of a take report.
fn tempo_qpm_of(r: &TakeReport) -> f64 {
    r.tempo.as_ref().and_then(|t| t.overall_qpm).expect("tempo")
}

/// The five lists of groups.
fn all_dimensions(g: &Groups) -> [&[GroupStat]; 5] {
    [
        &g.by_pitch,
        &g.by_string,
        &g.by_position,
        &g.by_section,
        &g.by_subdivision,
    ]
}
