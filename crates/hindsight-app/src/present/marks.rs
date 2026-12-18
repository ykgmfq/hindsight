//! Turns a take report into deviation marks for the notation renderer.
//!
//! Pure: the result depends on the arguments only, and only the report is read, never the
//! analysis result, so the ear-training gate holds.

use std::collections::HashMap;

use hindsight_core::{JumpKind, MatchStatus, Notation, Outcome, ReportNote, TakeReport};
use hindsight_notation::{AboveShape, BelowShape, HeadShape, JumpEnd, Mark, Role, Tier};

use crate::i18n::tr;
use crate::present::onset::{Direction, note_fraction};

/// Lower bounds of tiers 2, 3 and 4 in cents.
pub const CENTS_TIER_CUTS: [f64; 3] = [5.0, 15.0, 30.0];

/// Which occurrence of a repeated note carries the marks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OccurrenceChoice {
    /// The last pass, and in it the last attempt, of each note.
    #[default]
    Latest,
    /// Notes played in this section pass (1-based), their last attempt.
    Pass(usize),
    /// Notes played in this attempt (1-based), their last pass.
    Attempt(usize),
}

/// The tier of `value`'s magnitude against the cents `cuts`, or `None` when it is out of range.
fn tier(value: f64, cuts: &[f64; 3]) -> Option<Tier> {
    let below = cuts.iter().filter(|cut| value.abs() >= **cut).count();
    Tier::new(u8::try_from(below + 1).ok()?)
}

/// The chosen occurrence of each note id, as indices into `notes`, in report order.
fn chosen(notes: &[ReportNote], occurrence: OccurrenceChoice) -> Vec<usize> {
    let mut best: HashMap<&str, usize> = HashMap::new();
    for (i, n) in notes.iter().enumerate() {
        let eligible = match occurrence {
            OccurrenceChoice::Latest => true,
            OccurrenceChoice::Pass(p) => n.pass == p,
            OccurrenceChoice::Attempt(a) => n.attempt == a,
        };
        if !eligible {
            continue;
        }
        let rank = |n: &ReportNote| match occurrence {
            OccurrenceChoice::Pass(_) => (n.attempt, 0),
            OccurrenceChoice::Attempt(_) => (n.pass, 0),
            OccurrenceChoice::Latest => (n.pass, n.attempt),
        };
        let slot = best.entry(n.note_id.as_str()).or_insert(i);
        if rank(n) >= rank(&notes[*slot]) {
            *slot = i;
        }
    }
    let mut indices: Vec<usize> = best.into_values().collect();
    indices.sort_unstable();
    indices
}

/// Pitch and timing marks of one played note.
fn note_marks(note: &ReportNote, out: &mut Vec<Mark>) {
    let id = &note.note_id;
    match (note.status, note.deviation_cents) {
        (MatchStatus::WrongPitch, _) => out.push(Mark::Head {
            note_id: id.clone(),
            shape: HeadShape::Ring,
            role: Role::Attention,
        }),
        (MatchStatus::Correct, Some(cents)) => {
            if let Some(tier) = tier(cents, &CENTS_TIER_CUTS) {
                let (shape, role) = if cents >= 0.0 {
                    (AboveShape::TriangleUp, Role::Sharp)
                } else {
                    (AboveShape::TriangleDown, Role::Flat)
                };
                out.push(Mark::Above {
                    note_id: id.clone(),
                    shape,
                    tier,
                    role,
                });
            }
        }
        (MatchStatus::Correct, None) => {}
    }
    // The size comes from the same figure as the details text, so a mark and its words agree.
    if let Some(beats) = note.onset_deviation_beats {
        let figure = note_fraction(beats);
        let (shape, role) = match figure.direction {
            Direction::Late => (BelowShape::ChevronRight, Role::Late),
            Direction::Early => (BelowShape::ChevronLeft, Role::Early),
        };
        out.push(Mark::Below {
            note_id: id.clone(),
            shape,
            tier: figure.tier,
            role,
        });
    }
}

/// Marks for the notes the player skipped in the chosen occurrence.
fn missed_marks(report: &TakeReport, occurrence: OccurrenceChoice, out: &mut Vec<Mark>) {
    let mut latest: HashMap<&str, usize> = HashMap::new();
    for m in &report.missed {
        let slot = latest.entry(m.note_id.as_str()).or_insert(m.pass);
        *slot = (*slot).max(m.pass);
    }
    let played = |id: &str| {
        report
            .notes
            .iter()
            .filter(|n| n.note_id == id)
            .collect::<Vec<_>>()
    };
    for m in &report.missed {
        let show = match occurrence {
            OccurrenceChoice::Pass(p) => m.pass == p,
            OccurrenceChoice::Latest => {
                latest.get(m.note_id.as_str()) == Some(&m.pass)
                    && played(&m.note_id).iter().all(|n| n.pass <= m.pass)
            }
            OccurrenceChoice::Attempt(a) => {
                latest.get(m.note_id.as_str()) == Some(&m.pass)
                    && played(&m.note_id).iter().all(|n| n.attempt != a)
            }
        };
        if show {
            out.push(Mark::Head {
                note_id: m.note_id.clone(),
                shape: HeadShape::DashedRing,
                role: Role::Attention,
            });
        }
    }
}

/// Marks for restarts and skips; a jump whose end cannot be placed in the notation is left out.
fn jump_marks(report: &TakeReport, notation: &Notation, out: &mut Vec<Mark>) {
    let measure = |number: &str| {
        notation
            .measures
            .iter()
            .find(|m| m.number == number)
            .map(|m| JumpEnd::Measure(m.index))
    };
    let end = |note: &Option<String>, number: &str| match note {
        Some(id) => Some(JumpEnd::Note(id.clone())),
        None => measure(number),
    };
    for j in &report.jumps {
        let (Some(from), Some(to)) = (
            end(&j.from_note_id, &j.from_measure_number),
            end(&j.to_note_id, &j.to_measure_number),
        ) else {
            continue;
        };
        let template = match j.kind {
            JumpKind::Restart => tr("Restart to m. {to}"),
            JumpKind::SkipForward => tr("Skip to m. {to}"),
        };
        out.push(Mark::Jump {
            from,
            to,
            label: template.replace("{to}", &j.to_measure_number),
            role: Role::Ink,
        });
    }
}

/// The marks for `report`.
///
/// `notation` maps a jump's measure numbers to measure indices when the jump names no note.
/// A report without notes (low confidence) gives none.
pub fn marks(report: &TakeReport, notation: &Notation, occurrence: OccurrenceChoice) -> Vec<Mark> {
    let mut out = Vec::new();
    if report.outcome != Outcome::Analysed || report.notes.is_empty() {
        return out;
    }
    for i in chosen(&report.notes, occurrence) {
        note_marks(&report.notes[i], &mut out);
    }
    missed_marks(report, occurrence, &mut out);
    for e in &report.extra {
        out.push(Mark::After {
            note_id: e.after_note_id.clone(),
            role: Role::Attention,
        });
    }
    jump_marks(report, notation, &mut out);
    out
}
