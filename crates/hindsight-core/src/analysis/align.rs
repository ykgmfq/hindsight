//! Alignment of a performance to the unfolded score (research R9).
//!
//! A Viterbi pass over (performed note, unfolded score event). From event `i` a performed note
//! may
//!
//! * advance to `i + 1`, or skip forward over up to three score notes (a penalty per skipped
//!   note; chord, grace, ornament and harmonic events are skipped for free),
//! * be an *extra* note that matches nothing (the cursor stays at `i`), or
//! * **jump** to the start of any measure of the unfolded sequence, backward (a restart, or a
//!   repeat the score lacks) or forward (a passage not played), at a fixed penalty.
//!
//! Emission cost is a robust (Cauchy) cost on the distance in cents between the measured pitch,
//! after the candidate tuning offset, and the reference pitch. Events that cannot be measured
//! (double stops, grace notes, trills, harmonics) are wildcards: a performed note may be
//! absorbed by one at no cost, and the path may skip over one for free, so double stops do not
//! break the alignment. A second pass adds a log-ratio cost on the performed against the
//! scored inter-onset interval, scaled by the global tempo found in the first pass; this tells
//! apart repetitive figures such as scales and arpeggios. Jumps to measure starts use a running
//! minimum, so one pass costs O(notes x events). Ties go to the lowest index, so the result is
//! deterministic.
//!
//! Classification: a match more than 50 cents from the reference is `wrong_pitch`; performed
//! notes with no score event are extra; score events inside the aligned range that no performed
//! note reached are missed.

use super::segment::Segment;
use crate::report::reference::reference_cents;
use crate::score::model::{ExcludedReason, NoteKind, ScoreNote, ScoreStructure};
use crate::types::{ExcludedCounts, ExtraNote, Jump, JumpKind, MatchStatus};
use std::collections::HashMap;

/// Scale of the Cauchy emission cost, in cents.
const CAUCHY_SCALE_CENTS: f64 = 30.0;
/// Largest emission cost: a note far from every pitch is still a wrong note, not an extra.
const MAX_EMISSION_COST: f64 = 6.5;
/// Cost of a performed note that matches no event.
const EXTRA_COST: f64 = 4.0;
/// Cost of skipping one measurable score note.
const SKIP_COST: f64 = 3.0;
/// Most measurable score notes one skip may pass over.
const MAX_SKIPPED: usize = 3;
/// Largest distance (in events) of one skip transition, wildcards included.
const MAX_SPAN: usize = 16;
/// Cost of a jump to a measure start.
const JUMP_COST: f64 = 6.0;
/// Start-position costs: the first event is free, other measure starts cost a little.
const START_MEASURE_COST: f64 = 1.0;
const START_OTHER_COST: f64 = 3.0;
/// Weight and cap of the second pass's inter-onset cost.
const TIME_WEIGHT: f64 = 1.5;
const TIME_CAP: f64 = 0.916_290_731_874_155; // ln 2.5
/// Beyond this many cents a match is a wrong pitch (research R9).
pub(crate) const WRONG_PITCH_CENTS: f64 = 50.0;

/// What a score event is for alignment and measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EventKind {
    /// A single note that is measured.
    Normal,
    /// A chord or double stop.
    Simultaneous,
    /// A grace note.
    Grace,
    /// A trill or tremolo: aligned, never measured.
    Ornament,
    /// A harmonic: aligned, never measured.
    Harmonic,
}

/// One event of the unfolded score, as alignment sees it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ScoreEvent {
    /// Index in the unfolded order.
    pub index: usize,
    /// Quarter notes from the start of the unfolded piece.
    pub beat: f64,
    /// Reference pitch in absolute cents (meaningful for [`EventKind::Normal`]).
    pub reference_cents: f64,
    /// Kind.
    pub kind: EventKind,
    /// A legal jump target.
    pub is_measure_start: bool,
    /// Score notes in the event.
    pub note_count: usize,
}

impl ScoreEvent {
    /// True when the event cannot be measured and so matches any performed note.
    pub fn is_wildcard(&self) -> bool {
        self.kind != EventKind::Normal
    }
}

