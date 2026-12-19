//! A take report in three tiles: concert pitch, tempo and accuracy. Reads only the report; the
//! rules and wording are those of FR-034 and FR-035 of the desktop app spec.

use hindsight_core::{Outcome, SectionPassTempo, TakeReport};

use crate::i18n::{ntr, tr};
use crate::present::errors::{ErrorContext, reason_sentence};
use crate::present::gate::Visibility;

/// A take is steady when no section pass drifts by this many percent or more.
pub const STEADY_DRIFT_PERCENT: f64 = 3.0;

/// Fewer notes than this give "not enough notes" instead of a verdict.
pub const MIN_NOTES_FOR_TILE: usize = 8;

/// The concert pitch, in whole Hz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PitchTile {
    pub hz: u32,
    /// "A4 ≈ 436 Hz".
    pub headline: String,
    pub note: String,
    pub n: usize,
}

/// Whether the take rushed or dragged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TempoTile {
    pub word: String,
    pub phrase: String,
    pub n: usize,
    /// False when the take has too few notes for a verdict.
    pub enough: bool,
}

/// How many written notes were played as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccuracyTile {
    pub figure: String,
    pub phrase: String,
    pub n: usize,
    /// False when the take has too few notes for a verdict.
    pub enough: bool,
}

/// What a report that is not `analysed` says instead of the marks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusLine {
    pub outcome: String,
    /// Empty when the engine gave no reason.
    pub reason: String,
}

/// The tiles of one report; `None` where it has nothing to say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Glance {
    pub pitch: Option<PitchTile>,
    pub tempo: Option<TempoTile>,
    pub accuracy: Option<AccuracyTile>,
    pub left_out: Option<String>,
    pub status: Option<StatusLine>,
}

/// The concert pitch for a tuning offset, rounded to the nearest whole Hz.
pub fn concert_pitch_hz(offset_cents: f64) -> u32 {
    (440.0 * (offset_cents / 1200.0).exp2()).round() as u32
}

/// The tiles of `report`; everything is empty while the gate holds the take back.
pub fn glance(report: &TakeReport, visibility: Visibility) -> Glance {
    if matches!(visibility, Visibility::Hidden { .. }) {
        return Glance::default();
    }
    let analysed = report.outcome == Outcome::Analysed;
    Glance {
        pitch: pitch_tile(report),
        tempo: analysed.then(|| tempo_tile(report)).flatten(),
        accuracy: analysed.then(|| accuracy_tile(report)).flatten(),
        left_out: analysed.then(|| left_out(report)).flatten(),
        status: (!analysed).then(|| status_line(report)),
    }
}

fn pitch_tile(report: &TakeReport) -> Option<PitchTile> {
    if report.outcome == Outcome::NotAnalysable {
        return None;
    }
    let hz = concert_pitch_hz(report.tuning_offset_cents.filter(|c| c.is_finite())?);
    Some(PitchTile {
        hz,
        headline: tr("A4 ≈ {hz} Hz").replace("{hz}", &hz.to_string()),
        note: tr("Your concert pitch. The marks are measured against it."),
        n: report.counts.matched,
    })
}

fn tempo_tile(report: &TakeReport) -> Option<TempoTile> {
    let passes = &report.tempo.as_ref()?.section_passes;
    if passes.is_empty() {
        return None;
    }
    let n = report.counts.matched;
    if n < MIN_NOTES_FOR_TILE {
        return Some(TempoTile {
            word: tr("Not enough notes"),
            phrase: tr("Too few notes to judge the tempo."),
            n,
            enough: false,
        });
    }
    let largest = passes
        .iter()
        .filter(|p| p.drift_percent.is_finite())
        .max_by(|a, b| a.drift_percent.abs().total_cmp(&b.drift_percent.abs()));
    let (word, phrase) = match largest {
        Some(p) if p.drift_percent.abs() >= STEADY_DRIFT_PERCENT => {
            let place = place_words(passes, p);
            if p.drift_percent > 0.0 {
                (
                    tr("Rushing"),
                    tr("Speeding up {place}.").replace("{place}", &place),
                )
            } else {
                (
                    tr("Dragging"),
                    tr("Slowing down {place}.").replace("{place}", &place),
                )
            }
        }
        _ => (tr("Steady"), tr("No section sped up or slowed down much.")),
    };
    Some(TempoTile {
        word,
        phrase,
        n,
        enough: true,
    })
}

