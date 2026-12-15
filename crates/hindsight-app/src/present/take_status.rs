//! A take's state in plain words, derived from engine values. `Analysis.result` is never read.

use hindsight_core::{
    Analysis, AnalysisState, MediaError, Outcome, Reason, ReportId, Settings, Stage, Take,
    TakeState,
};

use crate::i18n::tr;

/// Where a take is between media copy and a shown report.
#[derive(Debug, Clone, PartialEq)]
pub enum TakeStatus {
    CopyingMedia,
    WaitingForMedia,
    MediaRejected {
        error: MediaError,
        sentence: String,
    },
    ReadyToAnalyse,
    Queued,
    Analysing {
        stage: Stage,
        fraction: f64,
    },
    AnalysisFailed {
        reason: Reason,
        earlier_report: Option<ReportId>,
    },
    /// The outcome is held back while ear training waits for a rating.
    AwaitingRating,
    Analysed,
    LowConfidence {
        reason: Reason,
    },
    NotAnalysable {
        reason: Reason,
    },
}

impl TakeStatus {
    /// The status as a short translated phrase.
    pub fn words(&self) -> String {
        match self {
            TakeStatus::CopyingMedia => tr("Copying recording…"),
            TakeStatus::WaitingForMedia => tr("Waiting for recording"),
            TakeStatus::MediaRejected { .. } => tr("Recording not usable"),
            TakeStatus::ReadyToAnalyse => tr("Ready to analyse"),
            TakeStatus::Queued => tr("Queued"),
            TakeStatus::Analysing { stage, .. } => {
                tr("Analysing — {stage}").replace("{stage}", &stage_words(*stage))
            }
            TakeStatus::AnalysisFailed { .. } => tr("Analysis failed"),
            TakeStatus::AwaitingRating => {
                tr("Analysis finished — rate this take to see the report")
            }
            TakeStatus::Analysed => tr("Analysed"),
            TakeStatus::LowConfidence { .. } => tr("Low confidence"),
            TakeStatus::NotAnalysable { .. } => tr("Not analysable"),
        }
    }

    /// Progress of a running analysis, 0 to 1.
    pub fn fraction(&self) -> Option<f64> {
        match self {
            TakeStatus::Analysing { fraction, .. } => Some(*fraction),
            _ => None,
        }
    }
}

/// The translated phrase for an analysis stage.
pub fn stage_words(stage: Stage) -> String {
    match stage {
        Stage::Queued | Stage::Decoding => tr("Decoding audio"),
        Stage::Pitch => tr("Tracking pitch"),
        Stage::Onsets => tr("Finding note starts"),
        Stage::Aligning => tr("Aligning to the score"),
        Stage::Reporting | Stage::Done => tr("Building the report"),
    }
}

/// A take carries no file name before its media is complete, so these sentences name none.
pub fn media_error_sentence(error: MediaError) -> String {
    match error {
        MediaError::Interrupted => tr("Reading the recording stopped part-way. Try again."),
        MediaError::SourceChanged => tr(
            "The recording changed while it was being copied. If it is still being written, try again when it is finished.",
        ),
        MediaError::UndecodableMedia => tr("The recording could not be decoded as audio or video."),
        MediaError::NoAudioTrack => tr("The recording contains video but no audio track."),
        MediaError::TooLarge => tr("The recording is larger than the size limit."),
        MediaError::TooLong => tr("The recording is longer than the length limit."),
    }
}

/// `earlier_report` is the take's previous report, which a failed re-analysis keeps in view.
pub fn take_status(
    take: &Take,
    latest_analysis: Option<&Analysis>,
    settings: &Settings,
    earlier_report: Option<&ReportId>,
) -> TakeStatus {
    if take.media_in_progress {
        return TakeStatus::CopyingMedia;
    }
    if take.state == TakeState::Receiving {
        return match take.last_media_error {
            Some(error) => TakeStatus::MediaRejected {
                error,
                sentence: media_error_sentence(error),
            },
            None => TakeStatus::WaitingForMedia,
        };
    }
    let Some(analysis) = latest_analysis else {
        return TakeStatus::ReadyToAnalyse;
    };
    match analysis.state {
        AnalysisState::Queued => TakeStatus::Queued,
        AnalysisState::Running => TakeStatus::Analysing {
            stage: analysis.progress.stage,
            fraction: analysis.progress.fraction,
        },
        AnalysisState::Failed => TakeStatus::AnalysisFailed {
            reason: analysis.error.clone().unwrap_or_else(no_reason),
            earlier_report: earlier_report.cloned(),
        },
        AnalysisState::Succeeded => {
            if settings.ear_training_enabled && take.rating.is_none() {
                return TakeStatus::AwaitingRating;
            }
            let reason = || analysis.outcome_reason.clone().unwrap_or_else(no_reason);
            match analysis.outcome {
                Some(Outcome::LowConfidence) => TakeStatus::LowConfidence { reason: reason() },
                Some(Outcome::NotAnalysable) => TakeStatus::NotAnalysable { reason: reason() },
                _ => TakeStatus::Analysed,
            }
        }
    }
}

/// Stands in for a reason the engine did not give.
fn no_reason() -> Reason {
    Reason {
        code: String::new(),
        message: String::new(),
    }
}
