//! Taking a finished media file through `FileSource`: error kinds, the private read-only copy and
//! the guarantee that the user's file is never touched.
mod support;

use hindsight_core::*;
use hindsight_io::FileSource;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::*;

/// Unwrap the error of `r`, asserting its kind.
fn expect_err<T: std::fmt::Debug>(r: hindsight_core::Result<T>, kind: ErrorKind) -> Error {
    match r {
        Ok(v) => panic!("expected {kind:?}, got Ok({v:?})"),
        Err(e) => {
            assert_eq!(e.kind, kind, "{e}");
            e
        }
    }
}

/// An engine whose work directory lives inside `parent`, so the tests can look inside it.
fn engine_in(parent: &Path, f: impl FnOnce(&mut EngineConfig)) -> Engine {
    let mut config = EngineConfig {
        work_dir: Some(parent.to_path_buf()),
        ..EngineConfig::default()
    };
    f(&mut config);
    Engine::new(config).expect("engine")
}

/// An engine with a score and one `receiving` take.
fn engine_with_take() -> (Engine, ScoreSummary, Take) {
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine
        .create_take(&score.id, Some("first".into()))
        .expect("create_take");
    (engine, score, take)
}

/// The modification time of a file.
fn mtime(p: &Path) -> std::time::SystemTime {
    std::fs::metadata(p).unwrap().modified().unwrap()
}

/// Every file below `dir`, recursively.
fn files_below(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(files_below(&p));
        } else {
            out.push(p);
        }
    }
    out
}

/// Wait until `take.media_in_progress` is true (the copy has started), or panic.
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

#[test]
fn create_take_starts_receiving_with_no_media() {
    let (engine, score, take) = engine_with_take();
    assert_eq!(take.score_id, score.id);
    assert_eq!(take.label.as_deref(), Some("first"));
    assert_eq!(take.state, TakeState::Receiving);
    assert!(take.media.is_none() && take.completed_at.is_none() && take.rating.is_none());
    assert!(!take.media_in_progress && take.last_media_error.is_none());
    assert!(take.analysis_ids.is_empty());
    assert_eq!(engine.take(&take.id).unwrap(), take);
    assert_eq!(engine.scores().unwrap()[0].take_count, 1);
    assert_serialises_valid("Take", &take);
}

#[test]
fn unknown_ids_give_not_found() {
    let (engine, _score, take) = engine_with_take();
    let ghost_take: TakeId = format!("tak_{}", "0".repeat(32)).parse().unwrap();
    let ghost_score: ScoreId = format!("scr_{}", "0".repeat(32)).parse().unwrap();
    expect_err(engine.create_take(&ghost_score, None), ErrorKind::NotFound);
    expect_err(engine.take(&ghost_take), ErrorKind::NotFound);
    expect_err(engine.takes(&ghost_score), ErrorKind::NotFound);
    expect_err(
        engine.attach_file(&ghost_take, &media_fixture("tone.flac")),
        ErrorKind::NotFound,
    );
    // The real take is unaffected.
    assert_eq!(engine.take(&take.id).unwrap().state, TakeState::Receiving);
}

