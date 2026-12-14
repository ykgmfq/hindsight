//! Note and rest planning and drawing: heads, stems, flags, dots, chords with seconds, rests,
//! grace notes. System-local staff spaces; see `items.rs`.
//!
//! Planning is independent of x: every x here is relative to the element's origin (the left edge
//! of its leftmost head), and the column places the origin.

use super::staff;
use crate::Glyph;
use crate::geom::{PathCmd, Point};
use crate::glyph::STEM_THICKNESS;
use crate::items::{ItemTag, SysBuilder, TagKind};
use hindsight_core::{NoteType, Stem};

/// Natural stem length of a full-size note.
pub(super) const STEM_LEN: f32 = 3.5;
/// Size of grace notes relative to ordinary ones.
pub(super) const GRACE_SCALE: f32 = 0.6;
/// Space between the head zone and a dot, and between dots.
const DOT_GAP: f32 = 0.3;
const DOT_STEP: f32 = 0.55;
/// Distance between an accidental and the head.
pub(super) const ACC_GAP: f32 = 0.2;
pub(super) const ACC_GAP_LEDGER: f32 = 0.55;

/// Where a tie from a head ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TieEnd {
    /// The head at (measure, element, head).
    To(usize, usize, usize),
    /// No written end.
    Unfinished,
}

/// One drawn head.
#[derive(Clone, Debug)]
pub(super) struct HeadPlan {
    /// Index in `NotationElement.heads`.
    pub head: usize,
    pub pos: i32,
    pub y: f32,
    /// Left edge of the glyph relative to the element origin.
    pub dx: f32,
    pub glyph: Glyph,
    pub acc: Option<Glyph>,
    /// Column-relative x of the accidental glyph origin (set by the column).
    pub acc_u: f32,
    /// A tie leaves this head.
    pub tie_out: Option<TieEnd>,
    /// A tie arrives from an earlier measure.
    pub tie_in: Option<usize>,
    /// Direction of the tie (curving up) that starts or ends here.
    pub tie_up: bool,
    /// The head has a note entry (not a continuation).
    pub entry: bool,
}

/// A stem, relative to the element origin.
#[derive(Clone, Copy, Debug)]
pub(super) struct StemPlan {
    pub up: bool,
    /// Centre x.
    pub x: f32,
    pub base: f32,
    /// Natural tip before a beam changes it.
    pub tip: f32,
}

/// A rest glyph.
#[derive(Clone, Copy, Debug)]
pub(super) struct RestPlan {
    pub glyph: Glyph,
    pub y: f32,
    pub w: f32,
}

/// Everything about one element that does not depend on x.
#[derive(Clone, Debug)]
pub(super) struct ElemPlan {
    pub idx: usize,
    pub voice_order: usize,
    pub grace: bool,
    pub scale: f32,
    /// Index into the measure's columns.
    pub col: usize,
    pub rest: Option<RestPlan>,
    /// Heads, lowest first.
    pub heads: Vec<HeadPlan>,
    pub head_w: f32,
    pub stem: Option<StemPlan>,
    pub flag: Option<Glyph>,
    /// Number of flags or beams the note value asks for.
    pub flags: u32,
    pub dots: u32,
    pub dot_ys: Vec<f32>,
    pub dot_x: f32,
    pub ledger_below: Option<i32>,
    pub ledger_above: Option<i32>,
    /// Span of the heads for ledger lines.
    pub ledger_w: f32,
    /// Right extent relative to the origin.
    pub fw: f32,
    /// Shift of the whole element within its column (voice collisions).
    pub shift: f32,
    /// Beam group within the measure.
    pub group: Option<usize>,
    /// Slash through the stem of a grace note.
    pub slash: bool,
    /// Explicit stem from the score.
    pub explicit: Option<Stem>,
    /// Kind of the element's level-1 beam, if the score gives one.
    pub beam1: Option<hindsight_core::BeamKind>,
    /// Vertical shift of a rest that overlaps another voice.
    pub rest_dy: f32,
    /// The note value has a stem (half note or shorter).
    pub has_stem_type: bool,
}

/// Head glyph, whether it has a stem, and the number of flags for a note value.
pub(super) fn type_info(t: NoteType) -> (Glyph, bool, u32) {
    match t {
        NoteType::Breve => (Glyph::NoteheadDoubleWhole, false, 0),
        NoteType::Whole => (Glyph::NoteheadWhole, false, 0),
        NoteType::Half => (Glyph::NoteheadHalf, true, 0),
        NoteType::Quarter => (Glyph::NoteheadBlack, true, 0),
        NoteType::Eighth => (Glyph::NoteheadBlack, true, 1),
        NoteType::N16th => (Glyph::NoteheadBlack, true, 2),
        NoteType::N32nd => (Glyph::NoteheadBlack, true, 3),
        NoteType::N64th => (Glyph::NoteheadBlack, true, 4),
        NoteType::N128th => (Glyph::NoteheadBlack, true, 5),
    }
}