/// Build the alignment events of a score's unfolded order.
pub(crate) fn events_from_score(score: &ScoreStructure) -> Vec<ScoreEvent> {
    let notes: HashMap<&str, &ScoreNote> = score.notes.iter().map(|n| (n.id.as_str(), n)).collect();
    score
        .unfolded
        .events
        .iter()
        .map(|e| {
            let members: Vec<&ScoreNote> = e
                .note_ids
                .iter()
                .filter_map(|id| notes.get(id.as_str()).copied())
                .collect();
            let first = members.first().copied();
            let kind = match first {
                None => EventKind::Simultaneous,
                Some(_) if members.len() > 1 => EventKind::Simultaneous,
                Some(n) => match (n.kind, n.measure_excluded_reason) {
                    (NoteKind::Simultaneous, _) => EventKind::Simultaneous,
                    (NoteKind::Grace, _) => EventKind::Grace,
                    (_, Some(ExcludedReason::Ornament)) => EventKind::Ornament,
                    (_, Some(ExcludedReason::Harmonic)) => EventKind::Harmonic,
                    _ => EventKind::Normal,
                },
            };
            ScoreEvent {
                index: e.index,
                beat: e.beat.to_f64(),
                reference_cents: first.map_or(0.0, |n| reference_cents(&n.pitch)),
                kind,
                is_measure_start: e.is_measure_start,
                note_count: e.note_ids.len().max(1),
            }
        })
        .collect()
}

/// What happened to one performed note.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Assignment {
    /// Matched to a measurable score event.
    Matched {
        /// Unfolded event index.
        event: usize,
        /// Measured pitch minus the tuning offset minus the reference, in cents.
        deviation_cents: f64,
        /// Correct, or wrong pitch beyond 50 cents.
        status: MatchStatus,
        /// Contiguous stretch between jumps.
        run: usize,
    },
    /// Absorbed by a wildcard event (double stop, grace note, ornament, harmonic).
    Absorbed {
        /// Unfolded event index.
        event: usize,
        /// Contiguous stretch between jumps.
        run: usize,
    },
    /// A performed note with no score event.
    Extra,
}

impl Assignment {
    /// The event the note was assigned to.
    pub fn event(&self) -> Option<usize> {
        match *self {
            Assignment::Matched { event, .. } | Assignment::Absorbed { event, .. } => Some(event),
            Assignment::Extra => None,
        }
    }
}

/// The result of one alignment.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Alignment {
    /// One entry per performed note, in performed order.
    pub assignments: Vec<Assignment>,
    /// Jumps in the performer's path, in performed order.
    pub jumps: Vec<Jump>,
    /// Measurable events inside the aligned range that no performed note reached.
    pub missed: Vec<usize>,
    /// Total path cost (lower is better).
    pub total_cost: f64,
    /// The tuning offset the alignment ran with.
    pub offset_cents: f64,
}

impl Alignment {
    /// The first and last event the performance reached.
    pub fn aligned_range(&self) -> Option<(usize, usize)> {
        let mut it = self.assignments.iter().filter_map(Assignment::event);
        let first = it.next()?;
        Some(it.fold((first, first), |(lo, hi), e| (lo.min(e), hi.max(e))))
    }

    /// The performed notes with no score event (`AnalysisResult.extra_notes`).
    pub fn extra_notes(&self, notes: &[Segment]) -> Vec<ExtraNote> {
        self.assignments
            .iter()
            .zip(notes)
            .filter(|(a, _)| matches!(a, Assignment::Extra))
            .map(|(_, n)| ExtraNote {
                onset_seconds: n.onset,
                measured_cents: n.cents,
            })
            .collect()
    }

    /// Score notes in the aligned range that are left out of measurement, by reason
    /// (`rhythm_unfitted` is counted later, by the rhythm fit).
    pub fn excluded_counts(&self, events: &[ScoreEvent]) -> ExcludedCounts {
        let mut c = ExcludedCounts::default();
        if let Some((lo, hi)) = self.aligned_range() {
            for e in &events[lo..=hi.min(events.len().saturating_sub(1))] {
                match e.kind {
                    EventKind::Normal => {}
                    EventKind::Simultaneous => c.simultaneous += e.note_count,
                    EventKind::Grace => c.grace += e.note_count,
                    EventKind::Ornament => c.ornament += e.note_count,
                    EventKind::Harmonic => c.harmonic += e.note_count,
                }
            }
        }
        c
    }
}

fn emission(ev: &ScoreEvent, measured: f64, offset: f64) -> f64 {
    if ev.is_wildcard() {
        return 0.0;
    }
    let d = (measured - offset - ev.reference_cents) / CAUCHY_SCALE_CENTS;
    (1.0 + d * d).ln().min(MAX_EMISSION_COST)
}

