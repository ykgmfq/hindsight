//! The contract (SC-008): every public result and error type the engine
//! produces serialises to a document that validates against `hindsight-types.schema.json`, and
//! every report names its reference, gives `n` on every group, and shows the score's review
//! status.
mod analysis_common;
mod report_common;
mod support;

use analysis_common::*;
use hindsight_audio::MemorySource;
use hindsight_core::*;
use report_common::*;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::Arc;
use support::performance::presets;
use support::*;

/// Serialise `value`, validate it against `$defs/<def>` and return the document.
fn check<T: Serialize>(def: &str, value: &T) -> Value {
    let json = serde_json::to_value(value).expect("serialise");
    assert_valid(def, &json);
    json
}

/// Every report produced by a test, as the document a client would see.
#[derive(Default)]
struct Reports {
    docs: Vec<Value>,
}

impl Reports {
    /// Record and check a take report, including the copy returned by `report(id)`.
    fn take(&mut self, engine: &Engine, r: &TakeReport) {
        let json = check("TakeReport", r);
        assert_eq!(json["kind"], "take");
        assert_json_report_shape(&json);
        // The same document comes back through `report(id)`. The rating is left out of the
        // comparison: it is filled in when the report is returned while ear training is on.
        match engine.report(&r.common.id).expect("report by id") {
            Report::Take(by_id) => {
                let (mut a, mut b) = (check("TakeReport", &*by_id), json.clone());
                a["rating"] = Value::Null;
                b["rating"] = Value::Null;
                assert_eq!(a, b);
            }
            other => panic!("not a take report: {other:?}"),
        }
        self.docs.push(json);
    }

    /// Record and check an aggregate report, including the copy returned by `report(id)`.
    fn aggregate(&mut self, engine: &Engine, r: &AggregateReport) {
        let json = check("AggregateReport", r);
        assert_eq!(json["kind"], "aggregate");
        assert_json_report_shape(&json);
        for key in ["included", "excluded", "takes_total", "section_tempo"] {
            assert!(!json[key].is_null(), "aggregate without {key}");
        }
        for key in [
            "low_confidence",
            "not_analysable",
            "not_analysed",
            "unrated",
        ] {
            assert!(json["excluded"][key].is_u64(), "excluded.{key}");
        }
        match engine.report(&r.common.id).expect("report by id") {
            Report::Aggregate(by_id) => assert_eq!(check("AggregateReport", &*by_id), json),
            other => panic!("not an aggregate: {other:?}"),
        }
        self.docs.push(json);
    }
}

