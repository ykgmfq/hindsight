//! `present::gate` over every combination of setting, take state and rating.

use hindsight_app::present::gate::{Visibility, gate};
use hindsight_core::{Rating, ScoreId, SelfRating, Settings, Take, TakeId, TakeState, Timestamp};

/// A take in `state`, rated or not.
fn take(state: TakeState, rated: bool) -> Take {
    Take {
        id: "tak_00000000000000000000000000000001"
            .parse::<TakeId>()
            .unwrap(),
        score_id: "scr_00000000000000000000000000000001"
            .parse::<ScoreId>()
            .unwrap(),
        label: None,
        state,
        created_at: Timestamp::now(),
        completed_at: None,
        media_in_progress: false,
        last_media_error: None,
        media: None,
        rating: rated.then(|| SelfRating {
            value: Rating::Average,
            rated_at: Timestamp::now(),
            locked: false,
        }),
        analysis_ids: Vec::new(),
    }
}

/// Settings with ear training on or off.
fn settings(ear_training_enabled: bool) -> Settings {
    Settings {
        ear_training_enabled,
    }
}

#[test]
fn ear_training_off_shows_once_analysed() {
    let s = settings(false);
    assert_eq!(
        gate(&s, &take(TakeState::Analysed, false), false),
        Visibility::Shown
    );
}

#[test]
fn ear_training_on_unrated_prompts_for_a_rating() {
    let s = settings(true);
    assert_eq!(
        gate(&s, &take(TakeState::Analysed, false), false),
        Visibility::Hidden {
            prompt_rating: true
        }
    );
}

#[test]
fn ear_training_on_rated_shows() {
    let s = settings(true);
    assert_eq!(
        gate(&s, &take(TakeState::Analysed, true), false),
        Visibility::Shown
    );
}

#[test]
fn a_returned_report_shows_regardless_of_the_setting() {
    for on in [false, true] {
        assert_eq!(
            gate(&settings(on), &take(TakeState::Analysed, false), true),
            Visibility::Shown
        );
    }
}

#[test]
fn before_a_successful_analysis_hidden_without_a_prompt() {
    for on in [false, true] {
        for state in [TakeState::Receiving, TakeState::Complete] {
            for rated in [false, true] {
                assert_eq!(
                    gate(&settings(on), &take(state, rated), false),
                    Visibility::Hidden {
                        prompt_rating: false
                    },
                    "ear training {on}, {state:?}, rated {rated}"
                );
            }
        }
    }
}