fn start_cost(ev: &ScoreEvent) -> f64 {
    if ev.index == 0 {
        0.0
    } else if ev.is_measure_start {
        START_MEASURE_COST
    } else {
        START_OTHER_COST
    }
}

/// Back-pointer layout of a matched state: bits 0..30 source event, bit 30 source is an extra
/// state, bit 31 the transition is a jump.
const BP_EXTRA: u32 = 1 << 30;
const BP_JUMP: u32 = 1 << 31;
const BP_MASK: u32 = BP_EXTRA - 1;

struct Dp {
    /// Back-pointer of `M(j, i)` at `j * n + i`.
    bp_m: Vec<u32>,
    /// Whether `X(j, i)` came from `X(j - 1, i)` (true) or `M(j - 1, i)` (false).
    bp_x: Vec<bool>,
    final_cost: f64,
    final_state: (bool, usize), // (is_extra, event)
}

fn run_dp(notes: &[Segment], events: &[ScoreEvent], offset: f64, spb: Option<f64>) -> Dp {
    let n = events.len();
    let jn = notes.len();
    let inf = f64::INFINITY;
    let mut bp_m = vec![0u32; jn * n];
    let mut bp_x = vec![false; jn * n];

    // ln of the beat distance for each (event, distance back) pair, for the timing cost.
    let ln_db: Vec<[f64; MAX_SPAN + 1]> = (0..n)
        .map(|i| {
            let mut row = [f64::NAN; MAX_SPAN + 1];
            for (back, slot) in row.iter_mut().enumerate().skip(1) {
                if back <= i {
                    let db = events[i].beat - events[i - back].beat;
                    if db > 1e-9 {
                        *slot = db.ln();
                    }
                }
            }
            row
        })
        .collect();
    let ln_spb = spb.map(f64::ln);

    let mut m_prev = vec![inf; n];
    let mut x_prev = vec![inf; n];
    let mut m_cur = vec![inf; n];
    let mut x_cur = vec![inf; n];

    for (i, ev) in events.iter().enumerate() {
        m_prev[i] = start_cost(ev) + emission(ev, notes[0].cents, offset);
        x_prev[i] = EXTRA_COST + start_cost(ev);
    }

    for j in 1..jn {
        // The cheapest state of the previous note, for jumps (lowest event wins ties).
        let mut best_any = inf;
        let mut best_src = (0usize, false);
        for i in 0..n {
            if m_prev[i] < best_any {
                best_any = m_prev[i];
                best_src = (i, false);
            }
            if x_prev[i] < best_any {
                best_any = x_prev[i];
                best_src = (i, true);
            }
        }
        let dt = notes[j].onset - notes[j - 1].onset;
        let ln_dt = (ln_spb.is_some() && dt > 1e-6).then(|| dt.ln());

        for i in 0..n {
            // Extra note: the cursor stays; a matched predecessor wins ties.
            if m_prev[i] <= x_prev[i] {
                x_cur[i] = m_prev[i] + EXTRA_COST;
                bp_x[j * n + i] = false;
            } else {
                x_cur[i] = x_prev[i] + EXTRA_COST;
                bp_x[j * n + i] = true;
            }

            // Advance or skip forward.
            let mut best = inf;
            let mut src = 0u32;
            let mut skip_cost = 0.0;
            let mut skipped = 0usize;
            for (back, &ln_beats) in ln_db[i].iter().enumerate().skip(1).take(MAX_SPAN.min(i)) {
                let ip = i - back;
                let time_cost = match (ln_spb, ln_dt) {
                    (Some(ls), Some(ld)) if !ln_beats.is_nan() => {
                        TIME_WEIGHT * (ld - ls - ln_beats).abs().min(TIME_CAP)
                    }
                    _ => 0.0,
                };
                let from_m = m_prev[ip] + skip_cost + time_cost;
                if from_m < best {
                    best = from_m;
                    src = ip as u32;
                }
                let from_x = x_prev[ip] + skip_cost;
                if from_x < best {
                    best = from_x;
                    src = ip as u32 | BP_EXTRA;
                }
                // The event we are leaving behind is skipped when going further back.
                if !events[ip].is_wildcard() {
                    skipped += 1;
                    skip_cost += SKIP_COST;
                    if skipped > MAX_SKIPPED {
                        break;
                    }
                }
            }
            // Jump to a measure start.
            if events[i].is_measure_start && best_any + JUMP_COST < best {
                best = best_any + JUMP_COST;
                src = best_src.0 as u32 | if best_src.1 { BP_EXTRA } else { 0 } | BP_JUMP;
            }
            if best.is_finite() {
                m_cur[i] = best + emission(&events[i], notes[j].cents, offset);
                bp_m[j * n + i] = src;
            } else {
                m_cur[i] = inf;
            }
        }
        std::mem::swap(&mut m_prev, &mut m_cur);
        std::mem::swap(&mut x_prev, &mut x_cur);
        m_cur.fill(inf);
        x_cur.fill(inf);
    }

    let mut final_cost = inf;
    let mut final_state = (false, 0);
    for i in 0..n {
        if m_prev[i] < final_cost {
            final_cost = m_prev[i];
            final_state = (false, i);
        }
        if x_prev[i] < final_cost {
            final_cost = x_prev[i];
            final_state = (true, i);
        }
    }
    Dp {
        bp_m,
        bp_x,
        final_cost,
        final_state,
    }
}

