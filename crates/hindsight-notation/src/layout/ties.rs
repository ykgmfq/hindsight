//! Ties: pairing across measures, and drawing as crescents. A tie that crosses a barline or a
//! system break is drawn as two halves that stop short of the barline.
//! System-local staff spaces.

use super::columns::MeasurePlan;
use super::notes::{ElemPlan, TieEnd};
use crate::geom::{PathCmd, Point};
use crate::glyph::{TIE_ENDPOINT_THICKNESS, TIE_MIDPOINT_THICKNESS};
use crate::items::{ItemTag, SysBuilder, TagKind};
use hindsight_core::Step;
use std::collections::BTreeMap;

/// Distance of a tie's ends from the head.
const END_GAP: f32 = 0.1;
/// Distance of a half tie from the barline.
const BAR_GAP: f32 = 0.3;
/// Length of a tie without a written end.
const OPEN_LEN: f32 = 2.0;
/// Space between the head edge and the tie's ends.
const Y_GAP: f32 = 0.05;

/// Whether the tie of head `k` curves up: away from the stem, the outer heads of a chord outward.
fn tie_up(p: &ElemPlan, k: usize) -> bool {
    let n = p.heads.len();
    if n >= 2 && k == n - 1 {
        return true;
    }
    if n >= 2 && k == 0 {
        return false;
    }
    match p.stem {
        Some(s) => !s.up,
        None => p.heads.get(k).is_some_and(|h| h.pos >= 4),
    }
}

/// The index of a step, C = 0.
fn step_index(s: Step) -> u8 {
    match s {
        Step::C => 0,
        Step::D => 1,
        Step::E => 2,
        Step::F => 3,
        Step::G => 4,
        Step::A => 5,
        Step::B => 6,
    }
}

/// Pairs tie starts with their stops across all measures (same voice, same written pitch), and
/// sets each tie's direction.
pub(super) fn pair(plans: &mut [MeasurePlan<'_>]) {
    for mp in plans.iter_mut() {
        for p in mp.elems.iter_mut() {
            for k in 0..p.heads.len() {
                let up = tie_up(p, k);
                p.heads[k].tie_up = up;
            }
        }
    }
    /// Identifies a tied pitch: voice, step, alteration and octave.
    type Key<'a> = (&'a str, u8, i32, i32);
    // The pending start of each (voice, pitch).
    let mut pending: BTreeMap<Key<'_>, (usize, usize, usize)> = BTreeMap::new();
    for mi in 0..plans.len() {
        let m = plans[mi].m;
        for (ei, el) in m.elements.iter().enumerate() {
            for (hi, h) in el.heads.iter().enumerate() {
                let key: Key<'_> = (
                    &el.voice,
                    step_index(h.written.step),
                    h.written.alter,
                    h.written.octave,
                );
                if h.tie_stop
                    && let Some((sm, se, sh)) = pending.remove(&key)
                {
                    let start_up = plans[sm].elems[se]
                        .heads
                        .iter()
                        .find(|x| x.head == sh)
                        .map(|x| x.tie_up);
                    if let Some(x) = plans[sm].elems[se].heads.iter_mut().find(|x| x.head == sh) {
                        x.tie_out = Some(TieEnd::To(mi, ei, hi));
                    }
                    if let Some(x) = plans[mi].elems[ei].heads.iter_mut().find(|x| x.head == hi) {
                        x.tie_in = Some(sm);
                        x.tie_up = start_up.unwrap_or(x.tie_up);
                    }
                }
                if h.tie_start {
                    pending.insert(key, (mi, ei, hi));
                }
            }
        }
    }
}

/// Positions of a measure in its system.
pub(super) struct MeasureGeom {
    /// Start of the measure's core (after changes at its start).
    pub core_start: f32,
    /// Left edge of the right barline.
    pub x1: f32,
    /// Origin x of every element, and left x of every column.
    pub xs: Vec<f32>,
    pub col_x0: Vec<f32>,
}

