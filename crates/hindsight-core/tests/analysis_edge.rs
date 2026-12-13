//! US3: edge cases (quickstart scenarios 3.8 and 1.2): silent, too short and unpitched takes are
//! `not_analysable` and kept; an inconsistent score refuses analysis; the audio of a video
//! container is analysed through the default-track rule.
mod analysis_common;
mod support;

use analysis_common::*;
use hindsight_core::*;
use std::path::Path;
use std::process::Command;
use support::performance::{Performance, presets};
use support::*;

/// The take must be kept: complete or analysed, with its media, and still listed.
fn assert_take_kept(engine: &Engine, score: &ScoreId, analysis: &Analysis) {
    let take = engine.take(&analysis.take_id).expect("take kept");
    assert_ne!(take.state, TakeState::Receiving);
    assert!(take.media.is_some(), "the media stays");
    assert!(take.analysis_ids.contains(&analysis.id));
    assert!(
        engine
            .takes(score)
            .unwrap()
            .iter()
            .any(|t| t.id == analysis.take_id)
    );
    assert!(
        std::path::Path::new(&take.media.unwrap().stored_path).is_file(),
        "the stored copy stays"
    );
}

/// `not_analysable` with this reason code, no result, and no failure.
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
    assert!(analysis.started_at.is_some() && analysis.finished_at.is_some());
}

#[test]
fn scenario_3_8_a_silent_take_is_not_analysable_and_kept() {
    let engine = test_engine();
    let (id, _) = import(&engine, "scale_g_major.musicxml");
    // Exact zeros, and noise far below -60 dBFS.
    for (name, perf) in [
        ("silence", presets::silence(5.0)),
        ("hiss", Performance::silent(5.0, 0.00005, 7)),
    ] {
        let analysis = analyse(&engine, &id, &perf, name);
        assert_not_analysable(&analysis, "silent");
        assert_take_kept(&engine, &id, &analysis);
    }
}

#[test]
fn scenario_3_8_a_take_of_0_4_seconds_is_not_analysable_and_kept() {
    let engine = test_engine();
    let (id, score) = import(&engine, "scale_g_major.musicxml");
    let perf = presets::too_short(1).perform(&score);
    assert!((perf.duration_s() - 0.4).abs() < 0.001);
    assert_eq!(perf.truth.notes.len(), 1, "one real note, still too short");
    let analysis = analyse(&engine, &id, &perf, "too-short");
    assert_not_analysable(&analysis, "too_short");
    assert_take_kept(&engine, &id, &analysis);

    // A short silent take is reported as too short (nothing to measure either way): the reason
    // is one of the two documented codes, and the take is kept.
    let both = analyse(
        &engine,
        &id,
        &Performance::silent(0.4, 0.0, 0),
        "short-silence",
    );
    assert_eq!(both.outcome, Some(Outcome::NotAnalysable));
    let code = both.outcome_reason.as_ref().unwrap().code.clone();
    assert!(code == "too_short" || code == "silent", "{code}");
    assert_take_kept(&engine, &id, &both);
}

#[test]
fn a_take_with_no_pitched_notes_is_not_analysable_and_kept() {
    let engine = test_engine();
    let (id, _) = import(&engine, "scale_g_major.musicxml");

    // Loud, long enough, and unpitched: white noise at about -26 dBFS RMS.
    let noise = Performance::silent(6.0, 0.05, 3);
    let analysis = analyse(&engine, &id, &noise, "noise");
    assert_not_analysable(&analysis, "no_pitched_notes");
    assert_take_kept(&engine, &id, &analysis);

    // One steady tone is a single note: fewer than three pitched notes (the committed 2 s tone).
    let take = engine.create_take(&id, None).unwrap();
    engine
        .attach_media(&take.id, &media_fixture("tone.flac"))
        .unwrap();
    let analysis = run_analysis(&engine, &take.id);
    assert_not_analysable(&analysis, "no_pitched_notes");
    assert_take_kept(&engine, &id, &analysis);
}

