//! The words of the recording bar and page. They hold nothing derived from the audio: the elapsed
//! time is the app's own wall clock (FR-003).

use crate::i18n::tr;
use crate::present::errors::duration_limit;

/// What the bar or page says the recording is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordingPhase {
    Recording,
    Saving,
    /// Stopped by the player, or by a lost input, and not yet saved.
    Stopped,
    LimitReached,
}

/// Whole seconds as `m:ss`; minutes keep counting past an hour.
pub fn elapsed_text(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The limit as it is stated once while recording: "up to 30 minutes".
pub fn limit_text(limit_seconds: u32) -> String {
    tr("up to {limit}").replace("{limit}", &duration_limit(limit_seconds))
}

/// The one word on the bar and page.
pub fn bar_word(phase: RecordingPhase) -> String {
    match phase {
        RecordingPhase::Recording => tr("Recording"),
        RecordingPhase::Saving => tr("Saving"),
        RecordingPhase::Stopped | RecordingPhase::LimitReached => tr("Stopped"),
    }
}

/// The label of the Stop button.
pub fn stop_label() -> String {
    tr("Stop")
}

/// The label of the Discard button.
pub fn discard_label() -> String {
    tr("Discard")
}

/// The state in a sentence, for the accessible description and the limit message.
pub fn state_sentence(phase: RecordingPhase, limit_seconds: u32) -> String {
    match phase {
        RecordingPhase::Recording => {
            tr("Recording, {limit}.").replace("{limit}", &limit_text(limit_seconds))
        }
        RecordingPhase::Saving => tr("Saving the recording."),
        RecordingPhase::Stopped => tr("The recording has stopped and is waiting to be saved."),
        RecordingPhase::LimitReached => {
            tr("The recording reached its limit of {limit} and stopped.")
                .replace("{limit}", &duration_limit(limit_seconds))
        }
    }
}

/// Announced to screen readers when the recording starts.
pub fn announcement_started() -> String {
    tr("Recording started")
}

/// Announced to screen readers when the recording stops.
pub fn announcement_stopped() -> String {
    tr("Recording stopped")
}

/// The file name the save chooser offers: the score's title and the time, as an Opus file. Characters
/// a file name cannot hold are replaced.
pub fn suggested_file_name(title: &str, stamp: &str) -> String {
    let clean = |text: &str| -> String {
        text.chars()
            .map(|c| {
                if c == '/' || c == '\\' || c.is_control() {
                    '-'
                } else {
                    c
                }
            })
            .collect::<String>()
            .trim()
            .to_string()
    };
    let title = clean(title);
    let stamp = clean(stamp);
    match (title.is_empty(), stamp.is_empty()) {
        (true, _) => format!("{}.opus", tr("Recording {time}").replace("{time}", &stamp)),
        (false, true) => format!("{title}.opus"),
        (false, false) => format!("{title} {stamp}.opus"),
    }
}
