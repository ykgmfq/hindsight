//! Engine behaviour that needs real media files: the silence rule while a file is being copied,
//! edge cases of recorded files and the contract types of file takes and file errors.
//!
//! The engine's own tests cover the same rules with in-memory sources.
mod support;

use hindsight_core::*;
use hindsight_io::FileSource;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::*;

/// Fields a `receiving` take may carry. All are bookkeeping; none is derived from the performance.
const TAKE_FIELDS: &[&str] = &[
    "id",
    "score_id",
    "label",
    "state",
    "created_at",
    "completed_at",
    "last_media_error",
    "media_in_progress",
    "media",
    "rating",
    "analysis_ids",
];

/// Everything a client can ask for about a take that is not complete must be refused or empty.
fn assert_silent(engine: &Engine, take: &TakeId, expect_in_progress: bool) {
    let e = engine
        .start_analysis(take)
        .expect_err("start_analysis must be refused");
    assert_eq!(e.kind, ErrorKind::TakeNotComplete, "{e}");
    assert!(e.message.contains(&take.to_string()), "{}", e.message);
    let e = engine
        .take_report(take)
        .expect_err("take_report must be refused");
    assert_eq!(e.kind, ErrorKind::TakeNotComplete, "{e}");

    let t = engine.take(take).unwrap();
    assert_eq!(t.state, TakeState::Receiving);
    assert!(
        t.media.is_none(),
        "media must be None while the take is receiving"
    );
    assert!(t.completed_at.is_none());
    assert!(
        t.analysis_ids.is_empty(),
        "no analysis may have been created"
    );
    assert_eq!(t.media_in_progress, expect_in_progress);
    assert!(engine.analyses(take).unwrap().is_empty());

    // The serialised form carries no media and no performance fields.
    assert_serialises_valid("Take", &t);
    let json = serde_json::to_value(&t).unwrap();
    for key in json.as_object().unwrap().keys() {
        assert!(
            TAKE_FIELDS.contains(&key.as_str()),
            "unexpected field `{key}` on a receiving take"
        );
    }
    assert!(json["media"].is_null());
    assert_eq!(json["state"], "receiving");
}

/// Wait until the copy of a take's media has started.
fn wait_in_progress(engine: &Engine, id: &TakeId) {
    let start = Instant::now();
    while !engine.take(id).unwrap().media_in_progress {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "copy never started"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// A fresh engine, a score and a `receiving` take.
fn engine_with_take() -> (Engine, ScoreSummary, Take) {
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    (engine, score, take)
}

// ---- the silence rule --------------------------------------------------------------------------

#[test]
fn scenario_2_5_nothing_is_available_during_a_slow_attach() {
    let (engine, _score, take) = engine_with_take();
    assert_silent(&engine, &take.id, false);

    // A throttled copy on one thread (about 0.4 s)...
    let attach = {
        let (engine, id) = (engine.clone(), take.id.clone());
        std::thread::spawn(move || {
            let slow = FileSource::throttled(media_fixture("tone.flac"), Duration::from_millis(40));
            engine.attach_source(&id, Arc::new(slow))
        })
    };
    wait_in_progress(&engine, &take.id);

    // ...while another thread asks for everything it can, repeatedly.
    let asker = {
        let (engine, id) = (engine.clone(), take.id.clone());
        std::thread::spawn(move || {
            let mut rounds = 0;
            while engine.take(&id).unwrap().media_in_progress {
                assert_silent(&engine, &id, true);
                rounds += 1;
                std::thread::sleep(Duration::from_millis(5));
            }
            rounds
        })
    };
    let done = attach.join().unwrap().unwrap();
    let rounds = asker.join().unwrap();
    assert!(
        rounds >= 1,
        "the copy finished before anything could be asked"
    );

    // Only now does the take show media.
    assert_eq!(done.state, TakeState::Complete);
    assert!(done.media.is_some());
    assert_eq!(engine.take(&take.id).unwrap(), done);
}

#[test]
fn the_take_stays_silent_after_a_failed_attach() {
    let (engine, _score, take) = engine_with_take();

    let e = engine
        .attach_file(&take.id, &media_fixture("video_only.mp4"))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::NoAudioTrack, "{e}");
    assert_silent(&engine, &take.id, false);
    assert_eq!(
        engine.take(&take.id).unwrap().last_media_error,
        Some(MediaError::NoAudioTrack)
    );

    let e = engine
        .attach_file(&take.id, &media_fixture("corrupt.m4a"))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::UndecodableMedia, "{e}");
    assert_silent(&engine, &take.id, false);
}

