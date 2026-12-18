//! US5: self-rating before the report (FR-018).
//!
//! With ear training on, a take report is refused until the player has rated the take. The rating
//! can change until the report has first been returned, and is locked after that, so it stays a
//! judgement made before seeing the report.
mod analysis_common;
mod report_common;
mod support;

use analysis_common::*;
use hindsight_core::*;
use report_common::*;
use std::sync::Arc;
use support::performance::presets;
use support::*;

/// Turn ear training on.
fn ear_on(engine: &Engine) {
    let s = engine
        .set_settings(SettingsUpdate {
            ear_training_enabled: Some(true),
        })
        .expect("set_settings");
    assert!(s.ear_training_enabled);
}

/// Turn ear training off.
fn ear_off(engine: &Engine) {
    let s = engine
        .set_settings(SettingsUpdate {
            ear_training_enabled: Some(false),
        })
        .expect("set_settings");
    assert!(!s.ear_training_enabled);
}

/// The three allowed values must all be named.
fn assert_names_the_ratings(text: &str) {
    for name in ["poor", "average", "above_average"] {
        assert!(text.contains(name), "`{text}` does not name `{name}`");
    }
}

/// An engine with the etude and one analysed take.
fn one_take() -> (Engine, ScoreId, Score, TakeId) {
    let (engine, id, score) = etude_engine();
    let (take, _) = etude_take(&engine, &id, &score, 1);
    (engine, id, score, take)
}

#[test]
fn ear_training_is_off_by_default_and_toggles_through_set_settings() {
    let engine = test_engine();
    assert!(!engine.settings().unwrap().ear_training_enabled);
    assert_serialises_valid("Settings", &engine.settings().unwrap());

    let on = engine
        .set_settings(SettingsUpdate {
            ear_training_enabled: Some(true),
        })
        .unwrap();
    assert!(on.ear_training_enabled);
    assert_eq!(engine.settings().unwrap(), on);
    assert_serialises_valid("Settings", &on);

    // Fields left as None are kept.
    let kept = engine.set_settings(SettingsUpdate::default()).unwrap();
    assert!(kept.ear_training_enabled);
    assert!(engine.settings().unwrap().ear_training_enabled);

    let off = engine
        .set_settings(SettingsUpdate {
            ear_training_enabled: Some(false),
        })
        .unwrap();
    assert!(!off.ear_training_enabled);
    assert!(!engine.settings().unwrap().ear_training_enabled);

    // The setting belongs to one engine.
    let other = test_engine();
    ear_on(&other);
    assert!(!engine.settings().unwrap().ear_training_enabled);

    // The configuration can start an engine with ear training on.
    let started_on = Engine::new(EngineConfig {
        ear_training_enabled: true,
        ..EngineConfig::default()
    })
    .unwrap();
    assert!(started_on.settings().unwrap().ear_training_enabled);
    started_on
        .set_settings(SettingsUpdate {
            ear_training_enabled: Some(false),
        })
        .unwrap();
    assert!(!started_on.settings().unwrap().ear_training_enabled);
}

#[test]
fn scenario_5_1_without_a_rating_the_report_is_refused_and_the_message_names_the_ratings() {
    let (engine, _, _, take) = one_take();
    ear_on(&engine);

    let e = expect_err(engine.take_report(&take), ErrorKind::RatingRequired);
    assert_names_the_ratings(&e.message);
    // What a CLI prints: the reason and the message.
    let shown = e.to_string();
    assert!(shown.starts_with("rating_required"), "{shown}");
    assert_names_the_ratings(&shown);
    let json = serde_json::to_value(&e).unwrap();
    assert_eq!(json["reason"], "rating_required");
    assert_names_the_ratings(json["message"].as_str().unwrap());
    assert_serialises_valid("Error", &e);

    // Nothing was shown, and nothing was rated or locked by asking.
    let t = engine.take(&take).unwrap();
    assert!(t.rating.is_none());
    assert_eq!(t.state, TakeState::Analysed);
    // Asking again gives the same answer.
    expect_err(engine.take_report(&take), ErrorKind::RatingRequired);
}

#[test]
fn the_silence_rule_comes_before_the_rating_gate() {
    let (engine, id, _) = etude_engine();
    ear_on(&engine);
    let receiving = engine.create_take(&id, None).unwrap();
    expect_err(
        engine.take_report(&receiving.id),
        ErrorKind::TakeNotComplete,
    );
}

