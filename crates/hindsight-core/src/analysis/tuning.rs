//! Tuning offset estimation, including takes more than a semitone off (ADR 0005).
//!
//! 1. The coarse offset is the circular mean of (frame cents mod 100), weighted by the voiced
//!    probability, which gives a value in (-50, +50].
//! 2. An alignment (ADR 0005) runs for each candidate `coarse + 100 k` with k in -2..=2. The candidate
//!    with the highest alignment confidence is kept (among candidates within 0.02 of the best
//!    confidence, the one with the lowest alignment cost; then the lowest k).
//! 3. The final offset is the median, over correctly matched measured notes, of
//!    (measured cents - reference cents). The take is aligned once more with that offset, so
//!    that match statuses and deviations are consistent with it.
//!
//! The offset is reported once per take as cents from A4 = 440 Hz. Because the reference is
//! anchored at A (ADR 0006), the median is directly the player's A relative to 440 Hz.

use super::align::{Alignment, Assignment, ScoreEvent, align};
use super::confidence::confidence;
use super::refine::F0Track;
use super::segment::Segment;
use crate::types::MatchStatus;

/// Candidate semitone steps searched on each side of the coarse offset.
const CANDIDATE_RANGE: i32 = 2;
/// Candidates whose confidence is this close to the best are compared by cost.
const CONFIDENCE_TIE: f64 = 0.02;

/// The tuning estimate with the alignment made with it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Tuning {
    /// The player's A relative to A4 = 440 Hz, in cents.
    pub offset_cents: f64,
    /// The coarse offset in (-50, 50].
    pub coarse_cents: f64,
    /// The alignment with the final offset.
    pub alignment: Alignment,
    /// Its confidence.
    pub confidence: f64,
}

/// The circular mean of (cents mod 100) over voiced frames, weighted by the voiced probability,
/// in (-50, 50]. `None` when nothing is voiced.
pub(crate) fn coarse_offset(f0: &F0Track) -> Option<f64> {
    let (mut s, mut c, mut w) = (0.0f64, 0.0f64, 0.0f64);
    for i in 0..f0.len() {
        if !f0.voiced[i] {
            continue;
        }
        let weight = f0.voiced_prob[i].max(1e-3);
        let angle = 2.0 * std::f64::consts::PI * f0.cents[i] / 100.0;
        s += weight * angle.sin();
        c += weight * angle.cos();
        w += weight;
    }
    if w == 0.0 || (s * s + c * c).sqrt() < 1e-9 * w {
        return None;
    }
    let cents = s.atan2(c) / (2.0 * std::f64::consts::PI) * 100.0;
    // atan2 gives (-50, 50]; keep +50 rather than -50 at the boundary.
    Some(if cents <= -50.0 { cents + 100.0 } else { cents })
}

fn median(v: &mut [f64]) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    Some(if n % 2 == 1 {
        v[n / 2]
    } else {
        0.5 * (v[n / 2 - 1] + v[n / 2])
    })
}

/// The median deviation of the correct matches plus the offset they were measured with: the
/// offset that would centre them.
fn centring_offset(a: &Alignment) -> Option<f64> {
    let mut d: Vec<f64> = a
        .assignments
        .iter()
        .filter_map(|x| match *x {
            Assignment::Matched {
                deviation_cents,
                status: MatchStatus::Correct,
                ..
            } => Some(deviation_cents + a.offset_cents),
            _ => None,
        })
        .collect();
    median(&mut d)
}