#[test]
fn a_complete_take_is_no_longer_refused_by_the_gate() {
    // The gate lets a complete take through: the next error, if any, is not `take_not_complete`.
    let (engine, _score, take) = engine_with_take();
    engine
        .attach_file(&take.id, &media_fixture("tone.flac"))
        .unwrap();
    if let Err(e) = engine.start_analysis(&take.id) {
        assert_ne!(e.kind, ErrorKind::TakeNotComplete, "{e}");
    }
    if let Err(e) = engine.take_report(&take.id) {
        assert_ne!(e.kind, ErrorKind::TakeNotComplete, "{e}");
    }
}

// ---- edge cases of recorded files ----------------------------------------------------------------

/// The analysis is a kept verdict that the take cannot be analysed, with `code` and no result.
fn assert_not_analysable(analysis: &Analysis, code: &str) {
    assert_eq!(
        analysis.state,
        AnalysisState::Succeeded,
        "{:?}",
        analysis.error
    );
    assert_eq!(analysis.outcome, Some(Outcome::NotAnalysable));
    let reason = analysis.outcome_reason.as_ref().expect("a reason");
    assert_eq!(reason.code, code, "{reason:?}");
    assert!(!reason.message.is_empty());
    assert!(analysis.result.is_none(), "no result for not_analysable");
    assert!(analysis.error.is_none());
}

#[test]
fn one_steady_tone_is_a_single_note_and_not_analysable() {
    // The committed 2 s tone has fewer than three pitched notes.
    let (engine, score, take) = engine_with_take();
    engine
        .attach_file(&take.id, &media_fixture("tone.flac"))
        .unwrap();
    let analysis = run_analysis(&engine, &take.id);
    assert_not_analysable(&analysis, "no_pitched_notes");
    let kept = engine.take(&take.id).unwrap();
    assert_ne!(kept.state, TakeState::Receiving);
    assert!(kept.media.is_some() && kept.analysis_ids.contains(&analysis.id));
    assert!(
        engine
            .takes(&score.id)
            .unwrap()
            .iter()
            .any(|t| t.id == take.id)
    );
}

#[test]
fn scenario_1_2_an_inconsistent_score_refuses_analysis() {
    let engine = test_engine();
    let summary = import_hand(&engine, "bad_measure.musicxml");
    assert!(!summary.consistency.consistent);
    let take = engine.create_take(&summary.id, None).unwrap();
    engine
        .attach_file(&take.id, &media_fixture("tone.flac"))
        .unwrap();

    let err = engine
        .start_analysis(&take.id)
        .expect_err("must be refused");
    assert_eq!(err.kind, ErrorKind::ScoreInconsistent, "{err}");
    assert!(!err.message.is_empty());
    assert_serialises_valid("Error", &err);
    // Nothing was queued and the take is untouched.
    assert!(engine.analyses(&take.id).unwrap().is_empty());
    let kept = engine.take(&take.id).unwrap();
    assert_eq!(kept.state, TakeState::Complete);
    assert!(kept.media.is_some() && kept.analysis_ids.is_empty());
}

#[test]
fn a_video_container_is_analysed_through_its_audio_track() {
    // The committed MP4 holds grey video and a 2 s steady 220 Hz tone: the audio is decoded
    // (and found to hold no melody), the video is ignored.
    let (engine, _score, take) = engine_with_take();
    let done = engine
        .attach_file(&take.id, &media_fixture("video_audio.mp4"))
        .unwrap();
    let media = done.media.unwrap();
    assert!(media.has_video);
    assert_eq!(media.audio_track_count, 1);
    let analysis = run_analysis(&engine, &take.id);
    assert_not_analysable(&analysis, "no_pitched_notes");
}

