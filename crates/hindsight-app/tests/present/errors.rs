//! `present::errors`: the sentences for engine errors and reason codes.

use hindsight_app::present::errors::{
    ErrorContext, RecordingFailure, duration_limit, error_sentence, reason_sentence,
    recording_failure_sentence, size_limit,
};
use hindsight_core::{Error, ErrorKind};
use serde_json::json;

/// A context that names the file the player chose.
fn with_file(file: &str) -> ErrorContext<'_> {
    ErrorContext {
        file: Some(file),
        ..ErrorContext::default()
    }
}

/// A media error whose detail names `path` and carries the `extra` fields.
fn media(kind: ErrorKind, path: &str, extra: serde_json::Value) -> Error {
    let mut detail = json!({ "path": path });
    detail
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    Error::with_detail(kind, format!("engine text about {path}"), detail)
}

#[test]
fn invalid_score_names_the_file_and_the_reason() {
    let e = Error::new(
        ErrorKind::InvalidScore,
        "suite.musicxml: the XML is not well-formed",
    );
    assert_eq!(
        error_sentence(&e, &with_file("suite.musicxml")),
        "\u{201c}suite.musicxml\u{201d} is not a MusicXML score the app can read: the XML is not well-formed."
    );
}

#[test]
fn invalid_score_does_not_double_the_full_stop() {
    let e = Error::new(ErrorKind::InvalidScore, "a.xml: no parts.");
    assert!(error_sentence(&e, &with_file("a.xml")).ends_with("no parts."));
    assert!(!error_sentence(&e, &with_file("a.xml")).ends_with(".."));
}

#[test]
fn invalid_score_keeps_a_message_that_does_not_start_with_the_file() {
    let e = Error::new(ErrorKind::InvalidScore, "the container has no rootfile");
    assert_eq!(
        error_sentence(&e, &with_file("a.mxl")),
        "\u{201c}a.mxl\u{201d} is not a MusicXML score the app can read: the container has no rootfile."
    );
}

#[test]
fn invalid_sidecar_names_the_sidecar_from_the_detail() {
    let e = Error::with_detail(
        ErrorKind::InvalidSidecar,
        "/home/u/scores/suite.omr.json: missing field `title`",
        json!({ "path": "/home/u/scores/suite.omr.json" }),
    );
    assert_eq!(
        error_sentence(&e, &with_file("suite.musicxml")),
        "The OMR sidecar \u{201c}suite.omr.json\u{201d} is not valid: missing field `title`. Nothing was added."
    );
}

#[test]
fn score_inconsistent_counts_the_measures() {
    let e = Error::with_detail(
        ErrorKind::ScoreInconsistent,
        "engine text",
        json!({ "score_id": "scr_1" }),
    );
    let ctx = ErrorContext {
        inconsistent_measures: Some(3),
        ..ErrorContext::default()
    };
    assert_eq!(
        error_sentence(&e, &ctx),
        "Takes cannot be added: 3 measures do not match their time signature."
    );
    let one = ErrorContext {
        inconsistent_measures: Some(1),
        ..ErrorContext::default()
    };
    assert_eq!(
        error_sentence(&e, &one),
        "Takes cannot be added: 1 measure does not match its time signature."
    );
}

#[test]
fn media_rejections_name_the_file_from_the_path() {
    let none = ErrorContext::default();
    let cases = [
        (
            ErrorKind::UndecodableMedia,
            "\u{201c}take 1.m4a\u{201d} could not be decoded as audio or video.",
        ),
        (
            ErrorKind::NoAudioTrack,
            "\u{201c}take 1.m4a\u{201d} contains video but no audio track.",
        ),
        (
            ErrorKind::SourceChanged,
            "\u{201c}take 1.m4a\u{201d} changed while it was being copied. If it is still being written, try again when it is finished.",
        ),
        (
            ErrorKind::Interrupted,
            "Reading \u{201c}take 1.m4a\u{201d} stopped part-way. Try again.",
        ),
    ];
    for (kind, sentence) in cases {
        let e = media(kind, "/media/take 1.m4a", json!({}));
        assert_eq!(error_sentence(&e, &none), sentence, "{kind}");
    }
}

#[test]
fn the_detail_path_wins_over_the_context_file() {
    let e = media(ErrorKind::NoAudioTrack, "/a/b/clip.mp4", json!({}));
    assert_eq!(
        error_sentence(&e, &with_file("other.mp4")),
        "\u{201c}clip.mp4\u{201d} contains video but no audio track."
    );
}