#[test]
fn scenario_4_7_every_report_has_reference_n_on_every_group_and_review_status() {
    let (engine, id, score) = etude_engine();
    let (_, other) = import(&engine, "other_piece.musicxml");
    let (empty_id, _) = import(&engine, "scale_g_major.musicxml");
    let mut reports = Reports::default();

    // Take reports: analysed (unreviewed, then checked, then corrected), low confidence, silent,
    // too short.
    let good = analysed_take(
        &engine,
        &id,
        &presets::etude_known(1, -12.0).perform(&score),
        "good",
    )
    .0;
    let wrong = analysed_take(
        &engine,
        &id,
        &presets::different_piece(2).perform(&other),
        "wrong",
    )
    .0;
    let silent = analysed_take(&engine, &id, &presets::silence(4.0), "silent").0;
    let short = analysed_take(
        &engine,
        &id,
        &presets::too_short(3).perform(&score),
        "short",
    )
    .0;
    let r = report_of(&engine, &good);
    assert_eq!(r.common.score_review_status, ReviewStatus::Unreviewed);
    reports.take(&engine, &r);
    for take in [&wrong, &silent, &short] {
        reports.take(&engine, &report_of(&engine, take));
    }
    // An aggregate of what is there: one usable take, three left out.
    let a = aggregate_of(&engine, &id);
    assert_eq!(
        (
            a.included.len(),
            a.excluded.low_confidence,
            a.excluded.not_analysable
        ),
        (1, 1, 2)
    );
    reports.aggregate(&engine, &a);
    // A score with no takes at all.
    reports.aggregate(&engine, &aggregate_of(&engine, &empty_id));

    for status in [ReviewStatus::Checked, ReviewStatus::Corrected] {
        engine.set_review_status(&id, status).unwrap();
        let r = report_of(&engine, &good);
        assert_eq!(r.common.score_review_status, status);
        reports.take(&engine, &r);
        reports.aggregate(&engine, &aggregate_of(&engine, &id));
    }

    // A fuller aggregate: four takes, findings, section tempo.
    for seed in 2..=5 {
        etude_take(&engine, &id, &score, seed);
    }
    let full = aggregate_of(&engine, &id);
    assert!(!full.common.findings.is_empty());
    reports.aggregate(&engine, &full);

    // Ear training: a take report with its rating, an aggregate with an unrated take left out.
    engine
        .set_settings(SettingsUpdate {
            ear_training_enabled: Some(true),
        })
        .unwrap();
    engine.set_rating(&good, "above_average").unwrap();
    let rated = report_of(&engine, &good);
    assert!(rated.rating.is_some());
    reports.take(&engine, &rated);
    let with_unrated = aggregate_of(&engine, &id);
    assert!(with_unrated.excluded.unrated > 0);
    reports.aggregate(&engine, &with_unrated);

    // Every one of them, read as JSON: the reference, the review status, n on every group.
    assert!(reports.docs.len() >= 12, "{} reports", reports.docs.len());
    let mut statuses = BTreeSet::new();
    let mut kinds = BTreeSet::new();
    let mut groups_seen = 0;
    for doc in &reports.docs {
        assert_json_report_shape(doc);
        statuses.insert(doc["score_review_status"].as_str().unwrap().to_string());
        kinds.insert(doc["kind"].as_str().unwrap().to_string());
        for dim in [
            "by_pitch",
            "by_string",
            "by_position",
            "by_section",
            "by_subdivision",
        ] {
            groups_seen += doc["groups"][dim].as_array().unwrap().len();
        }
    }
    assert!(groups_seen > 50, "only {groups_seen} groups checked");
    assert_eq!(statuses.len(), 3, "{statuses:?}");
    assert_eq!(kinds.len(), 2, "{kinds:?}");
}

#[test]
fn scores_takes_and_analyses_validate() {
    let engine = test_engine();
    let (id, score) = import(&engine, ETUDE);

    // Scores: summary, with and without structure, listing, inconsistent, OMR, name conflict.
    check("ScoreSummary", &score.summary);
    check("Score", &score);
    check("Score", &engine.score(&id, Include::NONE).unwrap());
    let bad = import_hand(&engine, "bad_measure.musicxml");
    assert!(!bad.consistency.consistent);
    check("ScoreSummary", &bad);
    let omr = engine
        .import_score(ImportScore::new(score_fixture("omr_piece.mxl")))
        .unwrap();
    assert_eq!(omr.provenance.kind, ProvenanceKind::Omr);
    check("ScoreSummary", &omr);
    check("Score", &engine.score(&omr.id, Include::ALL).unwrap());
    import_hand(&engine, "scale_g_major.musicxml");
    let conflict = import_hand(&engine, "scale_g_major_edited.musicxml");
    assert!(!conflict.warnings.is_empty());
    check("ScoreSummary", &conflict);
    let set_status = engine
        .set_review_status(&id, ReviewStatus::Checked)
        .unwrap();
    check("ScoreSummary", &set_status);
    for s in engine.scores().unwrap() {
        check("ScoreSummary", &s);
    }

    // Takes: receiving, receiving after a failed attach, from a memory source, analysed and rated.
    let receiving = engine.create_take(&id, Some("label".into())).unwrap();
    check("Take", &receiving);
    let failed = engine.create_take(&id, None).unwrap();
    engine
        .attach_source(
            &failed.id,
            Arc::new(MemorySource::refusing(SourceError::undecodable_media(
                "corrupt",
            ))),
        )
        .expect_err("corrupt");
    let t = engine.take(&failed.id).unwrap();
    assert!(t.last_media_error.is_some());
    check("Take", &t);
    let memory = engine.create_take(&id, None).unwrap();
    let from_memory = engine
        .attach_source(&memory.id, Arc::new(MemorySource::tone(220.0, 2.0)))
        .unwrap();
    let media = from_memory.media.as_ref().unwrap();
    assert!(media.stored_path.is_none() && media.audio_track.is_none());
    check("Take", &from_memory);

    let perf = presets::etude_marked(1).perform(&score);
    let take = take_with(&engine, &id, &perf, "to analyse");
    check("Take", &engine.take(&take).unwrap());
    // Analyses: the queued snapshot, every poll while it runs, the finished one, the listing.
    let queued = engine.start_analysis(&take).unwrap();
    check("Analysis", &queued);
    let mut states = BTreeSet::new();
    let done = loop {
        let a = engine.analysis(&queued.id).unwrap();
        check("Analysis", &a);
        states.insert(format!("{:?}", a.state));
        if matches!(a.state, AnalysisState::Succeeded | AnalysisState::Failed) {
            break a;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    assert_eq!(done.state, AnalysisState::Succeeded);
    assert!(done.result.is_some());
    let listed = engine.analyses(&take).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].result.is_none());
    check("Analysis", &listed[0]);
    engine.set_rating(&take, "average").unwrap();
    let analysed = engine.take(&take).unwrap();
    assert_eq!(analysed.state, TakeState::Analysed);
    check("Take", &analysed);
    for t in engine.takes(&id).unwrap() {
        check("Take", &t);
    }

    // The other outcomes: a different piece (low confidence), silence (no result).
    let (_, other) = import(&engine, "other_piece.musicxml");
    let low = analysed_take(
        &engine,
        &id,
        &presets::different_piece(1).perform(&other),
        "low",
    )
    .1;
    assert_eq!(low.outcome, Some(Outcome::LowConfidence));
    check("Analysis", &low);
    let none = analysed_take(&engine, &id, &presets::silence(3.0), "silent").1;
    assert_eq!(none.outcome, Some(Outcome::NotAnalysable));
    assert!(none.result.is_none());
    check("Analysis", &none);
}

