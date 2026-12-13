//! Alignment confidence and its threshold (ADR 0005, FR-011a).
//!
//! Confidence is the share of voiced performed duration covered by *anchored* matches. An
//! anchored match is a correct-pitch match inside a run of at least 6 consecutive score-order
//! correct matches. Chord, grace, ornament and harmonic events that a note was absorbed by do
//! not break a run, and neither do wildcard events skipped between two matches. A single wrong
//! pitch at the expected event also does not break it, but is not covered itself and does not
//! count towards the length; two in a row, an extra note, a skipped measurable note or a jump
//! do break it. A take of a different piece can match single pitches by chance, but it rarely
//! produces long runs in score order.
//!
//! Calibration (ADR 0005): with a minimum run of 4, a take of Double Stops Study scored
//! 0.47 to 0.49 against the G-major scale, because both climb the same D-major and G-major
//! steps in order. A minimum run of 6 brings that to 0.31, and bridging one wrong note keeps
//! right-piece takes with restarts, skips and wrong notes at 0.92 or more. Both limits of ADR 0005
//! (at least 0.80, at most 0.40) hold on the fixtures with a margin.

use super::align::{Alignment, Assignment, ScoreEvent};
use super::segment::Segment;
use crate::types::{AlignmentInfo, MatchStatus, Reason};

/// Below this confidence the outcome is `low_confidence`.
pub(crate) const THRESHOLD: f64 = 0.60;
/// Consecutive correct matches that make a run anchored.
const MIN_ANCHOR_RUN: usize = 6;

/// True when `next` follows `prev` in score order inside one run: no measurable event is
/// stepped over.
fn follows(prev: usize, next: usize, events: &[ScoreEvent]) -> bool {
    next > prev && (prev + 1..next).all(|k| events.get(k).is_some_and(ScoreEvent::is_wildcard))
}

/// How a note takes part in a chain.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    /// A correct match: counts towards the run length and is covered when the chain anchors.
    Correct,
    /// Absorbed by a wildcard event: covered, but does not count towards the length.
    Absorbed,
    /// A wrong pitch at the expected event: bridges the chain, is never covered.
    Wrong,
}

/// Per performed note, whether it lies in an anchored run.
pub(crate) fn anchored(events: &[ScoreEvent], a: &Alignment) -> Vec<bool> {
    let n = a.assignments.len();
    let mut anchored = vec![false; n];
    // The current chain: its members and the last event and run.
    let mut members: Vec<(usize, Part)> = Vec::new();
    let mut last: Option<(usize, usize)> = None; // (event, run)

    let close = |members: &mut Vec<(usize, Part)>, anchored: &mut Vec<bool>| {
        if members.iter().filter(|m| m.1 == Part::Correct).count() >= MIN_ANCHOR_RUN {
            for &(m, part) in members.iter() {
                anchored[m] = part != Part::Wrong;
            }
        }
        members.clear();
    };

    for (j, assignment) in a.assignments.iter().enumerate() {
        let continues = |event: usize, run: usize| {
            last.is_some_and(|(le, lr)| lr == run && follows(le, event, events))
        };
        match *assignment {
            Assignment::Matched {
                event,
                status: MatchStatus::Correct,
                run,
                ..
            } => {
                if !continues(event, run) {
                    close(&mut members, &mut anchored);
                }
                members.push((j, Part::Correct));
                last = Some((event, run));
            }
            // One wrong pitch between two stretches of the score does not break the chain.
            // Two in a row do, and so does a wrong pitch that opens a chain.
            Assignment::Matched {
                event,
                status: MatchStatus::WrongPitch,
                run,
                ..
            } if continues(event, run) && members.last().is_some_and(|m| m.1 != Part::Wrong) => {
                members.push((j, Part::Wrong));
                last = Some((event, run));
            }
            Assignment::Absorbed { event, run } if continues(event, run) => {
                members.push((j, Part::Absorbed));
                last = Some((event, run));
            }
            _ => {
                close(&mut members, &mut anchored);
                last = None;
            }
        }
    }
    close(&mut members, &mut anchored);
    anchored
}

/// The alignment confidence in `[0, 1]`.
pub(crate) fn confidence(notes: &[Segment], events: &[ScoreEvent], a: &Alignment) -> f64 {
    let total: f64 = notes.iter().map(Segment::voiced_seconds).sum();
    if total <= 0.0 {
        return 0.0;
    }
    let covered: f64 = anchored(events, a)
        .iter()
        .zip(notes)
        .filter(|(anchored, _)| **anchored)
        .map(|(_, n)| n.voiced_seconds())
        .sum();
    (covered / total).clamp(0.0, 1.0)
}

/// True when the confidence is below the threshold.
pub(crate) fn is_low(confidence: f64) -> bool {
    confidence < THRESHOLD
}

/// The explanation of a `low_confidence` outcome.
pub(crate) fn low_confidence_reason(confidence: f64) -> Reason {
    let pct = (confidence * 100.0).round() as i64;
    Reason::new(
        "low_confidence",
        format!(
            "only {pct} % of the played notes follow the score (at least {} % are needed to \
             measure the performance); is this the right score for this take?",
            (THRESHOLD * 100.0).round() as i64
        ),
    )
}