#[test]
fn a_not_analysable_take_can_be_analysed_again() {
    let engine = test_engine();
    let (id, _) = import(&engine, "scale_g_major.musicxml");
    let take = take_with(&engine, &id, &presets::silence(3.0), "again");
    let a = run_analysis(&engine, &take);
    let b = run_analysis(&engine, &take);
    assert_ne!(a.id, b.id);
    assert_eq!(engine.analyses(&take).unwrap().len(), 2);
    assert_not_analysable(&b, "silent");
}

#[test]
fn scenario_1_2_an_inconsistent_score_refuses_analysis() {
    let engine = test_engine();
    let summary = import_hand(&engine, "bad_measure.musicxml");
    assert!(!summary.consistency.consistent);
    let take = engine.create_take(&summary.id, None).unwrap();
    engine
        .attach_media(&take.id, &media_fixture("tone.flac"))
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
    let engine = test_engine();
    let (id, _) = import(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&id, None).unwrap();
    let done = engine
        .attach_media(&take.id, &media_fixture("video_audio.mp4"))
        .unwrap();
    let media = done.media.unwrap();
    assert!(media.has_video);
    assert_eq!(media.audio_track_count, 1);
    let analysis = run_analysis(&engine, &take.id);
    assert_not_analysable(&analysis, "no_pitched_notes");
    assert_take_kept(&engine, &id, &analysis);
}

/// Mux the performance into an MKV with a grey video track, a decoy audio track first and the
/// performance second, flagged default. Returns false when no `ffmpeg` binary is available.
fn make_video_with_two_tracks(decoy: &Path, performance: &Path, out: &Path, seconds: f64) -> bool {
    let status = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "lavfi", "-i"])
        .arg(format!(
            "color=c=gray:size=64x48:rate=5:duration={seconds:.2}"
        ))
        .arg("-i")
        .arg(decoy)
        .arg("-i")
        .arg(performance)
        .args(["-map", "0:v", "-map", "1:a", "-map", "2:a"])
        .args(["-c:v", "mpeg4", "-c:a", "flac"])
        .args(["-disposition:a:0", "0", "-disposition:a:1", "default"])
        .arg(out)
        .status();
    matches!(status, Ok(s) if s.success())
}

#[test]
fn a_video_with_the_performance_on_its_default_track_is_analysed_from_that_track() {
    let engine = test_engine();
    let (id, score) = import(&engine, "scale_g_major.musicxml");
    let perf = presets::clean(1).perform(&score);
    // The decoy is a different piece, so reading the wrong track would give another outcome.
    let (_, other) = import(&engine, "other_piece.musicxml");
    let decoy = presets::clean(2).perform(&other);

    let dir = tempfile::tempdir().unwrap();
    let perf_wav = perf.to_temp_wav("performance");
    let decoy_wav = decoy.to_temp_wav("decoy");
    let video = dir.path().join("lesson.mkv");
    if !make_video_with_two_tracks(&decoy_wav.path, &perf_wav.path, &video, perf.duration_s()) {
        eprintln!("skipped: no ffmpeg binary to build the video container");
        return;
    }

    let take = engine.create_take(&id, Some("video".into())).unwrap();
    let done = engine.attach_media(&take.id, &video).unwrap();
    let media = done.media.unwrap();
    assert!(media.has_video);
    assert_eq!(media.audio_track_count, 2);
    assert!(media.audio_track.is_default);
    assert_eq!(
        media.audio_track.selection_reason,
        SelectionReason::DefaultDisposition
    );

    let analysis = run_analysis(&engine, &take.id);
    assert_analysed(&analysis, 0.80);
    assert_notes(&perf.truth, &analysis, MIN_MATCHED);
    assert_jumps(&perf.truth, &analysis);
    assert_tuning(&perf.truth, &analysis);
    let r = result_of(&analysis);
    assert!((r.duration_seconds - perf.duration_s()).abs() < 0.1);
}