/// The crescent between two points, curving up or down.
pub(super) fn tie_path(x0: f32, y0: f32, x1: f32, y1: f32, up: bool) -> Vec<PathCmd> {
    let len = (x1 - x0).max(0.1);
    let dir = if up { -1.0 } else { 1.0 };
    let depth = (0.2 + 0.12 * len).clamp(0.35, 1.0);
    let inner = (depth - TIE_MIDPOINT_THICKNESS).max(0.05);
    let (h_out, h_in) = (depth / 0.75, inner / 0.75);
    let (a, b) = (x0 + len / 3.0, x1 - len / 3.0);
    let e = TIE_ENDPOINT_THICKNESS / 2.0;
    let p = |x: f32, y: f32| Point { x, y };
    vec![
        PathCmd::MoveTo(p(x0, y0 - dir * e)),
        PathCmd::CubicTo(
            p(a, y0 + dir * h_out),
            p(b, y1 + dir * h_out),
            p(x1, y1 - dir * e),
        ),
        PathCmd::LineTo(p(x1, y1 + dir * e)),
        PathCmd::CubicTo(
            p(b, y1 + dir * h_in),
            p(a, y0 + dir * h_in),
            p(x0, y0 + dir * e),
        ),
        PathCmd::Close,
    ]
}

/// Draws the ties that leave or arrive in one measure.
pub(super) fn emit(mp: &MeasurePlan<'_>, g: &MeasureGeom, b: &mut SysBuilder) {
    for p in &mp.elems {
        let x = g.xs[p.idx];
        let col_has_acc = |c: usize| {
            mp.cols.get(c).is_some_and(|col| {
                col.elems
                    .iter()
                    .any(|&i| mp.elems[i].heads.iter().any(|h| h.acc.is_some()))
            })
        };
        for h in &p.heads {
            let dir = if h.tie_up { -1.0 } else { 1.0 };
            let y = h.y + dir * (0.5 * p.scale + Y_GAP);
            let mut tag = ItemTag::owned(TagKind::Tie, mp.index, p.idx);
            tag.head = h.head;
            if let Some(end) = h.tie_out {
                let mut sx = x + h.dx + p.head_w * p.scale;
                if h.tie_up && p.dots > 0 {
                    sx = sx.max(x + p.dot_x + 0.4 + (p.dots - 1) as f32 * 0.55);
                }
                sx += END_GAP;
                let (ex, ey) =
                    match end {
                        TieEnd::Unfinished => (sx + OPEN_LEN, y),
                        TieEnd::To(m2, e2, h2) if m2 == mp.index => {
                            match mp.elems.get(e2).and_then(|q| {
                                q.heads.iter().find(|x| x.head == h2).map(|hh| (q, hh))
                            }) {
                                Some((q, hh)) => {
                                    let ex = if col_has_acc(q.col) {
                                        g.col_x0.get(q.col).copied().unwrap_or(g.xs[e2])
                                    } else {
                                        g.xs[e2] + hh.dx
                                    } - END_GAP;
                                    (ex, hh.y + dir * (0.5 * q.scale + Y_GAP))
                                }
                                None => (sx + OPEN_LEN, y),
                            }
                        }
                        TieEnd::To(..) => (g.x1 - BAR_GAP, y),
                    };
                if ex - sx > 0.2 {
                    let ey = if matches!(end, TieEnd::To(m2, ..) if m2 == mp.index) {
                        ey
                    } else {
                        y
                    };
                    b.fill(tie_path(sx, y, ex, ey, h.tie_up), tag);
                }
            }
            if let Some(from) = h.tie_in
                && from != mp.index
            {
                let sx = g.core_start + 0.15;
                let ex = if col_has_acc(p.col) {
                    g.col_x0.get(p.col).copied().unwrap_or(x)
                } else {
                    x + h.dx
                } - END_GAP;
                if ex - sx > 0.2 {
                    b.fill(tie_path(sx, y, ex, y, h.tie_up), tag);
                }
            }
        }
    }
}
