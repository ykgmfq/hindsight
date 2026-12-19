//! `present::loss`: the counts and the sentence of the Quit? and Replace Score? dialogs.

use hindsight_app::present::loss::{LossSummary, loss_summary, replace_button, replace_heading};
use hindsight_core::{
    Analysis, AnalysisState, Progress, Rating, ReferenceVersion, ReviewStatus, SelfRating, Stage,
    Take, TakeState, Timestamp, Versions,
};

/// An analysed take, rated or not.
fn take(n: u32, rated: bool) -> Take {
    Take {
        id: format!("tak_{n:032x}").parse().unwrap(),
        score_id: "scr_00000000000000000000000000000001".parse().unwrap(),
        label: None,
        state: TakeState::Analysed,
        created_at: Timestamp::now(),
        completed_at: None,
        media_in_progress: false,
        last_media_error: None,
        media: None,
        rating: rated.then(|| SelfRating {
            value: Rating::Poor,
            rated_at: Timestamp::now(),
            locked: true,
        }),
        analysis_ids: Vec::new(),
    }
}

/// An analysis in `state` with fixed values for the rest.
fn analysis(n: u32, state: AnalysisState) -> Analysis {
    Analysis {
        id: format!("ana_{n:032x}").parse().unwrap(),
        take_id: format!("tak_{n:032x}").parse().unwrap(),
        score_id: "scr_00000000000000000000000000000001".parse().unwrap(),
        state,
        progress: Progress {
            stage: Stage::Pitch,
            fraction: 0.5,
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

/// A loss summary with the given counts.
fn summary(takes: usize, ratings: usize, reports: usize, running: usize) -> LossSummary {
    LossSummary {
        takes,
        ratings,
        reports,
        running_or_queued: running,
    }
}

#[test]
fn counts_takes_ratings_reports_and_unfinished_analyses() {
    let takes = [take(1, true), take(2, true), take(3, false)];
    let analyses = [
        analysis(1, AnalysisState::Succeeded),
        analysis(2, AnalysisState::Running),
        analysis(3, AnalysisState::Queued),
        analysis(4, AnalysisState::Failed),
    ];
    assert_eq!(
        LossSummary::from_parts(&takes, &analyses, 4),
        summary(3, 2, 4, 2)
    );
}

#[test]
fn the_dialog_is_needed_only_when_takes_exist() {
    assert!(!summary(0, 0, 0, 0).needs_dialog());
    assert!(summary(1, 0, 0, 0).needs_dialog());
}

#[test]
fn the_full_sentence_with_a_running_analysis() {
    assert_eq!(
        summary(3, 2, 4, 1).sentence(),
        "3 takes, 2 ratings and 4 reports will be lost. 1 analysis is still running and will stop."
    );
}

#[test]
fn plurals_follow_the_counts() {
    assert_eq!(
        summary(1, 1, 1, 2).sentence(),
        "1 take, 1 rating and 1 report will be lost. 2 analyses are still running and will stop."
    );
}

#[test]
fn zero_ratings_and_reports_are_left_out() {
    assert_eq!(summary(1, 0, 0, 0).sentence(), "1 take will be lost.");
    assert_eq!(
        summary(2, 0, 1, 0).sentence(),
        "2 takes and 1 report will be lost."
    );
}

#[test]
fn replace_score_shares_the_quit_sentence() {
    let loss = summary(3, 2, 4, 1);
    assert_eq!(replace_heading(), "Replace Score?");
    assert_eq!(replace_button(), "Replace");
    assert_eq!(
        loss.sentence(),
        "3 takes, 2 ratings and 4 reports will be lost. 1 analysis is still running and will stop."
    );
}

#[test]
fn nothing_is_lost_without_a_loaded_score() {
    let loss = loss_summary(None, 5).unwrap();
    assert_eq!(loss, summary(0, 0, 0, 0));
    assert!(!loss.needs_dialog());
}