#[test]
fn scenario_2_1_audio_files_are_stored_intact() {
    let parent = tempfile::tempdir().unwrap();
    let engine = engine_in(parent.path(), |_| {});
    let score = import_hand(&engine, "scale_g_major.musicxml");
    for (name, container) in [
        ("tone.flac", "flac"),
        ("tone.mp3", "mp3"),
        ("tone.m4a", "mov,mp4,m4a"),
        ("tone.webm", "matroska,webm"),
    ] {
        let source = media_fixture(name);
        let before = (sha256_file(&source), mtime(&source));
        let take = engine.create_take(&score.id, Some(name.into())).unwrap();
        let done = engine
            .attach_file(&take.id, &source)
            .unwrap_or_else(|e| panic!("{name}: {e}"));

        assert_eq!(done.state, TakeState::Complete, "{name}");
        assert!(
            done.completed_at.is_some()
                && !done.media_in_progress
                && done.last_media_error.is_none()
        );
        let media = done.media.as_ref().expect("media");
        assert_eq!(media.source_path, source.display().to_string());
        assert_eq!(
            media.size_bytes,
            Some(std::fs::metadata(&source).unwrap().len()),
            "{name}"
        );
        assert_eq!(
            media.sha256.as_deref(),
            Some(before.0.as_str()),
            "{name}: sha256 of the source"
        );
        assert!(
            media.container.contains(container),
            "{name}: container {}",
            media.container
        );
        assert!(
            (media.duration_seconds - 2.0).abs() < 0.1,
            "{name}: {}",
            media.duration_seconds
        );
        assert!(!media.has_video && media.audio_track_count == 1, "{name}");
        let track = media.audio_track.as_ref().expect("a file has a track");
        assert_eq!(track.stream_index, 0);
        assert!(track.sample_rate > 0 && track.channels >= 1);

        // The stored copy is byte-identical, read-only (0400), in a private directory (0700)
        // inside the engine's work directory, and not the user's file.
        let stored = Path::new(media.stored_path.as_deref().expect("a file is stored"));
        assert_ne!(stored, source);
        assert!(
            stored.starts_with(parent.path()),
            "{name}: {stored:?} is outside the work directory"
        );
        assert_eq!(
            std::fs::read(stored).unwrap(),
            std::fs::read(&source).unwrap(),
            "{name}"
        );
        assert_eq!(
            std::fs::metadata(stored).unwrap().permissions().mode() & 0o777,
            0o400,
            "{name}"
        );
        let dir_mode = std::fs::metadata(stored.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(dir_mode, 0o700, "{name}");

        // The source is untouched.
        assert_eq!(
            (sha256_file(&source), mtime(&source)),
            before,
            "{name}: source modified"
        );
        assert_eq!(engine.take(&take.id).unwrap(), done);
        assert_serialises_valid("Take", &done);
    }
}

#[test]
fn scenario_2_2_video_files_use_their_audio_track_only() {
    let (engine, _score, take) = engine_with_take();
    let done = engine
        .attach_file(&take.id, &media_fixture("video_audio.mp4"))
        .unwrap();
    assert_eq!(done.state, TakeState::Complete);
    let media = done.media.unwrap();
    assert!(media.has_video);
    assert_eq!(media.audio_track_count, 1);
    let track = media.audio_track.unwrap();
    // The video stream is stream 0; the audio stream is named by its container index.
    assert_eq!(track.stream_index, 1);
    assert_eq!(track.codec, "aac");
    assert_eq!(track.channels, 1);
    assert_eq!(track.sample_rate, 44100);
}

#[test]
fn scenario_2_3_the_default_flagged_track_is_chosen() {
    let (engine, _score, take) = engine_with_take();
    let done = engine
        .attach_file(&take.id, &media_fixture("two_audio_tracks.mkv"))
        .unwrap();
    let media = done.media.unwrap();
    assert_eq!(media.audio_track_count, 2);
    assert!(!media.has_video);
    let track = media.audio_track.unwrap();
    // Stream 0 is 220 Hz and not default; stream 1 is 330 Hz and flagged default.
    assert_eq!(track.stream_index, 1);
    assert!(track.is_default);
    assert_eq!(track.selection_reason, SelectionReason::DefaultDisposition);
    assert_eq!(track.title.as_deref(), Some("second"));
    assert_eq!(track.codec, "flac");
}

#[test]
fn a_single_stream_without_default_flag_is_the_first_audio_stream() {
    // `ffmpeg` flags nothing as default in a bare FLAC file, so the first audio stream is used.
    let (engine, _score, take) = engine_with_take();
    let media = engine
        .attach_file(&take.id, &media_fixture("tone.flac"))
        .unwrap()
        .media
        .unwrap();
    let track = media.audio_track.unwrap();
    assert_eq!(track.stream_index, 0);
    if !track.is_default {
        assert_eq!(track.selection_reason, SelectionReason::FirstAudioStream);
    }
}

#[test]
fn scenario_2_4_rejected_files_leave_the_take_receiving() {
    let parent = tempfile::tempdir().unwrap();
    let engine = engine_in(parent.path(), |_| {});
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();

    // Video only: no_audio_track, naming the file.
    let video_only = media_fixture("video_only.mp4");
    let e = expect_err(
        engine.attach_file(&take.id, &video_only),
        ErrorKind::NoAudioTrack,
    );
    assert!(
        e.message
            .contains("contains video but no audio track to analyse"),
        "{}",
        e.message
    );
    assert!(e.message.contains("video_only.mp4"), "{}", e.message);
    let t = engine.take(&take.id).unwrap();
    assert_eq!(t.state, TakeState::Receiving);
    assert_eq!(t.last_media_error, Some(MediaError::NoAudioTrack));
    assert!(t.media.is_none() && !t.media_in_progress);
    assert!(
        files_below(parent.path()).is_empty(),
        "a rejected copy must be deleted"
    );
    assert_serialises_valid("Take", &t);

    // Corrupt (truncated) and not-media files: undecodable_media.
    for name in ["corrupt.m4a", "not_audio.flac"] {
        let e = expect_err(
            engine.attach_file(&take.id, &media_fixture(name)),
            ErrorKind::UndecodableMedia,
        );
        assert!(e.message.contains(name), "{}", e.message);
        let t = engine.take(&take.id).unwrap();
        assert_eq!(t.state, TakeState::Receiving, "{name}");
        assert_eq!(
            t.last_media_error,
            Some(MediaError::UndecodableMedia),
            "{name}"
        );
        assert!(t.media.is_none(), "{name}");
        assert!(
            files_below(parent.path()).is_empty(),
            "{name}: a rejected copy must be deleted"
        );
    }

    // A later attempt succeeds and clears the error.
    let done = engine
        .attach_file(&take.id, &media_fixture("tone.flac"))
        .unwrap();
    assert_eq!(done.state, TakeState::Complete);
    assert!(done.last_media_error.is_none());
    assert_eq!(files_below(parent.path()).len(), 1);
}

#[test]
fn bad_paths_give_invalid_path_and_leave_the_take_alone() {
    let (engine, _score, take) = engine_with_take();
    let dir = tempfile::tempdir().unwrap();
    for (what, path) in [
        ("relative", PathBuf::from("tone.flac")),
        ("missing", dir.path().join("nope.flac")),
        ("directory", dir.path().to_path_buf()),
    ] {
        let e = expect_err(engine.attach_file(&take.id, &path), ErrorKind::InvalidPath);
        assert!(!e.message.is_empty(), "{what}");
    }
    let t = engine.take(&take.id).unwrap();
    assert_eq!(t.state, TakeState::Receiving);
    assert!(
        !t.media_in_progress,
        "the claim on the take must be released"
    );
    assert!(
        t.last_media_error.is_none(),
        "invalid_path is not a media error"
    );
    // Still usable.
    assert_eq!(
        engine
            .attach_file(&take.id, &media_fixture("tone.flac"))
            .unwrap()
            .state,
        TakeState::Complete
    );
}

#[test]
fn a_complete_take_refuses_a_second_attach() {
    let (engine, _score, take) = engine_with_take();
    let done = engine
        .attach_file(&take.id, &media_fixture("tone.flac"))
        .unwrap();
    let e = expect_err(
        engine.attach_file(&take.id, &media_fixture("tone.mp3")),
        ErrorKind::MediaAlreadyComplete,
    );
    assert!(e.message.contains(&take.id.to_string()), "{}", e.message);
    assert_eq!(
        engine.take(&take.id).unwrap(),
        done,
        "the stored media is unchanged"
    );
}

#[test]
fn a_second_attach_while_copying_gives_media_in_progress() {
    let (engine, _score, take) = engine_with_take();
    let worker = {
        let (engine, id) = (engine.clone(), take.id.clone());
        std::thread::spawn(move || {
            let slow = FileSource::throttled(media_fixture("tone.flac"), Duration::from_millis(40));
            engine.attach_source(&id, Arc::new(slow))
        })
    };
    wait_in_progress(&engine, &take.id);
    let e = expect_err(
        engine.attach_file(&take.id, &media_fixture("tone.mp3")),
        ErrorKind::MediaInProgress,
    );
    assert!(e.message.contains(&take.id.to_string()), "{}", e.message);
    let done = worker.join().unwrap().unwrap();
    assert_eq!(done.state, TakeState::Complete);
    assert_eq!(done.media.unwrap().audio_track.unwrap().codec, "flac");
}

#[test]
fn too_large_files_are_refused_before_copying() {
    let parent = tempfile::tempdir().unwrap();
    let engine = engine_in(parent.path(), |c| c.max_media_bytes = 10_000);
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    let e = expect_err(
        engine.attach_file(&take.id, &media_fixture("tone.flac")),
        ErrorKind::TooLarge,
    );
    assert!(
        e.message.contains("tone.flac") && e.message.contains("10000"),
        "{}",
        e.message
    );
    let t = engine.take(&take.id).unwrap();
    assert_eq!(
        (t.state, t.last_media_error),
        (TakeState::Receiving, Some(MediaError::TooLarge))
    );
    assert!(files_below(parent.path()).is_empty());
}

#[test]
fn too_long_files_are_refused_after_the_probe() {
    let parent = tempfile::tempdir().unwrap();
    let engine = engine_in(parent.path(), |c| c.max_media_seconds = 1);
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    let e = expect_err(
        engine.attach_file(&take.id, &media_fixture("tone.flac")),
        ErrorKind::TooLong,
    );
    assert!(e.message.contains("tone.flac"), "{}", e.message);
    let t = engine.take(&take.id).unwrap();
    assert_eq!(
        (t.state, t.last_media_error),
        (TakeState::Receiving, Some(MediaError::TooLong))
    );
    assert!(t.media.is_none());
    assert!(
        files_below(parent.path()).is_empty(),
        "the rejected copy must be deleted"
    );
}

#[test]
fn scenario_2_6_a_source_that_grows_during_the_copy_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("growing.flac");
    std::fs::copy(media_fixture("tone.flac"), &source).unwrap();
    let parent = tempfile::tempdir().unwrap();
    let engine = engine_in(parent.path(), |_| {});
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();

    let worker = {
        let (engine, id, source) = (engine.clone(), take.id.clone(), source.clone());
        std::thread::spawn(move || {
            let slow = FileSource::throttled(source, Duration::from_millis(40));
            engine.attach_source(&id, Arc::new(slow))
        })
    };
    wait_in_progress(&engine, &take.id);
    // The recorder is still writing: append to the file in the middle of the copy.
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&source)
            .unwrap();
        f.write_all(&[0u8; 512]).unwrap();
    }
    let e = expect_err(worker.join().unwrap(), ErrorKind::SourceChanged);
    assert!(e.message.contains("growing.flac"), "{}", e.message);
    let t = engine.take(&take.id).unwrap();
    assert_eq!(t.state, TakeState::Receiving);
    assert_eq!(t.last_media_error, Some(MediaError::SourceChanged));
    assert!(t.media.is_none() && !t.media_in_progress);
    assert!(
        files_below(parent.path()).is_empty(),
        "the partial copy must be deleted"
    );

    // Once the file has stopped changing, a retry succeeds and clears the error.
    let done = engine.attach_file(&take.id, &source).unwrap();
    assert_eq!(done.state, TakeState::Complete);
    assert!(done.last_media_error.is_none());
}

