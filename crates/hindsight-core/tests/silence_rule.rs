//! US2: the silence rule (Principle I, FR-010, SC-007).
//!
//! Until a take's media is complete, nothing derived from the performance can be had: analysis
//! and report requests are refused with `take_not_complete`, and the take shows no media.
mod support;

use hindsight_audio::MemorySource;
use hindsight_core::*;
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
    let obj = json.as_object().unwrap();
    for key in obj.keys() {
        assert!(
            TAKE_FIELDS.contains(&key.as_str()),
            "unexpected field `{key}` on a receiving take"
        );
    }
    assert!(json["media"].is_null());
    assert_eq!(json["state"], "receiving");
}

/// Wait until the preparation of a take's source has started.
fn wait_in_progress(engine: &Engine, id: &TakeId) {
    let start = Instant::now();
    while !engine.take(id).unwrap().media_in_progress {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "the attach never started"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn scenario_2_5_nothing_is_available_during_a_slow_attach() {
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    assert_silent(&engine, &take.id, false);

    // A slow `prepare` on one thread (0.4 s)...
    let source = MemorySource::tone(220.0, 2.0).with_prepare_delay(Duration::from_millis(400));
    let attach = {
        let (engine, id) = (engine.clone(), take.id.clone());
        std::thread::spawn(move || engine.attach_source(&id, Arc::new(source)))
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
        "the attach finished before anything could be asked"
    );

    // Only now does the take show media.
    assert_eq!(done.state, TakeState::Complete);
    assert!(done.media.is_some());
    assert_eq!(engine.take(&take.id).unwrap(), done);
}

#[test]
fn the_take_stays_silent_after_a_failed_attach() {
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();

    let refused = MemorySource::refusing(SourceError::no_audio_track("no audio track"));
    let e = engine
        .attach_source(&take.id, Arc::new(refused))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::NoAudioTrack, "{e}");
    assert_silent(&engine, &take.id, false);
    assert_eq!(
        engine.take(&take.id).unwrap().last_media_error,
        Some(MediaError::NoAudioTrack)
    );

    let refused = MemorySource::refusing(SourceError::undecodable_media("cannot be read"));
    let e = engine
        .attach_source(&take.id, Arc::new(refused))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::UndecodableMedia, "{e}");
    assert_silent(&engine, &take.id, false);
}

#[test]
fn a_complete_take_is_no_longer_refused_by_the_gate() {
    // The gate lets a complete take through: the next error, if any, is not `take_not_complete`.
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    engine
        .attach_source(&take.id, Arc::new(MemorySource::tone(220.0, 2.0)))
        .unwrap();
    if let Err(e) = engine.start_analysis(&take.id) {
        assert_ne!(e.kind, ErrorKind::TakeNotComplete, "{e}");
    }
    if let Err(e) = engine.take_report(&take.id) {
        assert_ne!(e.kind, ErrorKind::TakeNotComplete, "{e}");
    }
}
