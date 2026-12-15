//! The ear-training gate: whether a take's figures may be shown.

use hindsight_core::{Settings, Take, TakeState};

/// Whether a take's figures may be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    /// Nothing about the performance is shown; `prompt_rating` asks for the rating instead.
    Hidden {
        prompt_rating: bool,
    },
    Shown,
}

/// Decides whether the take's figures may be shown.
///
/// `report_returned` is whether the app already holds a report for the take.
pub fn gate(settings: &Settings, take: &Take, report_returned: bool) -> Visibility {
    if report_returned {
        return Visibility::Shown;
    }
    if take.state != TakeState::Analysed {
        return Visibility::Hidden {
            prompt_rating: false,
        };
    }
    if settings.ear_training_enabled && take.rating.is_none() {
        Visibility::Hidden {
            prompt_rating: true,
        }
    } else {
        Visibility::Shown
    }
}
