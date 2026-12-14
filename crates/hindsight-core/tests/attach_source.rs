//! `attach_source` at the engine level: what a source's refusal becomes, and what the engine
//! checks for every kind of source. Real files are in `hindsight-io`.
mod support;

use hindsight_audio::MemorySource;
use hindsight_core::*;
use std::sync::Arc;
use support::*;

/// Attach a source that refuses with `error` to a fresh take of a score that the engine imports
/// on first use, and return the take and the error.
fn refused_with(engine: &Engine, error: SourceError) -> (Take, Error) {
    let score = engine
        .scores()
        .unwrap()
        .into_iter()
        .next()
        .unwrap_or_else(|| import_hand(engine, "scale_g_major.musicxml"));
    let take = engine.create_take(&score.id, None).unwrap();
    let e = engine
        .attach_source(&take.id, Arc::new(MemorySource::refusing(error)))
        .unwrap_err();
    (engine.take(&take.id).unwrap(), e)
}

#[test]
fn each_media_failure_keeps_its_category_and_is_remembered() {
    let table = [
        (
            SourceError::undecodable_media("cannot be read"),
            ErrorKind::UndecodableMedia,
            MediaError::UndecodableMedia,
        ),
        (
            SourceError::no_audio_track("no audio"),
            ErrorKind::NoAudioTrack,
            MediaError::NoAudioTrack,
        ),
        (
            SourceError::too_large("too large"),
            ErrorKind::TooLarge,
            MediaError::TooLarge,
        ),
        (
            SourceError::too_long("too long"),
            ErrorKind::TooLong,
            MediaError::TooLong,
        ),
        (
            SourceError::interrupted("interrupted"),
            ErrorKind::Interrupted,
            MediaError::Interrupted,
        ),
        (
            SourceError::source_changed("changed"),
            ErrorKind::SourceChanged,
            MediaError::SourceChanged,
        ),
    ];
    let engine = test_engine();
    for (source_error, kind, media_error) in table {
        let message = source_error.message.clone();
        let (take, e) = refused_with(&engine, source_error);
        assert_eq!(e.kind, kind);
        assert_eq!(e.message, message, "the message is the source's own");
        assert_eq!(take.state, TakeState::Receiving);
        assert_eq!(take.last_media_error, Some(media_error));
        assert!(take.media.is_none() && !take.media_in_progress);
    }
}

#[test]
fn a_source_that_is_still_capturing_is_refused_without_a_media_error() {
    let engine = test_engine();
    let (take, e) = refused_with(&engine, SourceError::still_capturing("still recording"));
    assert_eq!(e.kind, ErrorKind::SourceNotFinished);
    assert_eq!(take.state, TakeState::Receiving);
    assert_eq!(take.last_media_error, None);
}

#[test]
fn a_failed_attempt_can_be_followed_by_a_good_one() {
    let engine = test_engine();
    let (take, _) = refused_with(&engine, SourceError::interrupted("cut off"));
    let done = engine
        .attach_source(&take.id, Arc::new(MemorySource::tone(220.0, 2.0)))
        .unwrap();
    assert_eq!(done.state, TakeState::Complete);
    assert_eq!(done.last_media_error, None);
}

#[test]
fn the_engine_refuses_a_source_longer_than_its_limit() {
    let engine = Engine::new(EngineConfig {
        max_media_seconds: 1,
        ..EngineConfig::default()
    })
    .unwrap();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    let e = engine
        .attach_source(&take.id, Arc::new(MemorySource::tone(220.0, 2.0)))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::TooLong);
    assert_eq!(
        engine.take(&take.id).unwrap().last_media_error,
        Some(MediaError::TooLong)
    );
}

#[test]
fn a_memory_take_has_a_media_record_without_a_stored_copy() {
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    let done = engine
        .attach_source(&take.id, Arc::new(MemorySource::tone(220.0, 2.0)))
        .unwrap();
    let media = done.media.unwrap();
    assert_eq!(media.container, "memory");
    assert!(media.stored_path.is_none() && media.sha256.is_none() && media.size_bytes.is_none());
    assert!((media.duration_seconds - 2.0).abs() < 1e-6);
    let again = engine.attach_source(&take.id, Arc::new(MemorySource::tone(220.0, 2.0)));
    assert_eq!(again.unwrap_err().kind, ErrorKind::MediaAlreadyComplete);
}