/// Walk the back-pointers into per-note states: `(is_extra, event, via_jump_from)`.
fn trace(dp: &Dp, n: usize, jn: usize) -> Vec<(bool, usize, Option<usize>)> {
    let mut path = vec![(false, 0usize, None); jn];
    let (mut is_extra, mut ev) = dp.final_state;
    for j in (0..jn).rev() {
        if is_extra {
            path[j] = (true, ev, None);
            if j > 0 {
                is_extra = dp.bp_x[j * n + ev];
            }
        } else {
            let bp = dp.bp_m[j * n + ev];
            let src = (bp & BP_MASK) as usize;
            let jump = (j > 0 && bp & BP_JUMP != 0).then_some(src);
            path[j] = (false, ev, jump);
            if j > 0 {
                is_extra = bp & BP_EXTRA != 0;
                ev = src;
            }
        }
    }
    path
}

fn build(notes: &[Segment], events: &[ScoreEvent], offset: f64, dp: &Dp) -> Alignment {
    let n = events.len();
    let path = trace(dp, n, notes.len());
    let mut assignments = Vec::with_capacity(notes.len());
    let mut jumps = Vec::new();
    let mut run = 0usize;
    for (j, &(is_extra, ev, jump)) in path.iter().enumerate() {
        if let Some(from) = jump {
            // A jump whose source cursor is the event itself or later goes back.
            let kind = if ev <= from {
                JumpKind::Restart
            } else {
                JumpKind::SkipForward
            };
            jumps.push(Jump {
                kind,
                at_seconds: notes[j].onset,
                from_event: from,
                to_event: ev,
            });
            run += 1;
        }
        if is_extra {
            assignments.push(Assignment::Extra);
            continue;
        }
        let e = &events[ev];
        assignments.push(if e.is_wildcard() {
            Assignment::Absorbed { event: ev, run }
        } else {
            let d = notes[j].cents - offset - e.reference_cents;
            Assignment::Matched {
                event: ev,
                deviation_cents: d,
                status: if d.abs() > WRONG_PITCH_CENTS {
                    MatchStatus::WrongPitch
                } else {
                    MatchStatus::Correct
                },
                run,
            }
        });
    }

    let mut alignment = Alignment {
        assignments,
        jumps,
        missed: Vec::new(),
        total_cost: dp.final_cost,
        offset_cents: offset,
    };
    if let Some((lo, hi)) = alignment.aligned_range() {
        let mut reached = vec![false; n];
        for a in &alignment.assignments {
            if let Some(e) = a.event() {
                reached[e] = true;
            }
        }
        alignment.missed = (lo..=hi)
            .filter(|&i| !reached[i] && !events[i].is_wildcard())
            .collect();
    }
    alignment
}