/// Where a pass sits, in words: "in the second section", "through the piece" for a piece
/// played once as a single section, "in the third pass" for one section played again.
fn place_words(passes: &[SectionPassTempo], pass: &SectionPassTempo) -> String {
    let mut sections: Vec<&str> = Vec::new();
    for p in passes {
        if !sections.contains(&p.section_id.as_str()) {
            sections.push(&p.section_id);
        }
    }
    let repeats = passes
        .iter()
        .filter(|p| p.section_id == pass.section_id)
        .count()
        > 1;
    let section = sections
        .iter()
        .position(|s| *s == pass.section_id)
        .map_or(1, |i| i + 1);
    match (sections.len() > 1, repeats) {
        (false, false) => tr("through the piece"),
        (false, true) => tr("in the {ordinal} pass").replace("{ordinal}", &ordinal(pass.pass)),
        (true, false) => tr("in the {ordinal} section").replace("{ordinal}", &ordinal(section)),
        (true, true) => tr("in the {ordinal} section, {pass} pass")
            .replace("{ordinal}", &ordinal(section))
            .replace("{pass}", &ordinal(pass.pass)),
    }
}

/// The ordinal word of `n`; beyond ten, the number itself.
fn ordinal(n: usize) -> String {
    match n {
        1 => tr("first"),
        2 => tr("second"),
        3 => tr("third"),
        4 => tr("fourth"),
        5 => tr("fifth"),
        6 => tr("sixth"),
        7 => tr("seventh"),
        8 => tr("eighth"),
        9 => tr("ninth"),
        10 => tr("tenth"),
        n => tr("number {n}").replace("{n}", &n.to_string()),
    }
}

fn accuracy_tile(report: &TakeReport) -> Option<AccuracyTile> {
    let counts = &report.counts;
    let written = counts.correct + counts.wrong_pitch + counts.missed;
    if written == 0 {
        return None;
    }
    if written < MIN_NOTES_FOR_TILE {
        return Some(AccuracyTile {
            figure: tr("Not enough notes"),
            phrase: tr("Too few notes to judge accuracy."),
            n: written,
            enough: false,
        });
    }
    let mut departures = [
        (counts.missed, tr("{n} missed")),
        (counts.wrong_pitch, tr("{n} wrong pitch")),
    ];
    departures.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    let mut parts: Vec<String> = departures
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, text)| text.replace("{n}", &n.to_string()))
        .collect();
    if counts.extra > 0 {
        parts.push(tr("plus {n} extra").replace("{n}", &counts.extra.to_string()));
    }
    let mut phrase = tr("notes played as written.");
    if !parts.is_empty() {
        phrase = format!("{phrase} {}.", parts.join(", "));
    }
    Some(AccuracyTile {
        figure: tr("{correct} of {written}")
            .replace("{correct}", &counts.correct.to_string())
            .replace("{written}", &written.to_string()),
        phrase,
        n: written,
        enough: true,
    })
}

fn left_out(report: &TakeReport) -> Option<String> {
    let e = &report.counts.excluded;
    let total = e.simultaneous + e.grace + e.ornament + e.harmonic + e.rhythm_unfitted;
    if total == 0 {
        return None;
    }
    let reasons: Vec<String> = [
        (e.simultaneous, tr("double stops")),
        (e.grace, tr("grace notes")),
        (e.ornament, tr("ornaments")),
        (e.harmonic, tr("harmonics")),
        (e.rhythm_unfitted, tr("rhythm not fitted")),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(_, text)| text)
    .collect();
    Some(
        ntr(
            "{total} note left out: {reasons}",
            "{total} notes left out: {reasons}",
            u32::try_from(total).unwrap_or(u32::MAX),
        )
        .replace("{total}", &total.to_string())
        .replace("{reasons}", &reasons.join(", ")),
    )
}

fn status_line(report: &TakeReport) -> StatusLine {
    let outcome = match report.outcome {
        Outcome::Analysed => tr("Analysed"),
        Outcome::LowConfidence => tr("Low confidence"),
        Outcome::NotAnalysable => tr("Not analysable"),
    };
    let reason = report
        .outcome_reason
        .as_ref()
        .map_or_else(String::new, |r| {
            reason_sentence(&r.code, &r.message, &ErrorContext::default())
        });
    StatusLine { outcome, reason }
}
