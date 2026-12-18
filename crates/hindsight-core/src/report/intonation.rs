//! Per-note intonation (ADR 0006, FR-013), with the tuning offset removed.
//!
//! The deviation is left out (`None`) for `wrong_pitch` notes, which are kept for rhythm only.
//! `onset_deviation_ms` is filled in later by [`super::rhythm`].

use super::reference::reference_cents;
use crate::analysis::align::{Alignment, Assignment};
use crate::analysis::segment::Segment;
use crate::score::model::{ScoreNote, ScoreStructure};
use crate::types::{Match, MatchStatus};
use std::collections::HashMap;

/// A matched note with what rhythm and grouping need besides its [`Match`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MeasuredNote {
    /// Index of the performed note (the position in the segment list).
    pub note_index: usize,
    /// Contiguous stretch between jumps.
    pub run: usize,
    /// Quarter notes from the start of the unfolded piece.
    pub beat: f64,
    /// Section of the score event.
    pub section_id: String,
    /// 1-based pass through that section.
    pub section_pass: usize,
    /// The contract record.
    pub m: Match,
}

/// Build the matches of an alignment, in performed order.
///
/// The deviation of a correct match is `measured - offset - reference`, with the offset the
/// alignment ran with. A note is `after_shift` when its position (derived from the score's
/// string and fingering markings) differs from the last known position in the same run; a note
/// without a position is never `after_shift`.
pub(crate) fn build(
    score: &ScoreStructure,
    notes: &[Segment],
    alignment: &Alignment,
) -> Vec<MeasuredNote> {
    let by_id: HashMap<&str, &ScoreNote> = score.notes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut out = Vec::new();
    let mut last_position: Option<(usize, String)> = None; // (run, position)

    for (j, assignment) in alignment.assignments.iter().enumerate() {
        let Assignment::Matched {
            event,
            deviation_cents,
            status,
            run,
        } = *assignment
        else {
            continue;
        };
        let Some(ev) = score.unfolded.events.get(event) else {
            continue;
        };
        let Some(note) = ev
            .note_ids
            .first()
            .and_then(|id| by_id.get(id.as_str()).copied())
        else {
            continue;
        };

        let mut after_shift = false;
        if let Some(position) = &note.position {
            if let Some((r, p)) = &last_position {
                after_shift = *r == run && p != position;
            }
            last_position = Some((run, position.clone()));
        }

        let reference = reference_cents(&note.pitch);
        out.push(MeasuredNote {
            note_index: j,
            run,
            beat: ev.beat.to_f64(),
            section_id: ev.section_pass.section_id.clone(),
            section_pass: ev.section_pass.pass,
            m: Match {
                event_index: event,
                note_id: note.id.clone(),
                onset_seconds: notes[j].onset,
                offset_seconds: notes[j].offset,
                measured_cents: notes[j].cents,
                reference_cents: reference,
                deviation_cents: (status == MatchStatus::Correct).then_some(deviation_cents),
                onset_deviation_ms: None,
                onset_deviation_beats: None,
                status,
                after_shift,
            },
        });
    }
    out
}