#[test]
fn notation_validates_for_several_fixtures_and_with_its_score() {
    // Notation, ScoreWithNotation (FR-027): the structure and the written part side by side.
    let engine = test_engine();
    for name in [
        "scale_g_major.musicxml",
        "notation_elements.musicxml",
        "special_notes.musicxml",
        "double_stops.musicxml",
        "repeats_endings.musicxml",
        "etude_marked.musicxml",
        "bad_measure.musicxml",
    ] {
        let id = import_hand(&engine, name).id;
        let notation = engine.notation(&id).unwrap();
        check("Notation", &notation);
        let both = ScoreWithNotation {
            score: engine.score(&id, Include::ALL).unwrap(),
            notation,
        };
        let json = check("ScoreWithNotation", &both);
        assert_eq!(json["notation"]["score_id"], json["score"]["id"], "{name}");
    }
    let omr = engine
        .import_score(ImportScore::new(score_fixture("omr_piece.mxl")))
        .unwrap();
    check("Notation", &engine.notation(&omr.id).unwrap());
}

#[test]
fn system_info_settings_and_every_kind_of_error_validate() {
    let engine = test_engine();
    let info = check("SystemInfo", &engine.info());
    assert_eq!(info["api_version"], API_VERSION);
    assert_eq!(info["reference"]["id"], "melodic-pythagorean-a");
    check("Settings", &engine.settings().unwrap());
    check(
        "Settings",
        &engine
            .set_settings(SettingsUpdate {
                ear_training_enabled: Some(true),
            })
            .unwrap(),
    );
    engine
        .set_settings(SettingsUpdate {
            ear_training_enabled: Some(false),
        })
        .unwrap();

    let mut errors: Vec<Error> = Vec::new();
    /// Collect the error of a call that must fail.
    fn fails<T: std::fmt::Debug>(errors: &mut Vec<Error>, r: hindsight_core::Result<T>) {
        errors.push(r.expect_err("the call must fail"));
    }

    let (id, score) = import(&engine, ETUDE);
    let ghost_take: TakeId = "tak_00000000000000000000000000000000".parse().unwrap();
    let ghost_score: ScoreId = "scr_00000000000000000000000000000000".parse().unwrap();

    // Malformed id, unknown ids.
    fails(&mut errors, "not-an-id".parse::<TakeId>());
    fails(&mut errors, engine.take(&ghost_take));
    fails(&mut errors, engine.score(&ghost_score, Include::ALL));
    fails(&mut errors, engine.report(&ghost_report_id()));
    fails(&mut errors, engine.aggregate_report(&ghost_score));
    // Import errors.
    let hand = |path: std::path::PathBuf| {
        let mut req = ImportScore::new(path);
        req.provenance = Some(DeclaredProvenance::HandAuthored);
        req
    };
    fails(
        &mut errors,
        engine.import_score(hand("relative.musicxml".into())),
    );
    let dir = tempfile::tempdir().unwrap();
    let junk = dir.path().join("junk.musicxml");
    std::fs::write(&junk, b"this is not xml").unwrap();
    fails(&mut errors, engine.import_score(hand(junk)));
    let mut bad_sidecar = ImportScore::new(score_fixture("omr_piece.mxl"));
    bad_sidecar.sidecar_path = Some(score_fixture("omr_bad.omr.json"));
    fails(&mut errors, engine.import_score(bad_sidecar));
    fails(
        &mut errors,
        engine.import_score(hand(score_fixture("ambiguous_parts.musicxml"))),
    );
    fails(&mut errors, engine.import_score(hand(score_fixture(ETUDE))));
    // Takes, media, analyses.
    let receiving = engine.create_take(&id, None).unwrap();
    fails(&mut errors, engine.start_analysis(&receiving.id));
    fails(&mut errors, engine.take_report(&receiving.id));
    fails(
        &mut errors,
        engine.attach_source(
            &receiving.id,
            Arc::new(MemorySource::refusing(SourceError::undecodable_media(
                "corrupt",
            ))),
        ),
    );
    fails(
        &mut errors,
        engine.attach_source(
            &receiving.id,
            Arc::new(MemorySource::refusing(SourceError::no_audio_track(
                "no audio",
            ))),
        ),
    );
    let perf = presets::etude_marked(1).perform(&score);
    let done = take_with(&engine, &id, &perf, "done");
    fails(
        &mut errors,
        engine.attach_source(&done, Arc::new(MemorySource::tone(220.0, 2.0))),
    );
    fails(&mut errors, engine.take_report(&done)); // analysis_not_ready
    let bad = import_hand(&engine, "bad_measure.musicxml");
    let on_bad = take_with(&engine, &bad.id, &perf, "on bad score");
    fails(&mut errors, engine.start_analysis(&on_bad)); // score_inconsistent
    // Ratings: invalid value, the gate, the lock.
    fails(&mut errors, engine.set_rating(&done, "great"));
    run_analysis(&engine, &done);
    engine
        .set_settings(SettingsUpdate {
            ear_training_enabled: Some(true),
        })
        .unwrap();
    fails(&mut errors, engine.take_report(&done)); // rating_required
    engine.set_rating(&done, "poor").unwrap();
    report_of(&engine, &done);
    fails(&mut errors, engine.set_rating(&done, "average")); // rating_locked
    // Limits: a source enforces the size limit itself; the engine enforces the duration limit.
    let small = test_engine();
    let (small_id, _) = import(&small, ETUDE);
    let t = small.create_take(&small_id, None).unwrap();
    fails(
        &mut errors,
        small.attach_source(
            &t.id,
            Arc::new(MemorySource::refusing(SourceError::too_large("too large"))),
        ),
    );
    let short = Engine::new(EngineConfig {
        max_media_seconds: 1,
        ..EngineConfig::default()
    })
    .unwrap();
    let (short_id, _) = import(&short, ETUDE);
    let t = short.create_take(&short_id, None).unwrap();
    fails(
        &mut errors,
        short.attach_source(&t.id, Arc::new(MemorySource::tone(220.0, 2.0))),
    );
    // After shutdown every call is `internal`.
    let gone = test_engine();
    gone.shutdown();
    fails(&mut errors, gone.settings());

    let mut reasons = BTreeSet::new();
    for e in &errors {
        let json = check("Error", e);
        assert_eq!(json["reason"], serde_json::to_value(e.kind).unwrap(), "{e}");
        assert!(!json["message"].as_str().unwrap().is_empty(), "{e}");
        assert!(
            e.to_string().starts_with(json["reason"].as_str().unwrap()),
            "{e}"
        );
        reasons.insert(json["reason"].as_str().unwrap().to_string());
    }
    for expected in [
        "invalid_argument",
        "not_found",
        "invalid_path",
        "invalid_score",
        "invalid_sidecar",
        "ambiguous_part",
        "duplicate_score",
        "score_inconsistent",
        "take_not_complete",
        "media_already_complete",
        "undecodable_media",
        "no_audio_track",
        "too_large",
        "too_long",
        "analysis_not_ready",
        "rating_required",
        "invalid_rating",
        "rating_locked",
        "internal",
    ] {
        assert!(
            reasons.contains(expected),
            "no `{expected}` error was produced: {reasons:?}"
        );
    }
}