/// The note value of an element: its `note_type`, else derived from the duration.
pub(super) fn note_type_of(el: &hindsight_core::NotationElement) -> NoteType {
    if let Some(t) = el.note_type {
        return t;
    }
    let mut v = el.duration.to_f64();
    if !(v.is_finite() && v > 0.0) {
        return NoteType::Eighth;
    }
    if let Some(t) = el.tuplet
        && t.normal > 0
        && t.actual > 0
    {
        v *= t.actual as f64 / t.normal as f64;
    }
    let dots = el.dots.min(6) as i32;
    let factor = ((1u32 << (dots + 1)) - 1) as f64 / (1u32 << dots) as f64;
    v /= factor;
    const EPS: f64 = 1e-9;
    if v >= 8.0 - EPS {
        NoteType::Breve
    } else if v >= 4.0 - EPS {
        NoteType::Whole
    } else if v >= 2.0 - EPS {
        NoteType::Half
    } else if v >= 1.0 - EPS {
        NoteType::Quarter
    } else if v >= 0.5 - EPS {
        NoteType::Eighth
    } else if v >= 0.25 - EPS {
        NoteType::N16th
    } else if v >= 0.125 - EPS {
        NoteType::N32nd
    } else if v >= 0.0625 - EPS {
        NoteType::N64th
    } else {
        NoteType::N128th
    }
}

/// The rest glyph for a note value; a whole-measure rest always uses the whole rest.
pub(super) fn rest_glyph(t: NoteType, whole_measure: bool) -> Glyph {
    if whole_measure {
        return Glyph::RestWhole;
    }
    match t {
        NoteType::Breve => Glyph::RestDoubleWhole,
        NoteType::Whole => Glyph::RestWhole,
        NoteType::Half => Glyph::RestHalf,
        NoteType::Quarter => Glyph::RestQuarter,
        NoteType::Eighth => Glyph::Rest8th,
        NoteType::N16th => Glyph::Rest16th,
        NoteType::N32nd => Glyph::Rest32nd,
        NoteType::N64th => Glyph::Rest64th,
        NoteType::N128th => Glyph::Rest128th,
    }
}

/// The flag glyph for a number of flags and a stem direction; `None` outside 1 to 5.
fn flag_glyph(flags: u32, up: bool) -> Option<Glyph> {
    Some(match (flags, up) {
        (1, true) => Glyph::Flag8thUp,
        (2, true) => Glyph::Flag16thUp,
        (3, true) => Glyph::Flag32ndUp,
        (4, true) => Glyph::Flag64thUp,
        (5, true) => Glyph::Flag128thUp,
        (1, false) => Glyph::Flag8thDown,
        (2, false) => Glyph::Flag16thDown,
        (3, false) => Glyph::Flag32ndDown,
        (4, false) => Glyph::Flag64thDown,
        (5, false) => Glyph::Flag128thDown,
        _ => return None,
    })
}

/// Stem direction by the middle-line rule: down for the farthest head on or above the middle
/// line, up below it.
pub(super) fn natural_up(poss: &[i32]) -> bool {
    let top = poss.iter().copied().max().unwrap_or(4) - 4;
    let bottom = 4 - poss.iter().copied().min().unwrap_or(4);
    top < bottom
}

impl ElemPlan {
    /// Positions of the heads.
    pub fn poss(&self) -> Vec<i32> {
        self.heads.iter().map(|h| h.pos).collect()
    }

    /// Whether the element has a stem at all (note value and score allow one).
    pub fn wants_stem(&self) -> bool {
        self.rest.is_none() && self.has_stem_type && self.explicit != Some(Stem::None)
    }
}