#[test]
fn the_context_file_stands_in_when_the_detail_has_no_path() {
    let e = Error::new(ErrorKind::UndecodableMedia, "engine text");
    assert_eq!(
        error_sentence(&e, &with_file("clip.mp4")),
        "\u{201c}clip.mp4\u{201d} could not be decoded as audio or video."
    );
}

#[test]
fn too_large_states_the_size_limit() {
    let e = media(
        ErrorKind::TooLarge,
        "/media/big.wav",
        json!({ "max_media_bytes": 4_u64 * 1024 * 1024 * 1024, "size_bytes": 5_000_000_000_u64 }),
    );
    assert_eq!(
        error_sentence(&e, &ErrorContext::default()),
        "\u{201c}big.wav\u{201d} is larger than the limit of 4 GiB."
    );
}

#[test]
fn too_large_after_growing_during_the_copy_still_states_the_limit() {
    let e = media(
        ErrorKind::TooLarge,
        "/media/big.wav",
        json!({ "max_media_bytes": 1024 * 1024, "size_bytes": null }),
    );
    assert_eq!(
        error_sentence(&e, &ErrorContext::default()),
        "\u{201c}big.wav\u{201d} is larger than the limit of 1 MiB."
    );
}

#[test]
fn too_long_states_the_duration_limit() {
    let e = media(
        ErrorKind::TooLong,
        "/media/long.wav",
        json!({ "duration_seconds": 4000.0, "max_media_seconds": 1800 }),
    );
    assert_eq!(
        error_sentence(&e, &ErrorContext::default()),
        "\u{201c}long.wav\u{201d} is longer than the limit of 30 minutes."
    );
}

#[test]
fn limits_read_in_plain_units() {
    assert_eq!(size_limit(4 * 1024 * 1024 * 1024), "4 GiB");
    assert_eq!(size_limit(1536 * 1024 * 1024), "1.5 GiB");
    assert_eq!(size_limit(500 * 1024 * 1024), "500 MiB");
    assert_eq!(size_limit(64 * 1024), "64 KiB");
    assert_eq!(size_limit(900), "900 bytes");
    assert_eq!(duration_limit(1800), "30 minutes");
    assert_eq!(duration_limit(60), "1 minute");
    assert_eq!(duration_limit(90), "1 min 30 s");
    assert_eq!(duration_limit(45), "45 s");
}

#[test]
fn unknown_kinds_return_the_engine_message_unchanged() {
    let none = ErrorContext::default();
    for kind in [
        ErrorKind::SourceNotFinished,
        ErrorKind::AmbiguousPart,
        ErrorKind::DuplicateScore,
        ErrorKind::Internal,
        ErrorKind::NotFound,
        ErrorKind::RatingRequired,
    ] {
        let e = Error::with_detail(kind, "the engine's own words", json!({ "path": "/x/y" }));
        assert_eq!(
            error_sentence(&e, &none),
            "the engine's own words",
            "{kind}"
        );
    }
}

#[test]
fn every_kind_gives_a_sentence_without_placeholders() {
    let ctx = with_file("f.xml");
    for kind in ErrorKind::ALL {
        let e = Error::new(kind, "engine message");
        let s = error_sentence(&e, &ctx);
        assert!(!s.is_empty(), "{kind}");
        assert!(!s.contains('{') && !s.contains('}'), "{kind}: {s}");
    }
}

#[test]
fn missing_data_falls_back_to_the_engine_message() {
    let none = ErrorContext::default();
    let no_file = Error::new(ErrorKind::NoAudioTrack, "engine message");
    assert_eq!(error_sentence(&no_file, &none), "engine message");
    let no_limit = media(ErrorKind::TooLarge, "/m/a.wav", json!({}));
    assert_eq!(
        error_sentence(&no_limit, &none),
        "engine text about /m/a.wav"
    );
    let no_count = Error::new(ErrorKind::ScoreInconsistent, "engine message");
    assert_eq!(error_sentence(&no_count, &none), "engine message");
}

#[test]
fn stored_copy_changed_keeps_the_earlier_report() {
    assert_eq!(
        reason_sentence(
            "stored_copy_changed",
            "engine words",
            &ErrorContext::default()
        ),
        "The saved copy of this recording is missing or has changed, so it cannot be analysed again. The earlier report is kept."
    );
}

#[test]
fn source_failed_quotes_the_engine_message() {
    assert_eq!(
        reason_sentence("source_failed", "disk read error", &ErrorContext::default()),
        "Reading this recording stopped part-way: disk read error."
    );
    assert_eq!(
        reason_sentence(
            "source_failed",
            "disk read error.",
            &ErrorContext::default()
        ),
        "Reading this recording stopped part-way: disk read error."
    );
}

