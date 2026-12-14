//! Ear training in the engine: when the rating locks, that locking never changes a stored
//! report, and unrated takes are left out of the aggregate. The acceptance scenarios of User
//! Story 5 are in `ear_training.rs`.
mod support;

use hindsight_core::*;
use std::sync::Arc;
use support::performance::presets;
use support::*;

/// A take of `score` with a clean synthetic performance, analysed successfully.
fn analysed_take(engine: &Engine, score: &Score, seed: u64) -> TakeId {
    let source = presets::clean(seed).perform(score).to_source("take");
    let take = engine.create_take(&score.summary.id, None).unwrap();
    engine.attach_source(&take.id, Arc::new(source)).unwrap();
    let a = engine.start_analysis(&take.id).unwrap();
    assert_eq!(
        wait_for_analysis(engine, &a.id).state,
        AnalysisState::Succeeded
    );
    take.id
}

/// Turn ear training on or off.
fn ear_training(engine: &Engine, on: bool) {
    engine
        .set_settings(SettingsUpdate {
            ear_training_enabled: Some(on),
        })
        .unwrap();
}

#[test]
fn the_rating_locks_with_the_first_returned_report_and_reports_never_change() {
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");
    let take = analysed_take(&engine, &score, 1);
    ear_training(&engine, true);

    // A refused report locks nothing, and a rating can be changed until a report is returned.
    // The refusal carries none of the itemised lists (FR-028).
    let refused = engine.take_report(&take).unwrap_err();
    assert_eq!(refused.kind, ErrorKind::RatingRequired);
    let shown = serde_json::to_string(&refused).unwrap();
    for list in ["missed", "extra", "jumps"] {
        assert!(!shown.contains(&format!("\"{list}\"")), "{shown}");
    }
    let first = engine.set_rating(&take, "poor").unwrap();
    assert_eq!(first.value, Rating::Poor);
    assert!(!first.locked);
    let second = engine.set_rating(&take, "average").unwrap();
    assert_eq!(second.value, Rating::Average);
    assert_eq!(engine.take(&take).unwrap().rating, Some(second));

    // The returned report carries the locked rating; so does the take.
    let report = engine.take_report(&take).unwrap();
    let in_report = report.rating.unwrap();
    assert_eq!(in_report.value, Rating::Average);
    assert!(in_report.locked);
    assert_eq!(in_report.rated_at, second.rated_at);
    // The lists are there once the rating is, and agree with the counts.
    assert_eq!(report.missed.len(), report.counts.missed);
    assert_eq!(report.extra.len(), report.counts.extra);
    assert!(report.notes.iter().all(|n| n.attempt == 1));
    assert_eq!(engine.take(&take).unwrap().rating, Some(in_report));

    // Locked: a change is refused (even to the same value) and nothing changes.
    for value in ["poor", "average"] {
        assert_eq!(
            engine.set_rating(&take, value).unwrap_err().kind,
            ErrorKind::RatingLocked
        );
    }
    assert_eq!(engine.take(&take).unwrap().rating, Some(in_report));
    // An invalid value is still `invalid_rating`, and an unknown take `not_found`.
    assert_eq!(
        engine.set_rating(&take, "great").unwrap_err().kind,
        ErrorKind::InvalidRating
    );

    // The stored report is unchanged, and asking again returns the same record.
    assert_eq!(engine.take_report(&take).unwrap(), report);
    assert_eq!(
        engine.report(&report.common.id).unwrap(),
        Report::Take(Box::new(report.clone()))
    );
}

#[test]
fn a_report_without_ear_training_neither_has_a_rating_nor_locks() {
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");
    let take = analysed_take(&engine, &score, 2);

    // A rating is accepted in any state, with ear training off.
    engine.set_rating(&take, "above_average").unwrap();
    let plain = engine.take_report(&take).unwrap();
    assert!(plain.rating.is_none());
    assert!(!engine.take(&take).unwrap().rating.unwrap().locked);
    engine.set_rating(&take, "poor").unwrap();

    // With ear training on, the first report that is returned locks.
    ear_training(&engine, true);
    let rated = engine.take_report(&take).unwrap();
    assert_ne!(rated.common.id, plain.common.id);
    assert_eq!(rated.rating.unwrap().value, Rating::Poor);
    assert!(rated.rating.unwrap().locked);
    assert_eq!(
        engine.set_rating(&take, "average").unwrap_err().kind,
        ErrorKind::RatingLocked
    );

    // The earlier report, without a rating, is still as it was.
    assert_eq!(
        engine.report(&plain.common.id).unwrap(),
        Report::Take(Box::new(plain))
    );
}

#[test]
fn a_rating_can_be_set_before_the_media_is_complete() {
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.summary.id, None).unwrap();
    let r = engine.set_rating(&take.id, "average").unwrap();
    assert_eq!(engine.take(&take.id).unwrap().rating, Some(r));
    let missing = "tak_00000000000000000000000000000000"
        .parse::<TakeId>()
        .unwrap();
    assert_eq!(
        engine.set_rating(&missing, "average").unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn unrated_takes_are_excluded_from_the_aggregate() {
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");
    let rated = analysed_take(&engine, &score, 3);
    let unrated = analysed_take(&engine, &score, 4);
    engine.set_rating(&rated, "average").unwrap();

    // Ear training off: both count.
    let off = engine.aggregate_report(&score.summary.id).unwrap();
    assert_eq!(off.included.len(), 2);
    assert_eq!(off.excluded.unrated, 0);

    ear_training(&engine, true);
    let on = engine.aggregate_report(&score.summary.id).unwrap();
    assert_ne!(on.common.id, off.common.id);
    assert_eq!(on.takes_total, 2);
    assert_eq!(on.excluded.unrated, 1);
    assert_eq!(on.included.len(), 1);
    assert_eq!(on.included[0].take_id, rated);

    // Rating the other take brings it in; the earlier aggregates stay as they were.
    engine.set_rating(&unrated, "poor").unwrap();
    let both = engine.aggregate_report(&score.summary.id).unwrap();
    assert_eq!(both.included.len(), 2);
    assert_eq!(both.excluded.unrated, 0);
    assert_eq!(
        engine.report(&on.common.id).unwrap(),
        Report::Aggregate(Box::new(on))
    );
}

#[test]
fn the_aggregate_keeps_unrated_takes_out_and_has_no_itemised_lists() {
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");
    let rated = analysed_take(&engine, &score, 5);
    let _unrated = analysed_take(&engine, &score, 6);
    ear_training(&engine, true);
    engine.set_rating(&rated, "average").unwrap();

    let aggregate = engine.aggregate_report(&score.summary.id).unwrap();
    assert_eq!(aggregate.takes_total, 2);
    assert_eq!(aggregate.excluded.unrated, 1);
    assert_eq!(aggregate.included.len(), 1);
    assert_eq!(aggregate.included[0].take_id, rated);
    let json = serde_json::to_value(&aggregate).unwrap();
    for list in ["missed", "extra", "jumps", "notes"] {
        assert!(json.get(list).is_none(), "aggregate has `{list}`");
    }
    assert_serialises_valid("AggregateReport", &aggregate);
}