/// Lays out the glyph parts of a note element relative to its origin. `up` is the stem direction
/// when the element has a stem; `extra_len` lengthens the stem for deep beams.
pub(super) fn geometry(p: &mut ElemPlan, up: Option<bool>, extra_len: f32, slash_room: bool) {
    let scale = p.scale;
    p.stem = None;
    p.flag = None;
    if let Some(r) = p.rest {
        p.head_w = r.w;
        p.fw = r.w;
        if p.dots > 0 {
            p.dot_x = r.w + DOT_GAP;
            p.dot_ys = vec![r.y - 0.5 + 0.0];
            p.fw = p.dot_x + 0.4 + (p.dots - 1) as f32 * DOT_STEP;
        }
        return;
    }
    let n = p.heads.len();
    if n == 0 {
        return;
    }
    let hw = p.head_w * scale;
    let stem_up = up.unwrap_or(true);
    let has_stem = up.is_some();
    // Seconds: from the stem end, a head a step from its neighbour goes to the other side.
    let mut displaced = vec![false; n];
    if has_stem && !stem_up {
        for i in (0..n.saturating_sub(1)).rev() {
            displaced[i] = (p.heads[i + 1].pos - p.heads[i].pos).abs() <= 1 && !displaced[i + 1];
        }
    } else {
        for i in 1..n {
            displaced[i] = (p.heads[i].pos - p.heads[i - 1].pos).abs() <= 1 && !displaced[i - 1];
        }
    }
    let any = displaced.iter().any(|&d| d);
    let left_side = has_stem && !stem_up;
    let nx = if any && left_side { hw } else { 0.0 };
    for (h, &d) in p.heads.iter_mut().zip(&displaced) {
        h.dx = match (d, left_side) {
            (false, _) => nx,
            (true, true) => 0.0,
            (true, false) => hw,
        };
    }
    let heads_right = p.heads.iter().map(|h| h.dx + hw).fold(0.0_f32, f32::max);
    let (lo_pos, hi_pos) = (p.heads[0].pos, p.heads[n - 1].pos);
    p.ledger_below = (lo_pos <= -2).then_some(lo_pos);
    p.ledger_above = (hi_pos >= 10).then_some(hi_pos);
    let mut right = heads_right;
    if has_stem {
        let t = STEM_THICKNESS;
        let low = p.heads[0].y;
        let high = p.heads[n - 1].y;
        let anchor = 0.168 * scale;
        let mut len = if p.grace {
            if slash_room { 3.2 } else { 2.5 }
        } else {
            STEM_LEN
        } + extra_len;
        if p.flags > 0
            && p.group.is_none()
            && let Some(g) = flag_glyph(p.flags, stem_up)
        {
            len = len.max(g.bounds().height * scale + if p.grace { 0.3 } else { 0.25 } + extra_len);
        }
        let (x, base, tip) = if stem_up {
            let tip = (high - len).min(2.0);
            (nx + hw - t / 2.0, low - anchor, tip)
        } else {
            let tip = (low + len).max(2.0);
            (nx + t / 2.0, high + anchor, tip)
        };
        // A flag must clear the ledger lines nearest the staff.
        let flag_h = if p.group.is_none() {
            flag_glyph(p.flags, stem_up).map_or(0.0, |g| g.bounds().height * scale)
        } else {
            0.0
        };
        let tip = if stem_up && p.ledger_below.is_some() && flag_h > 0.0 {
            tip.min(staff::y_of_pos(-2) - 0.15 - flag_h)
        } else if !stem_up && p.ledger_above.is_some() && flag_h > 0.0 {
            tip.max(staff::y_of_pos(10) + 0.15 + flag_h)
        } else {
            tip
        };
        p.stem = Some(StemPlan {
            up: stem_up,
            x,
            base,
            tip,
        });
        right = right.max(x + t / 2.0);
        if p.flags > 0
            && p.group.is_none()
            && let Some(g) = flag_glyph(p.flags, stem_up)
        {
            p.flag = Some(g);
            right = right.max(x - t / 2.0 + g.bounds().width * scale);
        }
    }
    p.dot_ys.clear();
    if p.dots > 0 {
        let mut used: Vec<i32> = Vec::new();
        for h in p.heads.iter().rev() {
            let mut dp = if h.pos % 2 == 0 { h.pos + 1 } else { h.pos };
            while used.contains(&dp) {
                dp -= 2;
            }
            used.push(dp);
            p.dot_ys.push(staff::y_of_pos(dp));
        }
        let base_right = heads_right.max(p.stem.map_or(0.0, |s| s.x + STEM_THICKNESS / 2.0));
        p.dot_x = base_right + DOT_GAP;
        right = right.max(p.dot_x + 0.4 + (p.dots - 1) as f32 * DOT_STEP);
    }
    p.ledger_w = heads_right;
    p.fw = right;
}

/// A rectangle (x0, y0, x1, y1) relative to the element origin.
pub(super) type R4 = (f32, f32, f32, f32);