/// Withhold every deviation (a `low_confidence` result, FR-011a).
pub(crate) fn withhold_deviations(measured: &mut [MeasuredNote]) {
    for n in measured {
        n.m.deviation_cents = None;
        n.m.onset_deviation_ms = None;
        n.m.onset_deviation_beats = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::align::{align, events_from_score};
    use crate::types::{DeclaredProvenance, ImportScore};
    use std::path::PathBuf;

    /// The G-major scale fixture, imported.
    fn scale() -> ScoreStructure {
        let mut req = ImportScore::new(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/scores/scale_g_major.musicxml"),
        );
        req.detect_sidecar = false;
        req.provenance = Some(DeclaredProvenance::HandAuthored);
        crate::score::import(&req).expect("import").structure
    }

    /// Perform every event of the score `deviations[k]` cents off its reference, `offset` on top.
    fn perform(
        score: &ScoreStructure,
        offset: f64,
        deviation: impl Fn(usize) -> f64,
    ) -> Vec<Segment> {
        let events = events_from_score(score);
        events
            .iter()
            .enumerate()
            .map(|(k, e)| Segment {
                onset: 1.0 + 0.5 * k as f64,
                offset: 1.0 + 0.5 * k as f64 + 0.4,
                cents: e.reference_cents + offset + deviation(k),
                voiced_share: 1.0,
            })
            .collect()
    }

    #[test]
    fn deviations_are_measured_against_the_melodic_reference_after_the_offset() {
        let score = scale();
        let events = events_from_score(&score);
        let truth = |k: usize| [0.0, -18.0, 7.0, 25.0, -4.0][k % 5];
        let notes = perform(&score, -35.0, truth);
        let a = align(&notes, &events, -35.0);
        let measured = build(&score, &notes, &a);
        assert_eq!(measured.len(), notes.len());
        for (k, m) in measured.iter().enumerate() {
            assert_eq!(m.m.event_index, k);
            assert_eq!(m.m.status, MatchStatus::Correct);
            let dev = m.m.deviation_cents.expect("measured");
            assert!((dev - truth(k)).abs() < 1e-9, "note {k}: {dev}");
            // Measured pitch is absolute cents with the offset still in it.
            assert!((m.m.measured_cents - (m.m.reference_cents - 35.0 + truth(k))).abs() < 1e-9);
            assert_eq!(m.m.onset_deviation_ms, None);
        }
        // The reference is the melodic one: F#3 sits 3 fifths-steps above equal temperament.
        let fsharp = score
            .notes
            .iter()
            .find(|n| n.pitch.name == "F#3")
            .expect("F#3");
        let m = measured
            .iter()
            .find(|m| m.m.note_id == fsharp.id)
            .expect("matched");
        assert!((m.m.reference_cents - (5400.0 + 1.955 * 3.0)).abs() < 1e-9);
    }

    #[test]
    fn wrong_pitch_notes_have_no_deviation() {
        let score = scale();
        let events = events_from_score(&score);
        let mut notes = perform(&score, 0.0, |_| 0.0);
        notes[9].cents += 200.0;
        let a = align(&notes, &events, 0.0);
        let measured = build(&score, &notes, &a);
        let m = &measured[9].m;
        assert_eq!(m.status, MatchStatus::WrongPitch);
        assert_eq!(m.deviation_cents, None);
        assert!(
            measured
                .iter()
                .filter(|x| x.m.deviation_cents.is_some())
                .count()
                == notes.len() - 1
        );
    }

    #[test]
    fn after_shift_follows_changes_of_marked_position() {
        let score = scale();
        let events = events_from_score(&score);
        let notes = perform(&score, 0.0, |_| 0.0);
        let a = align(&notes, &events, 0.0);
        let measured = build(&score, &notes, &a);
        let by_id: HashMap<&str, &ScoreNote> =
            score.notes.iter().map(|n| (n.id.as_str(), n)).collect();
        let mut last: Option<String> = None;
        let mut shifts = 0;
        for m in &measured {
            let pos = by_id[m.m.note_id.as_str()].position.clone();
            let expected = match (&pos, &last) {
                (Some(p), Some(l)) => p != l,
                _ => false,
            };
            assert_eq!(m.m.after_shift, expected, "{}", m.m.note_id);
            shifts += usize::from(m.m.after_shift);
            if pos.is_some() {
                last = pos;
            }
        }
        assert!(
            shifts > 0,
            "the fixture has marked notes on several positions"
        );
        assert!(!measured[0].m.after_shift);
    }

    #[test]
    fn a_restart_resets_the_position_context() {
        let score = scale();
        let events = events_from_score(&score);
        // Plays events 0..10, then restarts at measure 1 (event 0).
        let mut notes = perform(&score, 0.0, |_| 0.0);
        let first: Vec<Segment> = notes[..10].to_vec();
        let mut again = notes[..8].to_vec();
        for (k, n) in again.iter_mut().enumerate() {
            n.onset = 20.0 + 0.5 * k as f64;
            n.offset = n.onset + 0.4;
        }
        notes = first.into_iter().chain(again).collect();
        let a = align(&notes, &events, 0.0);
        assert_eq!(a.jumps.len(), 1);
        let measured = build(&score, &notes, &a);
        assert!(!measured[10].m.after_shift, "first note after a restart");
        assert_eq!(measured[10].run, 1);
    }

    #[test]
    fn low_confidence_withholds_the_figures() {
        let score = scale();
        let events = events_from_score(&score);
        let notes = perform(&score, 0.0, |_| 3.0);
        let a = align(&notes, &events, 0.0);
        let mut measured = build(&score, &notes, &a);
        assert!(measured.iter().all(|m| m.m.deviation_cents.is_some()));
        for m in &mut measured {
            m.m.onset_deviation_ms = Some(4.0);
            m.m.onset_deviation_beats = Some(0.01);
        }
        withhold_deviations(&mut measured);
        assert!(measured.iter().all(|m| m.m.deviation_cents.is_none()
            && m.m.onset_deviation_ms.is_none()
            && m.m.onset_deviation_beats.is_none()));
    }
}