#[test]
fn decode_error_names_the_file() {
    assert_eq!(
        reason_sentence("decode_error", "engine words", &with_file("take.ogg")),
        "\u{201c}take.ogg\u{201d} could not be decoded as audio."
    );
    assert_eq!(
        reason_sentence("decode_error", "engine words", &ErrorContext::default()),
        "engine words"
    );
}

#[test]
fn other_reason_codes_return_the_engine_message_unchanged() {
    for code in ["too_long", "internal", "no_pitch_found", ""] {
        assert_eq!(
            reason_sentence(code, "engine words", &with_file("x.wav")),
            "engine words",
            "{code}"
        );
    }
}

#[test]
fn recording_that_cannot_start_says_why_in_plain_words() {
    assert_eq!(
        recording_failure_sentence(&RecordingFailure::NoServer, "PipeWire is not running"),
        "PipeWire is not running, so the app cannot record."
    );
    assert_eq!(
        recording_failure_sentence(&RecordingFailure::NoInput, "no audio input found"),
        "No audio input was found, so the app cannot record."
    );
    assert_eq!(
        recording_failure_sentence(
            &RecordingFailure::NoOpus,
            "this system's FFmpeg cannot write Opus"
        ),
        "This system\u{2019}s FFmpeg cannot write Opus, so the app cannot record."
    );
    assert_eq!(
        recording_failure_sentence(
            &RecordingFailure::NoCapture,
            "audio capture is not available on this build"
        ),
        "Audio capture is not available in this build of the app, so it cannot record."
    );
}

#[test]
fn the_io_modules_unavailable_messages_are_recognised() {
    for (message, failure) in [
        ("PipeWire is not running", RecordingFailure::NoServer),
        ("no audio input found", RecordingFailure::NoInput),
        (
            "this system's FFmpeg cannot write Opus",
            RecordingFailure::NoOpus,
        ),
        (
            "audio capture is not available on this build",
            RecordingFailure::NoCapture,
        ),
    ] {
        assert_eq!(RecordingFailure::from_unavailable(message), Some(failure));
    }
    assert_eq!(RecordingFailure::from_unavailable("something else"), None);
}

#[test]
fn a_blocked_input_quotes_the_io_modules_reason() {
    assert_eq!(
        recording_failure_sentence(
            &RecordingFailure::StartFailed,
            "the input is blocked by the sandbox."
        ),
        "The audio input could not be opened: the input is blocked by the sandbox."
    );
}

#[test]
fn a_lost_input_says_whether_anything_was_kept() {
    assert_eq!(
        recording_failure_sentence(
            &RecordingFailure::InputLost { has_audio: true },
            "the device was unplugged"
        ),
        "The recording stopped because the audio input was lost: the device was unplugged. What was captured can still be saved."
    );
    assert_eq!(
        recording_failure_sentence(
            &RecordingFailure::InputLost { has_audio: false },
            "the device was unplugged"
        ),
        "The recording stopped because the audio input was lost: the device was unplugged. Nothing was captured."
    );
}

#[test]
fn the_limit_is_stated_in_plain_units() {
    assert_eq!(
        recording_failure_sentence(&RecordingFailure::LimitReached { seconds: 1800 }, ""),
        "The recording stopped by itself at the limit of 30 minutes."
    );
    assert_eq!(
        recording_failure_sentence(&RecordingFailure::LimitReached { seconds: 90 }, ""),
        "The recording stopped by itself at the limit of 1 min 30 s."
    );
}

#[test]
fn a_write_failure_keeps_the_recording_and_quotes_the_reason() {
    assert_eq!(
        recording_failure_sentence(&RecordingFailure::WriteFailed, "No space left on device."),
        "The recording could not be saved: No space left on device. It is kept, so you can choose another place."
    );
}

#[test]
fn another_failure_keeps_the_io_modules_message() {
    assert_eq!(
        recording_failure_sentence(&RecordingFailure::Other, "stream state error"),
        "stream state error"
    );
}

#[test]
fn no_recording_sentence_leaves_a_placeholder() {
    for failure in [
        RecordingFailure::NoServer,
        RecordingFailure::NoInput,
        RecordingFailure::NoOpus,
        RecordingFailure::NoCapture,
        RecordingFailure::StartFailed,
        RecordingFailure::InputLost { has_audio: true },
        RecordingFailure::InputLost { has_audio: false },
        RecordingFailure::LimitReached { seconds: 1800 },
        RecordingFailure::WriteFailed,
        RecordingFailure::Other,
    ] {
        let text = recording_failure_sentence(&failure, "reason");
        assert!(!text.contains('{'), "{failure:?}: {text}");
    }
}