#[test]
fn scenario_5_2_a_rated_take_reports_with_its_rating_and_the_rating_is_locked() {
    let (engine, _, _, take) = one_take();
    ear_on(&engine);

    let rated = engine.set_rating(&take, "average").expect("set_rating");
    assert_eq!(rated.value, Rating::Average);
    assert!(!rated.locked, "not locked before the report has been seen");
    assert_eq!(engine.take(&take).unwrap().rating, Some(rated));
    assert_serialises_valid("SelfRating", &rated);

    let report = report_of(&engine, &take);
    let in_report = report.rating.expect("the report carries the rating");
    assert_eq!(in_report.value, Rating::Average);
    assert!(in_report.locked, "the report has been returned: locked");
    assert_eq!(in_report.rated_at, rated.rated_at);
    assert_eq!(report.outcome, Outcome::Analysed);
    assert_common(&report.common, ReviewStatus::Unreviewed, ReportKind::Take);
    assert_serialises_valid("TakeReport", &report);
    assert_json_report_shape(&serde_json::to_value(&report).unwrap());

    let t = engine.take(&take).unwrap();
    assert_eq!(t.rating, Some(in_report));
    // Asking again still gives the report, with the locked rating.
    let again = report_of(&engine, &take);
    assert_eq!(again.rating, Some(in_report));
    assert_eq!(again.analysis_id, report.analysis_id);
}

#[test]
fn every_rating_value_is_accepted_and_the_last_one_before_the_report_counts() {
    let (engine, _, _, take) = one_take();
    ear_on(&engine);
    for (text, value) in [
        ("poor", Rating::Poor),
        ("average", Rating::Average),
        ("above_average", Rating::AboveAverage),
        ("poor", Rating::Poor),
        ("above_average", Rating::AboveAverage),
    ] {
        let r = engine
            .set_rating(&take, text)
            .unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(r.value, value);
        assert_eq!(value.as_str(), text);
        assert_eq!(text.parse::<Rating>().unwrap(), value);
        assert!(!r.locked);
    }
    let report = report_of(&engine, &take);
    assert_eq!(report.rating.unwrap().value, Rating::AboveAverage);
}

#[test]
fn scenario_5_3_an_invalid_rating_is_refused_and_names_the_allowed_values() {
    let (engine, _, _, take) = one_take();
    ear_on(&engine);
    for bad in ["great", "", "Poor", "above average", "good", "5"] {
        let e = expect_err(engine.set_rating(&take, bad), ErrorKind::InvalidRating);
        assert_names_the_ratings(&e.message);
        assert!(
            e.message.contains(bad) || bad.is_empty(),
            "the message names the bad value: {e}"
        );
        assert_serialises_valid("Error", &e);
        assert_eq!(
            serde_json::to_value(&e).unwrap()["reason"],
            "invalid_rating"
        );
        // The same through FromStr.
        let parsed = bad.parse::<Rating>().expect_err("not a rating");
        assert_eq!(parsed.kind, ErrorKind::InvalidRating);
    }
    // Nothing was stored, so the report is still gated.
    assert!(engine.take(&take).unwrap().rating.is_none());
    expect_err(engine.take_report(&take), ErrorKind::RatingRequired);
    // A bad value does not undo a good one.
    engine.set_rating(&take, "poor").unwrap();
    expect_err(engine.set_rating(&take, "great"), ErrorKind::InvalidRating);
    assert_eq!(
        engine.take(&take).unwrap().rating.unwrap().value,
        Rating::Poor
    );
}

#[test]
fn scenario_5_4_with_ear_training_off_the_report_needs_and_shows_no_rating() {
    let (engine, _, _, take) = one_take();
    assert!(!engine.settings().unwrap().ear_training_enabled);
    let report = report_of(&engine, &take);
    assert!(report.rating.is_none());
    assert_eq!(report.outcome, Outcome::Analysed);
    assert_serialises_valid("TakeReport", &report);

    // A rating set anyway is kept on the take, but the report does not carry it.
    let (engine, _, _, rated_take) = one_take();
    engine.set_rating(&rated_take, "poor").unwrap();
    assert_eq!(
        engine.take(&rated_take).unwrap().rating.unwrap().value,
        Rating::Poor
    );
    let report = report_of(&engine, &rated_take);
    assert!(
        report.rating.is_none(),
        "present only when ear training was on: {:?}",
        report.rating
    );
}

