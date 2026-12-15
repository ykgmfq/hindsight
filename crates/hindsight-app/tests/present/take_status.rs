//! `present::take_status`: the status a take shows for each combination of states.

use hindsight_app::present::take_status::{
    TakeStatus, media_error_sentence, stage_words, take_status,
};
use hindsight_core::{
    Analysis, AnalysisState, MediaError, Outcome, Progress, Rating, Reason, ReferenceVersion,
    ReportId, ReviewStatus, SelfRating, Settings, Stage, Take, TakeState, Timestamp, Versions,
};

/// An unrated take in `state`.
fn take(state: TakeState) -> Take {
    Take {
        id: "tak_00000000000000000000000000000001".parse().unwrap(),
        score_id: "scr_00000000000000000000000000000001".parse().unwrap(),
        label: None,
        state,
        created_at: Timestamp::now(),
        completed_at: None,
        media_in_progress: false,
        last_media_error: None,
        media: None,
        rating: None,
        analysis_ids: Vec::new(),
    }
}

/// The take with a rating.
fn rated(mut t: Take) -> Take {
    t.rating = Some(SelfRating {
        value: Rating::Average,
        rated_at: Timestamp::now(),
        locked: false,
    });
    t
}

/// An analysis in `state` with fixed values for the rest.
fn analysis(state: AnalysisState) -> Analysis {
    Analysis {
        id: "ana_00000000000000000000000000000001".parse().unwrap(),
        take_id: "tak_00000000000000000000000000000001".parse().unwrap(),
        score_id: "scr_00000000000000000000000000000001".parse().unwrap(),
        state,
        progress: Progress {
            stage: Stage::Queued,
            fraction: 0.0,
        },
        versions: Versions {
            analysis_version: "1".into(),
            reference: ReferenceVersion {
                id: "r".into(),
                version: 1,
            },
            decoder: "d".into(),
        },
        score_review_status: ReviewStatus::Unreviewed,
        outcome: None,
        outcome_reason: None,
        error: None,
        queued_at: Timestamp::now(),
        started_at: None,
        finished_at: None,
        result: None,
        result_digest: None,
    }
}

/// An engine reason with the given code and message.
fn reason(code: &str, message: &str) -> Reason {
    Reason {
        code: code.into(),
        message: message.into(),
    }
}

/// A succeeded analysis with `outcome` and its reason.
fn succeeded(outcome: Outcome, why: Option<Reason>) -> Analysis {
    let mut a = analysis(AnalysisState::Succeeded);
    a.outcome = Some(outcome);
    a.outcome_reason = why;
    a
}

const OFF: Settings = Settings {
    ear_training_enabled: false,
};
const ON: Settings = Settings {
    ear_training_enabled: true,
};

/// The status with ear training off and no earlier report.
fn status(t: &Take, a: Option<&Analysis>) -> TakeStatus {
    take_status(t, a, &OFF, None)
}

#[test]
fn copying_media_comes_first() {
    let mut t = take(TakeState::Receiving);
    t.media_in_progress = true;
    t.last_media_error = Some(MediaError::Interrupted);
    let s = status(&t, None);
    assert_eq!(s, TakeStatus::CopyingMedia);
    assert_eq!(s.words(), "Copying recording…");
}

#[test]
fn receiving_with_a_media_error_is_not_usable() {
    let mut t = take(TakeState::Receiving);
    t.last_media_error = Some(MediaError::UndecodableMedia);
    let s = status(&t, None);
    assert_eq!(
        s,
        TakeStatus::MediaRejected {
            error: MediaError::UndecodableMedia,
            sentence: media_error_sentence(MediaError::UndecodableMedia),
        }
    );
    assert_eq!(s.words(), "Recording not usable");
}

#[test]
fn every_media_error_has_its_own_sentence() {
    let all = [
        MediaError::Interrupted,
        MediaError::SourceChanged,
        MediaError::UndecodableMedia,
        MediaError::NoAudioTrack,
        MediaError::TooLarge,
        MediaError::TooLong,
    ];
    let sentences: Vec<String> = all.into_iter().map(media_error_sentence).collect();
    for (i, a) in sentences.iter().enumerate() {
        assert!(!a.is_empty());
        for b in &sentences[i + 1..] {
            assert_ne!(a, b);
        }
    }
}

#[test]
fn receiving_without_error_waits_for_the_recording() {
    let s = status(&take(TakeState::Receiving), None);
    assert_eq!(s, TakeStatus::WaitingForMedia);
    assert_eq!(s.words(), "Waiting for recording");
}

#[test]
fn complete_without_analysis_is_ready() {
    let s = status(&take(TakeState::Complete), None);
    assert_eq!(s, TakeStatus::ReadyToAnalyse);
    assert_eq!(s.words(), "Ready to analyse");
}

#[test]
fn queued_analysis() {
    let s = status(
        &take(TakeState::Complete),
        Some(&analysis(AnalysisState::Queued)),
    );
    assert_eq!(s, TakeStatus::Queued);
    assert_eq!(s.words(), "Queued");
    assert_eq!(s.fraction(), None);
}