/// Seconds per quarter note from the first pass: the median ratio of performed to scored
/// inter-onset intervals over consecutive correct matches. `None` below three pairs.
fn estimate_spb(notes: &[Segment], events: &[ScoreEvent], a: &Alignment) -> Option<f64> {
    let mut ratios = Vec::new();
    for j in 1..notes.len() {
        if let (
            Assignment::Matched {
                event: e0,
                status: MatchStatus::Correct,
                run: r0,
                ..
            },
            Assignment::Matched {
                event: e1,
                status: MatchStatus::Correct,
                run: r1,
                ..
            },
        ) = (a.assignments[j - 1], a.assignments[j])
        {
            let db = events[e1].beat - events[e0].beat;
            let dt = notes[j].onset - notes[j - 1].onset;
            if r0 == r1 && e1 > e0 && db > 1e-9 && dt > 1e-6 {
                ratios.push(dt / db);
            }
        }
    }
    if ratios.len() < 3 {
        return None;
    }
    ratios.sort_by(f64::total_cmp);
    let m = ratios.len();
    Some(if m % 2 == 1 {
        ratios[m / 2]
    } else {
        0.5 * (ratios[m / 2 - 1] + ratios[m / 2])
    })
}

/// Align the performed `notes` to the unfolded `events` with the candidate tuning `offset_cents`.
///
/// Notes must be in performed order (increasing onset), which segmentation guarantees.
pub(crate) fn align(notes: &[Segment], events: &[ScoreEvent], offset_cents: f64) -> Alignment {
    if notes.is_empty() || events.is_empty() {
        return Alignment {
            assignments: vec![Assignment::Extra; notes.len()],
            jumps: Vec::new(),
            missed: Vec::new(),
            total_cost: EXTRA_COST * notes.len() as f64,
            offset_cents,
        };
    }
    let first_dp = run_dp(notes, events, offset_cents, None);
    let first = build(notes, events, offset_cents, &first_dp);
    match estimate_spb(notes, events, &first) {
        Some(spb) => {
            let dp = run_dp(notes, events, offset_cents, Some(spb));
            build(notes, events, offset_cents, &dp)
        }
        None => first,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 28-event melody in 4/4 (four notes per measure, quarter notes), as MIDI numbers.
    const MELODY: [i32; 28] = [
        67, 69, 71, 72, 74, 72, 71, 69, 67, 71, 74, 79, 78, 76, 74, 72, 71, 69, 67, 66, 67, 69, 71,
        74, 72, 71, 69, 67,
    ];

    fn events(kinds: &[(usize, EventKind)]) -> Vec<ScoreEvent> {
        MELODY
            .iter()
            .enumerate()
            .map(|(i, &m)| ScoreEvent {
                index: i,
                beat: i as f64,
                reference_cents: f64::from(m) * 100.0,
                kind: kinds
                    .iter()
                    .find(|(k, _)| *k == i)
                    .map_or(EventKind::Normal, |&(_, kind)| kind),
                is_measure_start: i % 4 == 0,
                note_count: 1,
            })
            .collect()
    }

    /// Performed notes for the given event path: 0.5 s per beat, `offset` and per-note extra
    /// cents applied. `None` in the path is an extra note a quarter tone above middle C.
    fn perform(path: &[Option<usize>], offset: f64, wobble: f64) -> Vec<Segment> {
        let ev = events(&[]);
        path.iter()
            .enumerate()
            .map(|(k, p)| {
                let cents = match p {
                    Some(i) => ev[*i].reference_cents + offset + wobble * ((k % 5) as f64 - 2.0),
                    None => 6050.0 + offset,
                };
                Segment {
                    onset: 1.0 + 0.5 * k as f64,
                    offset: 1.0 + 0.5 * k as f64 + 0.4,
                    cents,
                    voiced_share: 1.0,
                }
            })
            .collect()
    }

    fn path(ranges: &[(usize, usize)]) -> Vec<Option<usize>> {
        ranges.iter().flat_map(|&(a, b)| (a..b).map(Some)).collect()
    }

    fn matched_events(a: &Alignment) -> Vec<Option<usize>> {
        a.assignments.iter().map(Assignment::event).collect()
    }

    #[test]
    fn a_clean_run_follows_the_score_without_jumps() {
        let notes = perform(&path(&[(0, 28)]), 0.0, 6.0);
        let a = align(&notes, &events(&[]), 0.0);
        assert_eq!(matched_events(&a), path(&[(0, 28)]));
        assert!(a.jumps.is_empty() && a.missed.is_empty());
        assert!(a.assignments.iter().all(|x| matches!(
            x,
            Assignment::Matched {
                status: MatchStatus::Correct,
                run: 0,
                ..
            }
        )));
    }

    #[test]
    fn a_restart_is_one_backward_jump_at_the_right_time() {
        // Plays measures 0..3, stops after two notes of measure 3, restarts at measure 2.
        let p = path(&[(0, 14), (8, 28)]);
        let notes = perform(&p, 0.0, 5.0);
        let a = align(&notes, &events(&[]), 0.0);
        assert_eq!(matched_events(&a), p);
        assert_eq!(a.jumps.len(), 1, "{:?}", a.jumps);
        let j = &a.jumps[0];
        assert_eq!(j.kind, JumpKind::Restart);
        assert_eq!((j.from_event, j.to_event), (13, 8));
        assert!((j.at_seconds - notes[14].onset).abs() < 1e-9);
        assert!(a.missed.is_empty());
        let runs: Vec<usize> = a
            .assignments
            .iter()
            .filter_map(|x| match x {
                Assignment::Matched { run, .. } => Some(*run),
                _ => None,
            })
            .collect();
        assert_eq!((runs[13], runs[14]), (0, 1));
    }

    #[test]
    fn skipped_bars_are_a_forward_jump_and_missed_events() {
        let p = path(&[(0, 8), (16, 28)]);
        let notes = perform(&p, 0.0, 4.0);
        let a = align(&notes, &events(&[]), 0.0);
        assert_eq!(matched_events(&a), p);
        assert_eq!(a.jumps.len(), 1);
        assert_eq!(a.jumps[0].kind, JumpKind::SkipForward);
        assert_eq!((a.jumps[0].from_event, a.jumps[0].to_event), (7, 16));
        assert_eq!(a.missed, (8..16).collect::<Vec<_>>());
    }

    #[test]
    fn a_repeat_the_score_lacks_is_a_restart_and_one_the_score_has_but_is_not_taken_a_skip() {
        // The score has events 0..12 then 0..12 again in its unfolded order: model with the same
        // pitch content twice by using the first 12 events twice.
        let mut ev = events(&[]);
        let again: Vec<ScoreEvent> = ev[..12]
            .iter()
            .enumerate()
            .map(|(k, e)| ScoreEvent {
                index: 28 + k,
                beat: 28.0 + k as f64,
                ..e.clone()
            })
            .collect();
        ev.extend(again);
        // Repeat not taken: plays 0..12, then goes on at 12.
        let p = path(&[(0, 12), (12, 28)]);
        let notes = perform(&p, 0.0, 3.0);
        let a = align(&notes, &ev, 0.0);
        assert!(a.jumps.is_empty(), "{:?}", a.jumps);
        // Plays the whole piece, then plays 0..12 again although the score does not repeat: the
        // unfolded order here does have it, so use the plain score for the invented repeat.
        let p = path(&[(0, 28), (0, 12)]);
        let notes = perform(&p, 0.0, 3.0);
        let a = align(&notes, &events(&[]), 0.0);
        assert_eq!(a.jumps.len(), 1);
        assert_eq!(a.jumps[0].kind, JumpKind::Restart);
        assert_eq!(a.jumps[0].to_event, 0);
    }

    #[test]
    fn wrong_notes_are_marked_and_do_not_derail_the_alignment() {
        let mut p = path(&[(0, 28)]);
        let mut notes = perform(&p, 0.0, 4.0);
        for (k, d) in [(5usize, 200.0), (12, -100.0), (20, 600.0)] {
            notes[k].cents += d;
        }
        let a = align(&notes, &events(&[]), 0.0);
        assert!(a.jumps.is_empty(), "{:?}", a.jumps);
        p.truncate(28);
        assert_eq!(matched_events(&a), p);
        let wrong: Vec<usize> = a
            .assignments
            .iter()
            .enumerate()
            .filter(|(_, x)| {
                matches!(
                    x,
                    Assignment::Matched {
                        status: MatchStatus::WrongPitch,
                        ..
                    }
                )
            })
            .map(|(k, _)| k)
            .collect();
        assert_eq!(wrong, vec![5, 12, 20]);
    }

    #[test]
    fn extra_notes_and_missed_notes_are_told_apart() {
        // An extra note after event 6, and event 10 not played.
        let mut p: Vec<Option<usize>> = path(&[(0, 7)]);
        p.push(None);
        p.extend(path(&[(7, 10), (11, 28)]));
        let notes = perform(&p, 0.0, 3.0);
        let a = align(&notes, &events(&[]), 0.0);
        assert_eq!(a.assignments[7], Assignment::Extra);
        let extras = a.extra_notes(&notes);
        assert_eq!(extras.len(), 1);
        assert_eq!(extras[0].onset_seconds, notes[7].onset);
        assert_eq!(a.missed, vec![10]);
        assert!(a.jumps.is_empty(), "a single skipped note is not a jump");
    }

    #[test]
    fn a_wildcard_double_stop_absorbs_or_is_skipped() {
        let ev = events(&[(9, EventKind::Simultaneous)]);
        // One note played over the double stop (one of its pitches): absorbed.
        let mut p = path(&[(0, 28)]);
        let notes = perform(&p, 0.0, 3.0);
        let a = align(&notes, &ev, 0.0);
        assert!(matches!(
            a.assignments[9],
            Assignment::Absorbed { event: 9, .. }
        ));
        assert!(a.missed.is_empty());
        assert_eq!(a.excluded_counts(&ev).simultaneous, 1);
        // Nothing played for it: skipped for free, not a miss and no jump.
        p.remove(9);
        let notes = perform(&p, 0.0, 3.0);
        let a = align(&notes, &ev, 0.0);
        assert!(a.jumps.is_empty() && a.missed.is_empty(), "{:?}", a);
        assert!(
            a.assignments
                .iter()
                .all(|x| !matches!(x, Assignment::Extra))
        );
    }

    #[test]
    fn grace_ornament_and_harmonic_events_are_counted_by_reason() {
        let ev = events(&[
            (3, EventKind::Grace),
            (6, EventKind::Ornament),
            (9, EventKind::Harmonic),
        ]);
        let notes = perform(&path(&[(0, 28)]), 0.0, 3.0);
        let a = align(&notes, &ev, 0.0);
        let c = a.excluded_counts(&ev);
        assert_eq!(
            (c.grace, c.ornament, c.harmonic, c.simultaneous),
            (1, 1, 1, 0)
        );
    }

    #[test]
    fn the_candidate_offset_is_removed_before_matching() {
        let notes = perform(&path(&[(0, 28)]), 35.0, 4.0);
        let right = align(&notes, &events(&[]), 35.0);
        for x in &right.assignments {
            let Assignment::Matched {
                deviation_cents,
                status,
                ..
            } = x
            else {
                panic!("{x:?}")
            };
            assert!(deviation_cents.abs() <= 8.0);
            assert_eq!(*status, MatchStatus::Correct);
        }
        // A whole semitone too high: the notes still follow the score, but as wrong pitches.
        let wrong = align(&notes, &events(&[]), 35.0 - 100.0);
        assert!(wrong.total_cost > right.total_cost);
    }

    #[test]
    fn identical_inputs_give_identical_alignments() {
        let p = path(&[(0, 14), (8, 28)]);
        let notes = perform(&p, -20.0, 7.0);
        let ev = events(&[(9, EventKind::Simultaneous)]);
        assert_eq!(align(&notes, &ev, -20.0), align(&notes, &ev, -20.0));
    }

    #[test]
    fn repeating_figures_keep_the_score_order() {
        // A score whose measures repeat exactly: every measure could be matched to any other.
        let ev: Vec<ScoreEvent> = (0..16)
            .map(|i| ScoreEvent {
                index: i,
                beat: i as f64,
                reference_cents: [6000.0, 6200.0, 6400.0, 6500.0][i % 4],
                kind: EventKind::Normal,
                is_measure_start: i % 4 == 0,
                note_count: 1,
            })
            .collect();
        // Plays measures 0 to 3 in order, with a long pause before the third.
        let notes: Vec<Segment> = (0..16)
            .map(|k| Segment {
                onset: k as f64 * 0.5 + if k >= 8 { 3.0 } else { 0.0 },
                offset: k as f64 * 0.5 + 0.4,
                cents: ev[k].reference_cents,
                voiced_share: 1.0,
            })
            .collect();
        let a = align(&notes, &ev, 0.0);
        assert_eq!(matched_events(&a), (0..16).map(Some).collect::<Vec<_>>());
    }

    #[test]
    fn empty_inputs() {
        let a = align(&[], &events(&[]), 0.0);
        assert!(a.assignments.is_empty() && a.jumps.is_empty());
        let notes = perform(&path(&[(0, 3)]), 0.0, 0.0);
        let a = align(&notes, &[], 0.0);
        assert_eq!(a.assignments, vec![Assignment::Extra; 3]);
    }
}