#[test]
fn scenario_5_5_after_the_report_the_rating_cannot_change() {
    let (engine, _, _, take) = one_take();
    ear_on(&engine);
    engine.set_rating(&take, "average").unwrap();
    let report = report_of(&engine, &take);

    for later in ["poor", "average", "above_average"] {
        let e = expect_err(engine.set_rating(&take, later), ErrorKind::RatingLocked);
        assert!(!e.message.is_empty());
        assert_serialises_valid("Error", &e);
        assert_eq!(serde_json::to_value(&e).unwrap()["reason"], "rating_locked");
    }
    let t = engine.take(&take).unwrap();
    assert_eq!(t.rating.unwrap().value, Rating::Average);
    assert!(t.rating.unwrap().locked);
    assert_eq!(report_of(&engine, &take).rating, report.rating);
    // An invalid value is still `invalid_rating` or `rating_locked`, never accepted.
    let e = engine.set_rating(&take, "great").expect_err("refused");
    assert!(
        matches!(e.kind, ErrorKind::InvalidRating | ErrorKind::RatingLocked),
        "{e}"
    );
}

#[test]
fn turning_ear_training_on_and_off_changes_what_the_report_needs_and_shows() {
    let (engine, _, _, take) = one_take();
    // Off: a report, no rating.
    assert!(report_of(&engine, &take).rating.is_none());
    // On: the unrated take is gated again.
    ear_on(&engine);
    expect_err(engine.take_report(&take), ErrorKind::RatingRequired);
    engine.set_rating(&take, "above_average").unwrap();
    let rated = report_of(&engine, &take);
    assert_eq!(rated.rating.unwrap().value, Rating::AboveAverage);
    // Off again: no rating in the report.
    ear_off(&engine);
    assert!(report_of(&engine, &take).rating.is_none());
    // On once more: the take is rated, so it reports with its (locked) rating.
    ear_on(&engine);
    let again = report_of(&engine, &take);
    assert_eq!(again.rating.unwrap().value, Rating::AboveAverage);
    assert!(again.rating.unwrap().locked);
}

#[test]
fn a_rating_is_allowed_in_any_take_state() {
    let (engine, id, score) = etude_engine();
    ear_on(&engine);

    // Receiving: no media yet. Rating it shows nothing about a performance.
    let take = engine.create_take(&id, None).unwrap();
    assert_eq!(take.state, TakeState::Receiving);
    let r = engine
        .set_rating(&take.id, "poor")
        .expect("rating a receiving take");
    let t = engine.take(&take.id).unwrap();
    assert_eq!(t.state, TakeState::Receiving);
    assert!(t.media.is_none());
    assert_eq!(t.rating, Some(r));
    expect_err(engine.take_report(&take.id), ErrorKind::TakeNotComplete);

    // Complete: the media is attached, not analysed. The rating can still change.
    let perf = presets::etude_marked(1).perform(&score);
    let source = perf.to_source("rated-in-every-state");
    let done = engine.attach_source(&take.id, Arc::new(source)).unwrap();
    assert_eq!(done.state, TakeState::Complete);
    assert_eq!(done.rating, Some(r), "attaching media keeps the rating");
    let r = engine
        .set_rating(&take.id, "average")
        .expect("rating a complete take");
    assert_eq!(r.value, Rating::Average);
    // Not ready is still not ready; the rating does not open the report.
    expect_err(engine.take_report(&take.id), ErrorKind::AnalysisNotReady);

    // Analysed: until the report is returned.
    run_analysis(&engine, &take.id);
    assert_eq!(engine.take(&take.id).unwrap().state, TakeState::Analysed);
    let r = engine
        .set_rating(&take.id, "above_average")
        .expect("rating an analysed take");
    assert_eq!(r.value, Rating::AboveAverage);
    assert_eq!(
        report_of(&engine, &take.id).rating.unwrap().value,
        Rating::AboveAverage
    );

    // With ear training off too.
    ear_off(&engine);
    let other = engine.create_take(&id, None).unwrap();
    engine
        .set_rating(&other.id, "average")
        .expect("rating with ear training off");

    // An unknown take.
    let ghost: TakeId = "tak_00000000000000000000000000000000".parse().unwrap();
    expect_err(engine.set_rating(&ghost, "poor"), ErrorKind::NotFound);
}

