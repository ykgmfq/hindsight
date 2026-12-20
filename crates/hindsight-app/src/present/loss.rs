//! What quitting or replacing the loaded score would lose, for the Quit? and Replace Score?
//! dialogs. Nothing is persisted, so every take is at stake.

use hindsight_core::{Analysis, AnalysisState, Engine, Result, Take};

use crate::i18n::{ntr, tr};

/// Counts of what the player would lose by quitting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LossSummary {
    pub takes: usize,
    pub ratings: usize,
    pub reports: usize,
    pub running_or_queued: usize,
    /// A recording that is running, stopped or being saved.
    pub recording: bool,
}

impl LossSummary {
    /// `reports` is the number the session holds: the engine keeps only the latest per take.
    pub fn from_parts(takes: &[Take], analyses: &[Analysis], reports: usize) -> LossSummary {
        LossSummary {
            takes: takes.len(),
            ratings: takes.iter().filter(|t| t.rating.is_some()).count(),
            reports,
            running_or_queued: analyses
                .iter()
                .filter(|a| matches!(a.state, AnalysisState::Queued | AnalysisState::Running))
                .count(),
            recording: false,
        }
    }

    /// The same loss with a recording counted or not.
    pub fn with_recording(self, recording: bool) -> LossSummary {
        LossSummary { recording, ..self }
    }

    /// Scores alone never warn: they are the player's own files.
    pub fn needs_dialog(&self) -> bool {
        self.takes > 0 || self.recording
    }

    /// The dialog text, naming only the counts that are not zero.
    pub fn sentence(&self) -> String {
        let mut out = String::new();
        if self.takes > 0 {
            out = self.counts_sentence();
        }
        if self.recording {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&tr("The recording will be lost."));
        }
        if self.running_or_queued > 0 {
            let n = self.running_or_queued;
            out.push(' ');
            out.push_str(&count(
                n,
                &ntr(
                    "{n} analysis is still running and will stop.",
                    "{n} analyses are still running and will stop.",
                    n as u32,
                ),
            ));
        }
        out
    }

    /// "3 takes, 2 ratings and 4 reports will be lost.", naming only the counts above zero.
    fn counts_sentence(&self) -> String {
        let mut parts = vec![count(
            self.takes,
            &ntr("{n} take", "{n} takes", self.takes as u32),
        )];
        if self.ratings > 0 {
            parts.push(count(
                self.ratings,
                &ntr("{n} rating", "{n} ratings", self.ratings as u32),
            ));
        }
        if self.reports > 0 {
            parts.push(count(
                self.reports,
                &ntr("{n} report", "{n} reports", self.reports as u32),
            ));
        }
        let lost = match parts.as_slice() {
            [a] => a.clone(),
            [a, b] => tr("{a} and {b}").replace("{a}", a).replace("{b}", b),
            [a, b, c] => tr("{a}, {b} and {c}")
                .replace("{a}", a)
                .replace("{b}", b)
                .replace("{c}", c),
            _ => unreachable!("at most three parts"),
        };
        tr("{losses} will be lost.").replace("{losses}", &lost)
    }
}

/// Fills the `{n}` placeholder of a translated template.
fn count(n: usize, template: &str) -> String {
    template.replace("{n}", &n.to_string())
}

/// The Replace Score? dialog's heading.
pub fn replace_heading() -> String {
    tr("Replace Score?")
}

/// The Replace Score? dialog's destructive button.
pub fn replace_button() -> String {
    tr("Replace")
}

/// What quitting or replacing now would lose, read from the loaded score's engine, if any;
/// `reports` is the number the session holds.
pub fn loss_summary(engine: Option<&Engine>, reports: usize) -> Result<LossSummary> {
    let Some(engine) = engine else {
        return Ok(LossSummary::from_parts(&[], &[], 0));
    };
    let mut takes = Vec::new();
    let mut analyses = Vec::new();
    for score in engine.scores()? {
        for take in engine.takes(&score.id)? {
            analyses.extend(engine.analyses(&take.id)?);
            takes.push(take);
        }
    }
    Ok(LossSummary::from_parts(&takes, &analyses, reports))
}