#[test]
fn the_decoder_version_is_recorded_from_the_stream() {
    let (engine, _score, take) = engine_with_take();
    engine
        .attach_file(&take.id, &media_fixture("tone.flac"))
        .unwrap();
    let queued = engine.start_analysis(&take.id).unwrap();
    assert_eq!(
        queued.versions.decoder,
        hindsight_io::decoder_versions().libavcodec,
        "pre-filled from the source"
    );
    let done = wait_for_analysis(&engine, &queued.id);
    assert_eq!(done.versions.decoder, queued.versions.decoder);
}

// ---- contract types of file takes and file errors ----------------------------------------------------

#[test]
fn takes_of_files_validate_against_the_schema() {
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");

    let receiving = engine.create_take(&score.id, Some("label".into())).unwrap();
    assert_serialises_valid("Take", &receiving);

    let failed = engine.create_take(&score.id, None).unwrap();
    engine
        .attach_file(&failed.id, &media_fixture("corrupt.m4a"))
        .expect_err("corrupt");
    let t = engine.take(&failed.id).unwrap();
    assert!(t.last_media_error.is_some());
    assert_serialises_valid("Take", &t);

    let video = engine.create_take(&score.id, None).unwrap();
    let with_video = engine
        .attach_file(&video.id, &media_fixture("video_audio.mp4"))
        .unwrap();
    assert!(with_video.media.as_ref().unwrap().has_video);
    assert_serialises_valid("Take", &with_video);

    let analysed = engine.create_take(&score.id, None).unwrap();
    engine
        .attach_file(&analysed.id, &media_fixture("scale_g_major.m4a"))
        .unwrap();
    let a = run_analysis(&engine, &analysed.id);
    assert_serialises_valid("Analysis", &a);
    assert_serialises_valid("Take", &engine.take(&analysed.id).unwrap());
}

#[test]
fn errors_of_files_validate_against_the_schema() {
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let mut errors: Vec<Error> = Vec::new();

    let receiving = engine.create_take(&score.id, None).unwrap();
    for name in ["corrupt.m4a", "video_only.mp4"] {
        errors.push(
            engine
                .attach_file(&receiving.id, &media_fixture(name))
                .unwrap_err(),
        );
    }
    errors.push(
        engine
            .attach_file(&receiving.id, std::path::Path::new("relative.flac"))
            .unwrap_err(),
    );
    let done = engine.create_take(&score.id, None).unwrap();
    engine
        .attach_file(&done.id, &media_fixture("tone.flac"))
        .unwrap();
    errors.push(
        engine
            .attach_file(&done.id, &media_fixture("tone.mp3"))
            .unwrap_err(),
    );
    for (config, kind) in [
        (
            EngineConfig {
                max_media_bytes: 10_000,
                ..EngineConfig::default()
            },
            ErrorKind::TooLarge,
        ),
        (
            EngineConfig {
                max_media_seconds: 1,
                ..EngineConfig::default()
            },
            ErrorKind::TooLong,
        ),
    ] {
        let limited = Engine::new(config).unwrap();
        let s = import_hand(&limited, "scale_g_major.musicxml");
        let t = limited.create_take(&s.id, None).unwrap();
        let e = limited
            .attach_file(&t.id, &media_fixture("tone.flac"))
            .unwrap_err();
        assert_eq!(e.kind, kind);
        errors.push(e);
    }

    let mut reasons = BTreeSet::new();
    for e in &errors {
        assert_serialises_valid("Error", e);
        reasons.insert(e.kind.reason());
    }
    assert_eq!(
        reasons,
        BTreeSet::from([
            "undecodable_media",
            "no_audio_track",
            "invalid_path",
            "media_already_complete",
            "too_large",
            "too_long",
        ])
    );
}