#[test]
fn the_aggregate_leaves_unrated_takes_out_while_ear_training_is_on() {
    let (engine, id, score) = etude_engine();
    let takes: Vec<TakeId> = (1..=3)
        .map(|seed| etude_take(&engine, &id, &score, seed).0)
        .collect();

    // Off: all three, nothing unrated.
    let all = aggregate_of(&engine, &id);
    assert_eq!(all.included.len(), 3);
    assert_eq!(all.excluded.unrated, 0);

    // On, two rated: the third is left out of the figures and counted.
    ear_on(&engine);
    engine.set_rating(&takes[0], "poor").unwrap();
    engine.set_rating(&takes[1], "average").unwrap();
    let a = aggregate_of(&engine, &id);
    assert_eq!(a.takes_total, 3);
    assert_eq!(a.included.len(), 2);
    assert_eq!(
        a.excluded,
        AggregateExcluded {
            unrated: 1,
            ..AggregateExcluded::default()
        }
    );
    let ids: Vec<_> = a.included.iter().map(|i| &i.take_id).collect();
    assert_eq!(ids, [&takes[0], &takes[1]]);
    assert!(a.included.iter().all(|i| i.take_id != takes[2]));
    // Its figures are not in the groups: two takes' notes only.
    assert_eq!(intonation_n(&a.common.groups.by_pitch), 2 * ETUDE_NOTES);
    assert_eq!(group(&a.common.groups.by_pitch, "C#4").takes, 2);
    assert_serialises_valid("AggregateReport", &a);
    assert_json_report_shape(&serde_json::to_value(&a).unwrap());

    // The aggregate shows no take report, so it locks nothing.
    engine
        .set_rating(&takes[0], "above_average")
        .expect("not locked by an aggregate");

    // Rate the third: all three, none unrated.
    engine.set_rating(&takes[2], "average").unwrap();
    let complete = aggregate_of(&engine, &id);
    assert_eq!(complete.included.len(), 3);
    assert_eq!(complete.excluded.unrated, 0);
    assert_eq!(
        intonation_n(&complete.common.groups.by_pitch),
        3 * ETUDE_NOTES
    );

    // Off again: everything counts whatever the ratings.
    ear_off(&engine);
    let off = aggregate_of(&engine, &id);
    assert_eq!(off.included.len(), 3);
    assert_eq!(off.excluded.unrated, 0);
}

#[test]
fn an_unrated_take_is_counted_once_in_the_aggregate() {
    // A take that would be left out for another reason is still one take: the totals add up.
    let (engine, id, score) = etude_engine();
    let (_, other) = import(&engine, "other_piece.musicxml");
    etude_take(&engine, &id, &score, 1);
    analysed_take(
        &engine,
        &id,
        &presets::different_piece(2).perform(&other),
        "wrong piece",
    );
    ear_on(&engine);
    let a = aggregate_of(&engine, &id);
    let x = a.excluded;
    assert_eq!(a.takes_total, 2);
    assert_eq!(
        a.included.len() + x.low_confidence + x.not_analysable + x.not_analysed + x.unrated,
        a.takes_total
    );
    assert_eq!(x.unrated, 2, "neither take is rated");
    assert!(a.included.is_empty());
}

#[test]
fn an_unrated_take_exposes_no_beats_figure_in_a_report_but_its_analysis_record_has_it() {
    let (engine, id, _, take) = one_take();
    ear_on(&engine);

    // The take report is refused, and the aggregate leaves the unrated take out: no beats figure
    // reaches either (FR-018).
    expect_err(engine.take_report(&take), ErrorKind::RatingRequired);
    let a = aggregate_of(&engine, &id);
    assert_eq!(a.excluded.unrated, 1);
    assert!(a.included.is_empty());
    for dim in [
        &a.common.groups.by_pitch,
        &a.common.groups.by_string,
        &a.common.groups.by_position,
        &a.common.groups.by_section,
        &a.common.groups.by_subdivision,
    ] {
        assert!(dim.is_empty(), "{dim:?}");
    }
    assert!(
        !serde_json::to_string(&a)
            .unwrap()
            .contains("\"onset_deviation_beats\":")
    );

    // The analysis record is the engine's own result, and shows the figure.
    let analysis = engine.analyses(&take).unwrap().remove(0);
    let record = engine.analysis(&analysis.id).unwrap();
    assert!(
        result_of(&record)
            .matches
            .iter()
            .any(|m| m.onset_deviation_beats.is_some())
    );

    // Once rated, the report carries the figures.
    engine.set_rating(&take, "average").unwrap();
    let r = report_of(&engine, &take);
    assert!(r.notes.iter().any(|n| n.onset_deviation_beats.is_some()));
    assert_eq!(rhythm_beats_n(&r.common.groups.by_pitch), ETUDE_NOTES);
}