#[test]
fn take_report_itemisation_validates_and_the_old_shape_does_not() {
    let engine = test_engine();
    let (id, score) = import(&engine, "scale_g_major.musicxml");
    let perf = presets::skip_bars(1, 10, 13).perform(&score);
    let (take, _) = analysed_take(&engine, &id, &perf, "skip");
    let mut report = report_of(&engine, &take);
    assert!(!report.missed.is_empty() && !report.jumps.is_empty());

    // An extra note has no counterpart in a clean skip take, so add one by hand.
    report.extra.push(ReportExtra {
        onset_seconds: 1.25,
        pitch: "F#3".into(),
        after_note_id: Some(report.notes[0].note_id.clone()),
    });
    report.extra.push(ReportExtra {
        onset_seconds: 0.1,
        pitch: "C#4".into(),
        after_note_id: None,
    });
    report.notes[1].attempt = 2;
    let json = check("TakeReport", &report);
    assert_eq!(json["notes"][1]["attempt"], 2);
    assert!(json["missed"][0]["note_id"].is_string());
    assert_eq!(json["jumps"][0]["kind"], "skip_forward");
    assert!(json["extra"][1]["after_note_id"].is_null());

    // A report without the itemised lists does not validate.
    for key in ["missed", "extra", "jumps"] {
        let mut old = json.clone();
        old.as_object_mut().unwrap().remove(key);
        assert!(
            std::panic::catch_unwind(|| assert_valid("TakeReport", &old)).is_err(),
            "a report without {key} validated"
        );
    }
    let mut old = json.clone();
    old["notes"][0].as_object_mut().unwrap().remove("attempt");
    assert!(std::panic::catch_unwind(|| assert_valid("TakeReport", &old)).is_err());
    let mut zero = json.clone();
    zero["notes"][0]["attempt"] = 0.into();
    assert!(std::panic::catch_unwind(|| assert_valid("TakeReport", &zero)).is_err());
}

