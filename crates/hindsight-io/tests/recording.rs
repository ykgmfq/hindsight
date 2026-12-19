//! `Recording` records from a backend, keeps the audio unreadable, and saves it as an Opus file.
//!
//! No audio device is involved: the stand-in of `tests/support` plays a tone from memory.
mod support;

use hindsight_io::{
    Recording, RecordingState, SAMPLE_RATE, SourceErrorKind, StopReason, ToneBackend,
};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use support::standin::StandIn;
use support::*;

/// One Opus frame (20 ms) at the seam rate.
const OPUS_FRAME_AT_SEAM: usize = SAMPLE_RATE as usize / 50;

/// Wait until `condition` holds, or panic.
fn wait_until(what: &str, condition: impl Fn() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_recording_can_be_shared_with_a_worker_thread() {
    fn shareable<T: Send + Sync>() {}
    shareable::<Recording>();
}

#[test]
fn a_recording_goes_from_idle_to_saved_and_the_file_has_its_length() {
    let backend = StandIn::tone(440.0, 1.0);
    let probe = backend.probe();
    let recording = Recording::with_backend(Box::new(backend), None);
    assert_eq!(recording.state(), RecordingState::Idle);
    assert_eq!(probe.starts.load(Ordering::SeqCst), 0, "new opens nothing");

    recording.start().expect("start");
    assert_eq!(recording.state(), RecordingState::Recording);
    wait_until("the backend to deliver", || {
        probe.delivered_all.load(Ordering::SeqCst)
    });
    recording.stop().expect("stop");
    assert_eq!(
        recording.state(),
        RecordingState::Stopped(StopReason::Player)
    );
    assert!(
        probe.stopped.load(Ordering::SeqCst),
        "stop ends the session"
    );

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("take.opus");
    recording.save_to(&path).expect("save");
    assert_eq!(recording.state(), RecordingState::Saved);

    let prepared = prepare_file(&path).expect("the file is a source");
    let heard = read_all(&prepared.source).expect("read back");
    // One second of tone, within the converter's rounding and one Opus frame.
    let expected = SAMPLE_RATE as usize;
    let off = heard.len().abs_diff(expected);
    assert!(off <= OPUS_FRAME_AT_SEAM, "length off by {off} samples");
    let hz = zero_crossing_hz(&heard[heard.len() / 4..heard.len() * 3 / 4]);
    assert!(
        (hz - 440.0).abs() < 5.0,
        "the tone keeps its pitch: {hz} Hz"
    );
}

#[test]
fn saving_is_visible_from_another_thread_and_refuses_discard_and_a_second_save() {
    // Two minutes of tone, handed out as fast as it is pulled, keep the encoder busy long enough to look at.
    let backend = ToneBackend::new(220.0, 120.0);
    let finished = backend.finished();
    let recording = Arc::new(Recording::with_backend(Box::new(backend), None));
    recording.start().expect("start");
    wait_until("the tone to be delivered", || {
        finished.load(Ordering::SeqCst)
    });
    recording.stop().expect("stop");

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.opus");
    let worker = {
        let recording = Arc::clone(&recording);
        let path = path.clone();
        std::thread::spawn(move || recording.save_to(&path))
    };
    wait_until("the save to show", || {
        recording.state() != RecordingState::Stopped(StopReason::Player)
    });
    assert_eq!(recording.state(), RecordingState::Saving);
    let e = recording.discard().unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::Internal, "{e}");
    let e = recording
        .save_to(&dir.path().join("second.opus"))
        .unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::Internal, "{e}");
    assert_eq!(recording.state(), RecordingState::Saving);

    worker.join().unwrap().expect("save");
    assert_eq!(recording.state(), RecordingState::Saved);
    assert!(!dir.path().join("second.opus").exists());
}

