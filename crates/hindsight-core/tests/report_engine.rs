//! The engine's report methods: readiness, immutability, and returning the existing
//! record when nothing changed. The content of reports is tested by the report suites.
mod support;

use hindsight_core::*;
use std::sync::Arc;
use support::performance::presets;
use support::*;

/// A take of `scale_g_major` with a finished, successful analysis.
fn analysed_take(engine: &Engine, score: &Score, seed: u64) -> TakeId {
    let source = presets::clean(seed).perform(score).to_source("take");
    let take = engine.create_take(&score.summary.id, None).unwrap();
    engine.attach_source(&take.id, Arc::new(source)).unwrap();
    let a = engine.start_analysis(&take.id).unwrap();
    let done = wait_for_analysis(engine, &a.id);
    assert_eq!(done.state, AnalysisState::Succeeded);
    take.id
}

#[test]
fn a_report_needs_a_finished_analysis() {
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.summary.id, None).unwrap();
    let e = engine.take_report(&take.id).unwrap_err();
    assert_eq!(e.kind, ErrorKind::TakeNotComplete);

    let source = presets::clean(1).perform(&score).to_source("take");
    engine.attach_source(&take.id, Arc::new(source)).unwrap();
    let e = engine.take_report(&take.id).unwrap_err();
    assert_eq!(e.kind, ErrorKind::AnalysisNotReady);
    assert!(e.detail["state"].is_null());

    let a = engine.start_analysis(&take.id).unwrap();
    // Until the job finishes the answer is `analysis_not_ready` with its state and progress.
    // A fast job may already be done by now, in which case the report is returned instead.
    match engine.take_report(&take.id) {
        Err(e) => {
            assert_eq!(e.kind, ErrorKind::AnalysisNotReady);
            assert!(matches!(
                e.detail["state"].as_str(),
                Some("queued" | "running")
            ));
            assert!(e.detail["progress"]["stage"].is_string());
            assert!(e.detail["progress"]["fraction"].is_number());
        }
        Ok(r) => assert_eq!(r.analysis_id, a.id),
    }
    wait_for_analysis(&engine, &a.id);
    assert!(engine.take_report(&take.id).is_ok());
    assert_eq!(
        engine
            .take_report(
                &"tak_00000000000000000000000000000000"
                    .parse::<TakeId>()
                    .unwrap()
            )
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
}

#[test]
fn the_existing_record_is_returned_until_something_changes() {
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");
    let id = &score.summary.id;
    let take = analysed_take(&engine, &score, 2);

    let first = engine.take_report(&take).unwrap();
    assert_eq!(first.common.score_review_status, ReviewStatus::Unreviewed);
    assert!(first.common.unreviewed_notice.is_some());
    assert!(first.rating.is_none());
    assert_eq!(engine.take_report(&take).unwrap(), first, "same record");

    // A changed review status gives a new report; the old one stays as it was.
    engine.set_review_status(id, ReviewStatus::Checked).unwrap();
    let second = engine.take_report(&take).unwrap();
    assert_ne!(second.common.id, first.common.id);
    assert_eq!(second.common.score_review_status, ReviewStatus::Checked);
    assert!(second.common.unreviewed_notice.is_none());
    match engine.report(&first.common.id).unwrap() {
        Report::Take(r) => assert_eq!(*r, first),
        other => panic!("{other:?}"),
    }
    assert_eq!(engine.take_report(&take).unwrap(), second);

    // A new analysis gives a new report as well.
    let again = engine.start_analysis(&take).unwrap();
    wait_for_analysis(&engine, &again.id);
    let third = engine.take_report(&take).unwrap();
    assert_eq!(third.analysis_id, again.id);
    assert_ne!(third.common.id, second.common.id);

    assert_eq!(
        engine
            .report(
                &"rep_00000000000000000000000000000000"
                    .parse::<ReportId>()
                    .unwrap()
            )
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
}

#[test]
fn the_aggregate_is_stored_and_rebuilt_only_when_its_inputs_change() {
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");
    let id = &score.summary.id;
    assert_eq!(
        engine
            .aggregate_report(
                &"scr_00000000000000000000000000000000"
                    .parse::<ScoreId>()
                    .unwrap()
            )
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );

    let t1 = analysed_take(&engine, &score, 3);
    let _unanalysed = engine.create_take(id, None).unwrap();
    let one = engine.aggregate_report(id).unwrap();
    assert_eq!(one.takes_total, 2);
    assert_eq!(one.included.len(), 1);
    assert_eq!(one.excluded.not_analysed, 1);
    assert!(one.common.low_sample);
    assert_eq!(engine.aggregate_report(id).unwrap(), one);

    let t2 = analysed_take(&engine, &score, 4);
    let two = engine.aggregate_report(id).unwrap();
    assert_ne!(two.common.id, one.common.id);
    assert_eq!(two.included.len(), 2);
    assert_eq!(two.takes_total, 3);
    assert!(two.included.iter().any(|i| i.take_id == t1));
    assert!(two.included.iter().any(|i| i.take_id == t2));

    match engine.report(&one.common.id).unwrap() {
        Report::Aggregate(r) => assert_eq!(*r, one, "the earlier aggregate is unchanged"),
        other => panic!("{other:?}"),
    }
    assert_valid_json("AggregateReport", &two);
}

/// Validate `value` against `$defs/<def>` of the types schema.
fn assert_valid_json<T: serde::Serialize>(def: &str, value: &T) {
    assert_valid(def, &serde_json::to_value(value).unwrap());
}