#[test]
fn onset_deviation_in_beats_validates_with_and_without_a_figure_and_is_required() {
    let engine = test_engine();
    let (id, score) = import(&engine, "scale_g_major.musicxml");
    let perf = presets::clean(1).perform(&score);
    let (take, analysis) = analysed_take(&engine, &id, &perf, "beats");
    let report = report_of(&engine, &take);
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.onset_deviation_beats.is_some())
    );

    // A report with figures, an analysis record with figures, and one note without.
    let json = check("TakeReport", &report);
    assert!(json["notes"][0]["onset_deviation_beats"].is_number());
    assert!(json["groups"]["by_pitch"][0]["rhythm_beats"]["n"].is_u64());
    check("Analysis", &analysis);
    let mut bare = report.clone();
    bare.notes[0].onset_deviation_beats = None;
    bare.notes[0].onset_deviation_ms = None;
    let json = check("TakeReport", &bare);
    assert!(json["notes"][0]["onset_deviation_beats"].is_null());

    // The figures are required: a document without one no longer validates.
    let mut old = json.clone();
    old["notes"][1]
        .as_object_mut()
        .unwrap()
        .remove("onset_deviation_beats");
    assert!(std::panic::catch_unwind(|| assert_valid("TakeReport", &old)).is_err());
    let mut old = json.clone();
    old["groups"]["by_pitch"][0]
        .as_object_mut()
        .unwrap()
        .remove("rhythm_beats");
    assert!(std::panic::catch_unwind(|| assert_valid("TakeReport", &old)).is_err());
    let mut old = serde_json::to_value(&analysis).unwrap();
    old["result"]["matches"][0]
        .as_object_mut()
        .unwrap()
        .remove("onset_deviation_beats");
    assert!(std::panic::catch_unwind(|| assert_valid("Analysis", &old)).is_err());
}