#[test]
fn a_read_only_source_directory_is_fine_and_the_source_is_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("take.webm");
    std::fs::copy(media_fixture("tone.webm"), &source).unwrap();
    std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o444)).unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
    let before = (sha256_file(&source), mtime(&source));

    let (engine, _score, take) = engine_with_take();
    let result = engine.attach_file(&take.id, &source);

    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(result.unwrap().state, TakeState::Complete);
    assert_eq!((sha256_file(&source), mtime(&source)), before);
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        1,
        "nothing was written beside the source"
    );
}

#[test]
fn the_work_directory_is_removed_on_shutdown() {
    let parent = tempfile::tempdir().unwrap();
    let engine = engine_in(parent.path(), |_| {});
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    let media = engine
        .attach_file(&take.id, &media_fixture("tone.flac"))
        .unwrap()
        .media
        .unwrap();
    let stored = PathBuf::from(media.stored_path.expect("a file is stored"));
    assert!(stored.is_file());
    let work = stored.parent().unwrap().to_path_buf();
    assert_ne!(work, parent.path());

    engine.shutdown();
    assert!(
        !stored.exists() && !work.exists(),
        "work directory must be removed"
    );
    assert!(
        parent.path().exists(),
        "the parent the caller supplied stays"
    );
    assert_eq!(engine.take(&take.id).unwrap_err().kind, ErrorKind::Internal);
    assert_eq!(
        engine.create_take(&score.id, None).unwrap_err().kind,
        ErrorKind::Internal
    );
    assert_eq!(
        engine
            .attach_file(&take.id, &media_fixture("tone.flac"))
            .unwrap_err()
            .kind,
        ErrorKind::Internal
    );
}

#[test]
fn takes_are_listed_oldest_first_per_score() {
    let engine = test_engine();
    let a = import_hand(&engine, "scale_g_major.musicxml");
    let b = import_hand(&engine, "bad_measure.musicxml");
    let t1 = engine.create_take(&a.id, Some("one".into())).unwrap();
    let t2 = engine.create_take(&b.id, None).unwrap();
    let t3 = engine.create_take(&a.id, Some("three".into())).unwrap();
    engine
        .attach_file(&t3.id, &media_fixture("tone.flac"))
        .unwrap();

    let of_a = engine.takes(&a.id).unwrap();
    assert_eq!(
        of_a.iter().map(|t| t.id.clone()).collect::<Vec<_>>(),
        vec![t1.id.clone(), t3.id.clone()]
    );
    assert_eq!(of_a[1].state, TakeState::Complete);
    assert_eq!(engine.takes(&b.id).unwrap().len(), 1);
    assert_eq!(engine.takes(&b.id).unwrap()[0].id, t2.id);
    assert!(of_a[0].created_at <= of_a[1].created_at);
}