/// `AnalysisResult.alignment`: the confidence, the threshold and the jumps.
pub(crate) fn alignment_info(confidence: f64, a: &Alignment) -> AlignmentInfo {
    AlignmentInfo {
        confidence,
        threshold: THRESHOLD,
        jumps: a.jumps.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::align::{EventKind, align};
    use super::*;

    fn events(n: usize, wildcard: &[usize]) -> Vec<ScoreEvent> {
        (0..n)
            .map(|i| ScoreEvent {
                index: i,
                beat: i as f64,
                reference_cents: 5500.0
                    + 100.0 * [0, 2, 4, 5, 7, 9, 11, 12, 11, 9, 7, 5, 4, 2][i % 14] as f64,
                kind: if wildcard.contains(&i) {
                    EventKind::Simultaneous
                } else {
                    EventKind::Normal
                },
                is_measure_start: i % 4 == 0,
                note_count: 1,
            })
            .collect()
    }

    fn play(ev: &[ScoreEvent], order: &[usize], shift: f64) -> Vec<Segment> {
        order
            .iter()
            .enumerate()
            .map(|(k, &i)| Segment {
                onset: 1.0 + 0.4 * k as f64,
                offset: 1.0 + 0.4 * k as f64 + 0.3,
                cents: ev[i].reference_cents + shift,
                voiced_share: 1.0,
            })
            .collect()
    }

    fn conf(ev: &[ScoreEvent], notes: &[Segment]) -> f64 {
        let a = align(notes, ev, 0.0);
        confidence(notes, ev, &a)
    }

    #[test]
    fn the_right_piece_scores_high_even_with_restarts_skips_and_wrong_notes() {
        let ev = events(40, &[]);
        let order: Vec<usize> = (0..40).collect();
        assert!(conf(&ev, &play(&ev, &order, 0.0)) > 0.99);

        // A restart and a skip.
        let order: Vec<usize> = (0..14).chain(8..24).chain(32..40).collect();
        assert!(conf(&ev, &play(&ev, &order, 0.0)) >= 0.9);

        // Four wrong notes among forty.
        let order: Vec<usize> = (0..40).collect();
        let mut notes = play(&ev, &order, 0.0);
        for k in [6, 15, 23, 31] {
            notes[k].cents += 200.0;
        }
        let c = conf(&ev, &notes);
        assert!((0.6..1.0).contains(&c), "{c}");
        assert!(
            c >= 0.8,
            "ADR 0005 calibration needs at least 0.80, got {c}"
        );
    }

    #[test]
    fn a_different_piece_scores_low() {
        let ev = events(40, &[]);
        // Another tune in the same range: pitches drawn from the same scale, different order.
        let other: Vec<f64> = [
            7, 0, 9, 2, 11, 4, 5, 12, 2, 7, 0, 11, 9, 4, 12, 5, 0, 7, 2, 9, 4, 11, 5, 0, 12, 7, 2,
            9, 11, 4, 0, 5, 7, 12, 9, 2, 4, 11, 0, 5,
        ]
        .iter()
        .map(|&s| 5500.0 + 100.0 * f64::from(s))
        .collect();
        let notes: Vec<Segment> = other
            .iter()
            .enumerate()
            .map(|(k, &c)| Segment {
                onset: 1.0 + 0.4 * k as f64,
                offset: 1.0 + 0.4 * k as f64 + 0.3,
                cents: c,
                voiced_share: 1.0,
            })
            .collect();
        let c = conf(&ev, &notes);
        assert!(
            c <= 0.40,
            "a different piece should score at most 0.40, got {c}"
        );
        assert!(is_low(c));
        let r = low_confidence_reason(c);
        assert_eq!(r.code, "low_confidence");
        assert!(r.message.starts_with("only "), "{}", r.message);
    }

    #[test]
    fn absorbed_double_stops_do_not_break_a_run() {
        let ev = events(12, &[3, 7]);
        // Played over the double stops, once absorbed and once left out.
        let order: Vec<usize> = (0..12).filter(|&i| i != 7).collect();
        let notes = play(&ev, &order, 0.0);
        let a = align(&notes, &ev, 0.0);
        assert!(confidence(&notes, &ev, &a) > 0.99);
    }

    #[test]
    fn one_wrong_note_bridges_a_run_but_two_do_not() {
        let ev = events(40, &[]);
        let order: Vec<usize> = (0..40).collect();
        // Wrong notes at 3 and 20: the 3 notes before the first one still anchor.
        let mut notes = play(&ev, &order, 0.0);
        for k in [3, 20] {
            notes[k].cents += 200.0;
        }
        let a = align(&notes, &ev, 0.0);
        let anchored = anchored(&ev, &a);
        assert!(anchored[0] && anchored[2] && anchored[4] && anchored[21]);
        assert!(
            !anchored[3] && !anchored[20],
            "a wrong note is never covered"
        );
        // Two wrong notes in a row split the chain: 3 notes before and 3 after are too short.
        let mut notes = play(&ev, &(0..9).collect::<Vec<_>>(), 0.0);
        for k in [3, 4] {
            notes[k].cents += 200.0;
        }
        let a = align(&notes, &ev, 0.0);
        assert_eq!(confidence(&notes, &ev, &a), 0.0);
    }

    #[test]
    fn short_runs_are_not_anchors() {
        let ev = events(40, &[]);
        // Alternate between two distant places every 3 notes: no run reaches 4.
        let mut order = Vec::new();
        for k in 0..6 {
            order.extend(if k % 2 == 0 { 0..3 } else { 20..23 });
        }
        let notes = play(&ev, &order, 0.0);
        let a = align(&notes, &ev, 0.0);
        assert_eq!(confidence(&notes, &ev, &a), 0.0);
    }

    #[test]
    fn nothing_voiced_is_zero_and_the_info_carries_the_threshold() {
        let ev = events(10, &[]);
        let a = align(&[], &ev, 0.0);
        assert_eq!(confidence(&[], &ev, &a), 0.0);
        let info = alignment_info(0.75, &a);
        assert_eq!((info.confidence, info.threshold), (0.75, THRESHOLD));
        assert!(!is_low(0.60) && is_low(0.5999));
    }
}