#[test]
fn start_refuses_a_second_time() {
    let backend = StandIn::tone(440.0, 1.0);
    let probe = backend.probe();
    let recording = Recording::with_backend(Box::new(backend), None);
    recording.start().expect("start");

    let e = recording.start().unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::Internal, "{e}");
    assert_eq!(probe.starts.load(Ordering::SeqCst), 1, "no second input");
    assert_eq!(recording.state(), RecordingState::Recording);

    recording.stop().expect("stop");
    let e = recording.start().unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::Internal, "{e}");
    assert_eq!(probe.starts.load(Ordering::SeqCst), 1);
}

#[test]
fn nothing_is_saved_before_the_recording_has_ended() {
    let recording = Recording::with_backend(Box::new(StandIn::tone(440.0, 1.0)), None);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("early.opus");
    assert!(recording.save_to(&path).is_err());
    assert_eq!(recording.state(), RecordingState::Idle);

    recording.start().expect("start");
    assert!(recording.save_to(&path).is_err());
    assert!(recording.stop().is_ok());
    assert!(!path.exists());
}

#[test]
fn discard_drops_the_recording() {
    let backend = StandIn::tone(440.0, 1.0);
    let probe = backend.probe();
    let recording = Recording::with_backend(Box::new(backend), None);
    recording.start().expect("start");
    let e = recording.discard().unwrap_err();
    assert_eq!(
        e.kind,
        SourceErrorKind::Internal,
        "a running recording is stopped first"
    );
    assert_eq!(recording.state(), RecordingState::Recording);

    wait_until("the backend to deliver", || {
        probe.delivered_all.load(Ordering::SeqCst)
    });
    recording.stop().expect("stop");
    recording.discard().expect("discard");
    assert_eq!(recording.state(), RecordingState::Discarded);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dropped.opus");
    assert!(recording.save_to(&path).is_err());
    assert!(!path.exists());
    assert!(recording.start().is_err());
}

#[test]
fn an_idle_recording_can_be_discarded_without_opening_an_input() {
    let backend = StandIn::tone(440.0, 1.0);
    let probe = backend.probe();
    let recording = Recording::with_backend(Box::new(backend), None);
    recording.discard().expect("discard");
    assert_eq!(recording.state(), RecordingState::Discarded);
    assert_eq!(probe.starts.load(Ordering::SeqCst), 0);
}

/// The audio never leaves a `Recording`: no public item of its source returns samples, levels,
/// lengths or counts, which is how the app is kept from showing anything of a performance.
#[test]
fn no_public_item_of_the_recording_returns_audio_derived_values() {
    let source =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/recording.rs"))
            .expect("the source of the recording");
    // Whole words only, so that `Result` or `SourceError` never match on a substring.
    const FORBIDDEN: &[&str] = &[
        "f32", "f64", "usize", "isize", "u8", "u16", "u32", "u64", "i16", "i32", "i64", "Duration",
        "Vec", "Arc", "Instant", "Option",
    ];
    let words = |text: &str| {
        text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };

    let lines: Vec<&str> = source.lines().collect();
    let mut checked = 0;
    for (i, line) in lines.iter().enumerate() {
        let line = line.trim_start();
        if !line.starts_with("pub ") && !line.starts_with("pub(") {
            continue;
        }
        checked += 1;
        // A signature may span lines; its return type is what follows `->` up to the body or the end.
        let mut text = String::new();
        for next in &lines[i..] {
            text.push_str(next);
            text.push(' ');
            if next.contains('{') || next.contains(';') {
                break;
            }
        }
        let head = text.split(['{', ';']).next().unwrap_or_default();
        let returned = match head.split_once("->") {
            Some((_, ret)) => ret.to_owned(),
            // A public field or a type: the whole item is what it exposes.
            None if !head.contains("fn ")
                && !head.contains("struct ")
                && !head.contains("enum ") =>
            {
                head.to_owned()
            }
            None => String::new(),
        };
        for word in words(&returned) {
            assert!(
                !FORBIDDEN.contains(&word.as_str()),
                "line {}: `{}` exposes `{word}`",
                i + 1,
                line.trim_end()
            );
        }
    }
    assert!(checked >= 7, "the check looked at {checked} public items");
}