/// Estimate the tuning offset and align the take with it.
pub(crate) fn estimate(f0: &F0Track, notes: &[Segment], events: &[ScoreEvent]) -> Tuning {
    let coarse = coarse_offset(f0).unwrap_or(0.0);
    if notes.is_empty() {
        return Tuning {
            offset_cents: coarse,
            coarse_cents: coarse,
            alignment: align(notes, events, coarse),
            confidence: 0.0,
        };
    }

    let mut candidates: Vec<(f64, Alignment, f64)> = Vec::new(); // (offset, alignment, confidence)
    for k in -CANDIDATE_RANGE..=CANDIDATE_RANGE {
        let offset = coarse + 100.0 * f64::from(k);
        let a = align(notes, events, offset);
        let c = confidence(notes, events, &a);
        candidates.push((offset, a, c));
    }
    let best_conf = candidates.iter().map(|c| c.2).fold(0.0, f64::max);
    let mut chosen = 0;
    let mut chosen_cost = f64::INFINITY;
    for (i, c) in candidates.iter().enumerate() {
        if c.2 >= best_conf - CONFIDENCE_TIE && c.1.total_cost < chosen_cost {
            chosen = i;
            chosen_cost = c.1.total_cost;
        }
    }
    let (candidate_offset, candidate_alignment, candidate_confidence) =
        candidates.swap_remove(chosen);

    match centring_offset(&candidate_alignment) {
        Some(offset) => {
            let alignment = align(notes, events, offset);
            let c = confidence(notes, events, &alignment);
            Tuning {
                offset_cents: offset,
                coarse_cents: coarse,
                alignment,
                confidence: c,
            }
        }
        None => Tuning {
            offset_cents: candidate_offset,
            coarse_cents: coarse,
            alignment: candidate_alignment,
            confidence: candidate_confidence,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::super::align::EventKind;
    use super::super::onset;
    use super::super::pyin::track;
    use super::super::refine::refine;
    use super::super::segment::segment;
    use super::super::testutil::{Note, render};
    use super::*;

    const MELODY: [i32; 24] = [
        67, 69, 71, 72, 74, 72, 71, 69, 67, 71, 74, 79, 78, 76, 74, 72, 71, 69, 67, 66, 67, 69, 71,
        67,
    ];

    fn events() -> Vec<ScoreEvent> {
        MELODY
            .iter()
            .enumerate()
            .map(|(i, &m)| ScoreEvent {
                index: i,
                beat: i as f64,
                // A little spread around equal temperament, like the melodic reference.
                reference_cents: f64::from(m) * 100.0 + [0.0, -3.9, 7.8, 2.0, -2.0, 0.0][i % 6],
                kind: EventKind::Normal,
                is_measure_start: i % 4 == 0,
                note_count: 1,
            })
            .collect()
    }

    /// Frames and notes for a performance made directly (no audio) with a global offset and a
    /// deterministic per-note scatter of up to +-8 cents.
    fn direct(ev: &[ScoreEvent], offset: f64) -> (F0Track, Vec<Segment>) {
        let mut notes = Vec::new();
        let mut cents = Vec::new();
        let mut voiced = Vec::new();
        for (k, e) in ev.iter().enumerate() {
            let scatter = [3.0, -6.0, 8.0, -2.0, 5.0, -8.0, 0.0][k % 7];
            let c = e.reference_cents + offset + scatter;
            let onset = 0.5 + 0.4 * k as f64;
            notes.push(Segment {
                onset,
                offset: onset + 0.35,
                cents: c,
                voiced_share: 1.0,
            });
            for f in 0..(0.35 * 22_050.0 / 256.0) as usize {
                let idx = ((onset * 22_050.0 / 256.0) as usize) + f;
                if cents.len() <= idx {
                    cents.resize(idx + 1, 0.0);
                    voiced.resize(idx + 1, false);
                }
                cents[idx] = c;
                voiced[idx] = true;
            }
        }
        let n = cents.len();
        (
            F0Track {
                cents,
                voiced,
                voiced_prob: vec![1.0; n],
            },
            notes,
        )
    }

    #[test]
    fn the_coarse_offset_is_a_circular_mean() {
        let f0 = F0Track {
            cents: vec![6930.0, 7030.0, 6630.0, 0.0],
            voiced: vec![true, true, true, false],
            voiced_prob: vec![1.0; 4],
        };
        assert!((coarse_offset(&f0).unwrap() - 30.0).abs() < 1e-9);
        // 49 and 51 cents mod 100 average to +-50, not 0.
        let f0 = F0Track {
            cents: vec![6949.0, 6951.0],
            voiced: vec![true, true],
            voiced_prob: vec![1.0; 2],
        };
        assert!((coarse_offset(&f0).unwrap().abs() - 50.0).abs() < 1.1);
        let none = F0Track::default();
        assert!(coarse_offset(&none).is_none());
    }

    #[test]
    fn offsets_up_to_250_cents_are_found_within_3_cents() {
        let ev = events();
        for truth in [-35.0, 140.0, -170.0, 0.0, 12.0, 233.0, -246.0] {
            let (f0, notes) = direct(&ev, truth);
            let t = estimate(&f0, &notes, &ev);
            assert!(
                (t.offset_cents - truth).abs() <= 3.0,
                "truth {truth}: got {}",
                t.offset_cents
            );
            assert!(
                t.confidence > 0.95,
                "truth {truth}: confidence {}",
                t.confidence
            );
            // Deviations are measured after the offset is removed.
            for a in &t.alignment.assignments {
                if let Assignment::Matched {
                    deviation_cents,
                    status,
                    ..
                } = a
                {
                    assert_eq!(*status, MatchStatus::Correct);
                    assert!(deviation_cents.abs() <= 12.0, "{deviation_cents}");
                }
            }
        }
    }

    #[test]
    fn real_audio_through_the_whole_chain() {
        let ev = events();
        for truth in [-35.0, 140.0, -170.0] {
            let tones: Vec<Note> = ev
                .iter()
                .enumerate()
                .map(|(k, e)| Note::new(0.4 + 0.4 * k as f64, 0.3, e.reference_cents + truth))
                .collect();
            let x = render(&tones, 0.4 * ev.len() as f64 + 1.0);
            let f0 = refine(&track(&x));
            let notes = segment(&f0, &onset::analyse(&x));
            assert_eq!(notes.len(), ev.len(), "truth {truth}");
            let t = estimate(&f0, &notes, &ev);
            assert!(
                (t.offset_cents - truth).abs() <= 3.0,
                "truth {truth}: got {}",
                t.offset_cents
            );
            // Per-note deviations stay within 5 cents of the truth (zero here).
            for a in &t.alignment.assignments {
                let Assignment::Matched {
                    deviation_cents, ..
                } = a
                else {
                    panic!("every note should match: {a:?}")
                };
                assert!(
                    deviation_cents.abs() <= 5.0,
                    "truth {truth}: {deviation_cents}"
                );
            }
            // Pitch within 5 cents and onset within 20 ms of the synthetic ground truth.
            for (n, s) in tones.iter().zip(&notes) {
                assert!((s.cents - n.cents).abs() <= 5.0);
                assert!((s.onset - n.start).abs() <= 0.020);
            }
        }
    }

    #[test]
    fn estimation_is_deterministic() {
        let ev = events();
        let (f0, notes) = direct(&ev, 77.0);
        assert_eq!(estimate(&f0, &notes, &ev), estimate(&f0, &notes, &ev));
    }

    #[test]
    fn a_take_with_no_notes_gives_a_zero_offset_and_no_confidence() {
        let ev = events();
        let t = estimate(&F0Track::default(), &[], &ev);
        assert_eq!((t.offset_cents, t.confidence), (0.0, 0.0));
    }
}
