//! The Opus writer behind a saved recording (research R2 of the 002-desktop-app plan).
//!
//! The encoder and muxer are the linked FFmpeg's, so the tests check what a player gets: the format
//! of the file, that the same samples give the same bytes, and that the lossy copy changes neither
//! what the engine finds in it nor when the first note starts.
mod support;

#[path = "../../hindsight-core/tests/support/synth.rs"]
#[allow(dead_code)]
mod synth;

#[path = "../../hindsight-core/tests/support/performance.rs"]
#[allow(dead_code)]
mod performance;

use hindsight_core::*;
use hindsight_io::{SAMPLE_RATE, check_opus, write_opus};
use performance::presets;
use std::path::Path;
use support::*;

/// The rate of the saved file, Opus's own.
const FILE_RATE: u32 = 48_000;
/// One Opus frame (20 ms) at the seam rate.
const OPUS_FRAME_AT_SEAM: usize = SAMPLE_RATE as usize / 50;
/// One analysis frame (the hop of 256 samples) in seconds.
const ANALYSIS_FRAME_S: f64 = 256.0 / SAMPLE_RATE as f64;
/// What the saved copy may change in the tuning offset.
const TUNING_TOLERANCE_CENTS: f64 = 3.0;

/// `seconds` of a sine tone at `hz`, as the recorder would hold it.
fn tone(hz: f64, seconds: f64) -> Vec<f32> {
    let n = (seconds * f64::from(FILE_RATE)) as usize;
    (0..n)
        .map(|i| {
            (0.5 * (std::f64::consts::TAU * hz * i as f64 / f64::from(FILE_RATE)).sin()) as f32
        })
        .collect()
}

/// Write mono 32-bit float WAV, so that only the conversion to the seam rate differs from the Opus path.
fn write_wav(path: &Path, samples: &[f32]) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: FILE_RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(path, spec).expect("create wav");
    for s in samples {
        w.write_sample(*s).expect("write sample");
    }
    w.finalize().expect("finalise wav");
}

#[test]
fn the_encoder_and_the_muxer_are_found() {
    check_opus().expect("this FFmpeg writes Opus");
}

#[test]
fn the_file_is_mono_48_khz_opus() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tone.opus");
    write_opus(&path, &tone(440.0, 2.0)).expect("write");

    let head = std::fs::read(&path).unwrap();
    assert_eq!(&head[..4], b"OggS", "an Ogg file");
    assert!(
        head.windows(8).any(|w| w == b"OpusHead"),
        "an Opus stream header"
    );

    ffmpeg_next::init().unwrap();
    let input = ffmpeg_next::format::input(&path).expect("probe");
    let stream = input
        .streams()
        .best(ffmpeg_next::media::Type::Audio)
        .expect("audio stream");
    let params = stream.parameters();
    assert_eq!(params.id(), ffmpeg_next::codec::Id::OPUS);
    let audio = ffmpeg_next::codec::context::Context::from_parameters(params)
        .unwrap()
        .decoder()
        .audio()
        .expect("audio decoder");
    assert_eq!(audio.channels(), 1);
    assert_eq!(audio.rate(), FILE_RATE);
}

#[test]
fn the_same_samples_give_the_same_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let samples = tone(329.63, 3.0);
    let (a, b) = (dir.path().join("a.opus"), dir.path().join("b.opus"));
    write_opus(&a, &samples).expect("write a");
    write_opus(&b, &samples).expect("write b");
    assert_eq!(std::fs::read(a).unwrap(), std::fs::read(b).unwrap());
}

#[test]
fn reading_the_file_back_gives_the_recorded_length_within_one_opus_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tone.opus");
    let samples = tone(220.0, 5.0);
    write_opus(&path, &samples).expect("write");

    let prepared = prepare_file(&path).expect("prepare");
    let decoded = read_all(&prepared.source).expect("read back");
    let expected = samples.len() * SAMPLE_RATE as usize / FILE_RATE as usize;
    let off = decoded.len().abs_diff(expected);
    eprintln!(
        "opus: {} samples read back, {expected} recorded, off by {off}",
        decoded.len()
    );
    assert!(off <= OPUS_FRAME_AT_SEAM, "length off by {off} samples");

    let bytes = std::fs::metadata(&path).unwrap().len();
    eprintln!(
        "opus: {bytes} bytes for 5 s of tone, {:.0} kbps",
        bytes as f64 * 8.0 / 5.0 / 1000.0
    );
}

/// The analysis of one recording, as a file at `path`.
fn analyse_file(engine: &Engine, score: &ScoreId, path: &Path) -> AnalysisResult {
    let take = engine.create_take(score, None).expect("create take");
    engine.attach_file(&take.id, path).expect("attach");
    let analysis = run_analysis(engine, &take.id);
    assert_eq!(
        analysis.state,
        AnalysisState::Succeeded,
        "{:?}",
        analysis.error
    );
    analysis.result.expect("result")
}

#[test]
fn a_saved_performance_is_analysed_like_the_recording_itself() {
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let full = engine.score(&score.id, Include::ALL).expect("score");
    let performance = presets::clean(11)
        .with_offset(-20.0)
        .with_sample_rate(FILE_RATE)
        .perform(&full);
    assert_eq!(performance.sample_rate, FILE_RATE);

    let dir = tempfile::tempdir().unwrap();
    let (wav, opus) = (dir.path().join("take.wav"), dir.path().join("take.opus"));
    write_wav(&wav, &performance.samples);
    write_opus(&opus, &performance.samples).expect("write");

    let straight = analyse_file(&engine, &score.id, &wav);
    let saved = analyse_file(&engine, &score.id, &opus);

    let tuning = (saved.tuning_offset_cents - straight.tuning_offset_cents).abs();
    eprintln!(
        "opus: tuning {:.2} vs {:.2} cents",
        saved.tuning_offset_cents, straight.tuning_offset_cents
    );
    assert!(
        tuning <= TUNING_TOLERANCE_CENTS,
        "tuning moved by {tuning:.2} cents"
    );

    assert!(!straight.matches.is_empty());
    assert_eq!(saved.matches.len(), straight.matches.len());
    assert_eq!(saved.extra_notes.len(), straight.extra_notes.len());
    assert_eq!(saved.missed_event_indices, straight.missed_event_indices);
    let mut worst = 0.0f64;
    for (s, t) in saved.matches.iter().zip(&straight.matches) {
        assert_eq!(s.event_index, t.event_index);
        let moved = (s.onset_seconds - t.onset_seconds).abs();
        worst = worst.max(moved);
        assert!(
            moved <= ANALYSIS_FRAME_S,
            "event {} moved by {:.1} ms",
            s.event_index,
            moved * 1000.0
        );
    }
    let first = (saved.matches[0].onset_seconds - straight.matches[0].onset_seconds).abs();
    eprintln!(
        "opus: worst onset move {:.1} ms, first {:.1} ms",
        worst * 1000.0,
        first * 1000.0
    );
    assert!(
        first < ANALYSIS_FRAME_S / 2.0,
        "the first onset moved by {:.1} ms",
        first * 1000.0
    );
}