#[test]
fn running_analysis_carries_stage_and_fraction() {
    let mut a = analysis(AnalysisState::Running);
    a.progress = Progress {
        stage: Stage::Aligning,
        fraction: 0.62,
    };
    let s = status(&take(TakeState::Complete), Some(&a));
    assert_eq!(
        s,
        TakeStatus::Analysing {
            stage: Stage::Aligning,
            fraction: 0.62
        }
    );
    assert_eq!(s.words(), "Analysing — Aligning to the score");
    assert_eq!(s.fraction(), Some(0.62));
}

#[test]
fn stage_words_name_each_stage() {
    assert_eq!(stage_words(Stage::Decoding), "Decoding audio");
    assert_eq!(stage_words(Stage::Pitch), "Tracking pitch");
    assert_eq!(stage_words(Stage::Onsets), "Finding note starts");
    assert_eq!(stage_words(Stage::Aligning), "Aligning to the score");
    assert_eq!(stage_words(Stage::Reporting), "Building the report");
}

#[test]
fn failed_analysis_keeps_the_reason_and_any_earlier_report() {
    let mut a = analysis(AnalysisState::Failed);
    a.error = Some(reason("stored_copy_changed", "gone"));
    let t = take(TakeState::Analysed);

    let none = take_status(&t, Some(&a), &OFF, None);
    assert_eq!(
        none,
        TakeStatus::AnalysisFailed {
            reason: reason("stored_copy_changed", "gone"),
            earlier_report: None
        }
    );
    assert_eq!(none.words(), "Analysis failed");

    let earlier: ReportId = "rep_00000000000000000000000000000001".parse().unwrap();
    let kept = take_status(&t, Some(&a), &OFF, Some(&earlier));
    assert_eq!(
        kept,
        TakeStatus::AnalysisFailed {
            reason: reason("stored_copy_changed", "gone"),
            earlier_report: Some(earlier)
        }
    );
}

#[test]
fn the_earlier_report_is_only_attached_to_a_failure() {
    let earlier: ReportId = "rep_00000000000000000000000000000001".parse().unwrap();
    let s = take_status(
        &take(TakeState::Analysed),
        Some(&succeeded(Outcome::Analysed, None)),
        &OFF,
        Some(&earlier),
    );
    assert_eq!(s, TakeStatus::Analysed);
}

#[test]
fn succeeded_outcomes() {
    let t = take(TakeState::Analysed);

    let s = status(&t, Some(&succeeded(Outcome::Analysed, None)));
    assert_eq!(s, TakeStatus::Analysed);
    assert_eq!(s.words(), "Analysed");

    let why = reason("low_alignment", "too far from the score");
    let s = status(
        &t,
        Some(&succeeded(Outcome::LowConfidence, Some(why.clone()))),
    );
    assert_eq!(s, TakeStatus::LowConfidence { reason: why });
    assert_eq!(s.words(), "Low confidence");

    let why = reason("silent", "the take is silent");
    let s = status(
        &t,
        Some(&succeeded(Outcome::NotAnalysable, Some(why.clone()))),
    );
    assert_eq!(s, TakeStatus::NotAnalysable { reason: why });
    assert_eq!(s.words(), "Not analysable");
}

#[test]
fn ear_training_with_a_rating_shows_the_outcome() {
    let t = rated(take(TakeState::Analysed));
    let s = take_status(&t, Some(&succeeded(Outcome::Analysed, None)), &ON, None);
    assert_eq!(s, TakeStatus::Analysed);
}

#[test]
fn ear_training_off_ignores_a_missing_rating() {
    let s = take_status(
        &take(TakeState::Analysed),
        Some(&succeeded(Outcome::Analysed, None)),
        &OFF,
        None,
    );
    assert_eq!(s, TakeStatus::Analysed);
}

#[test]
fn awaiting_rating_holds_every_outcome_back() {
    let t = take(TakeState::Analysed);
    let held = [
        succeeded(Outcome::Analysed, None),
        succeeded(Outcome::LowConfidence, Some(reason("low_alignment", "x"))),
        succeeded(Outcome::NotAnalysable, Some(reason("silent", "y"))),
    ];
    for a in &held {
        let s = take_status(&t, Some(a), &ON, None);
        assert_eq!(s, TakeStatus::AwaitingRating);
        assert_eq!(
            s.words(),
            "Analysis finished — rate this take to see the report"
        );
        assert_eq!(s.fraction(), None);
    }
}

#[test]
fn awaiting_rating_applies_only_once_the_analysis_succeeded() {
    let t = take(TakeState::Complete);
    assert_eq!(
        take_status(&t, Some(&analysis(AnalysisState::Queued)), &ON, None),
        TakeStatus::Queued
    );
    assert_eq!(take_status(&t, None, &ON, None), TakeStatus::ReadyToAnalyse);
}