/// Rectangles the element occupies, for voice collision tests; ledger lines come last.
pub(super) fn footprint(p: &ElemPlan) -> Vec<R4> {
    let mut out = Vec::new();
    let scale = p.scale;
    if let Some(r) = p.rest {
        let b = r.glyph.bounds();
        out.push((
            b.x * scale,
            r.y + b.y * scale,
            (b.x + b.width) * scale,
            r.y + (b.y + b.height) * scale,
        ));
    }
    let hw = p.head_w * scale;
    for h in &p.heads {
        out.push((h.dx, h.y - 0.5 * scale, h.dx + hw, h.y + 0.5 * scale));
    }
    if let Some(s) = p.stem {
        let t = STEM_THICKNESS / 2.0;
        out.push((s.x - t, s.tip.min(s.base), s.x + t, s.tip.max(s.base)));
        if let Some(g) = p.flag {
            let b = g.bounds();
            out.push((
                s.x - t + b.x * scale,
                s.tip + b.y * scale,
                s.x - t + (b.x + b.width) * scale,
                s.tip + (b.y + b.height) * scale,
            ));
        }
    }
    for &y in &p.dot_ys {
        for k in 0..p.dots {
            let x = p.dot_x + k as f32 * DOT_STEP;
            out.push((x, y - 0.2, x + 0.4, y + 0.2));
        }
    }
    let ext = crate::glyph::LEDGER_LINE_EXTENSION * scale;
    let mut ledger = |pos: i32| {
        let y = staff::y_of_pos(pos);
        out.push((-ext, y - 0.1, p.ledger_w + ext, y + 0.1));
    };
    if let Some(lo) = p.ledger_below {
        let mut q = -2;
        while q >= lo {
            ledger(q);
            q -= 2;
        }
    }
    if let Some(hi) = p.ledger_above {
        let mut q = 10;
        while q <= hi {
            ledger(q);
            q += 2;
        }
    }
    out
}

/// Draws an element with its origin at `x`. `tip` replaces the natural stem tip (beams); the
/// flag is drawn only for unbeamed notes. `col_x0` is the column's left edge (accidentals).
#[allow(clippy::too_many_arguments)]
pub(super) fn emit(
    p: &ElemPlan,
    x: f32,
    col_x0: f32,
    tip: Option<f32>,
    measure: usize,
    group: usize,
    b: &mut SysBuilder,
) {
    let scale = p.scale;
    let tag = |k: TagKind| ItemTag::owned(k, measure, p.idx);
    if let Some(r) = p.rest {
        b.glyph(r.glyph, x, r.y, scale, tag(TagKind::Rest));
        for &y in &p.dot_ys {
            for k in 0..p.dots {
                b.glyph(
                    Glyph::AugmentationDot,
                    x + p.dot_x + k as f32 * DOT_STEP,
                    y,
                    1.0,
                    tag(TagKind::Dot),
                );
            }
        }
        return;
    }
    if p.heads.is_empty() {
        return;
    }
    // Ledger lines once per side, spanning all heads of the element.
    if let Some(lo) = p.ledger_below {
        staff::ledger_lines(lo, x, p.ledger_w, scale, measure, p.idx, b);
    }
    if let Some(hi) = p.ledger_above {
        staff::ledger_lines(hi, x, p.ledger_w, scale, measure, p.idx, b);
    }
    for (k, h) in p.heads.iter().enumerate() {
        let mut htag = tag(TagKind::Head);
        htag.head = h.head;
        if let Some(a) = h.acc {
            let mut atag = tag(TagKind::Accidental);
            atag.head = h.head;
            b.glyph(a, col_x0 + h.acc_u, h.y, scale, atag);
        }
        b.glyph(h.glyph, x + h.dx, h.y, scale, htag);
        let _ = k;
    }
    for &y in &p.dot_ys {
        for k in 0..p.dots {
            let mut dtag = tag(TagKind::Dot);
            dtag.head = p.heads.first().map_or(usize::MAX, |h| h.head);
            b.glyph(
                Glyph::AugmentationDot,
                x + p.dot_x + k as f32 * DOT_STEP,
                y,
                1.0,
                dtag,
            );
        }
    }
    if let Some(s) = p.stem {
        let tip_y = tip.unwrap_or(s.tip);
        let mut stag = tag(TagKind::Stem);
        stag.group = group;
        b.line(
            Point {
                x: x + s.x,
                y: s.base,
            },
            Point {
                x: x + s.x,
                y: tip_y,
            },
            STEM_THICKNESS,
            stag,
        );
        if let Some(g) = p.flag {
            b.glyph(
                g,
                x + s.x - STEM_THICKNESS / 2.0,
                tip_y,
                scale,
                tag(TagKind::Flag),
            );
        }
        if p.slash {
            // Across the stem near the heads, clear of the flag and the head.
            let dir = if s.up { 1.0 } else { -1.0 };
            let yc = s.base - dir * 0.9;
            let (dx, dy) = (0.3, 0.25 * dir);
            // Away from the accidental side.
            let cx = x + s.x + if s.up { -0.15 } else { 0.2 };
            let path = vec![
                PathCmd::MoveTo(Point {
                    x: cx - dx,
                    y: yc + dy,
                }),
                PathCmd::LineTo(Point {
                    x: cx + dx,
                    y: yc - dy,
                }),
            ];
            b.stroke(path, 0.16, tag(TagKind::GraceSlash));
        }
    }
}
