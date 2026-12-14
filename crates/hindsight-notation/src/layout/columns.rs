//! Time columns and measure plans: what each measure needs in width, independent of where on
//! the page it lands. System-local staff spaces; see `items.rs`.

use super::beams::{self, BeamGroup, TupletGroup};
use super::context::Context;
use super::markings;
use super::notes::{self, ElemPlan, HeadPlan, RestPlan, TieEnd};
use super::staff;
use crate::detmath;
use crate::glyph::LEDGER_LINE_EXTENSION;
use hindsight_core::{
    Barline, Clef, ElementKind, NotationElement, NotationMeasure, Rational, TimeSignature,
};
use std::collections::BTreeMap;

/// Least gap between the content of two columns.
pub(super) const GAP_MIN: f32 = 0.5;
const GAP_GRACE: f32 = 0.3;
/// Gap after a column with a tie leaving it, and with an unfinished tie.
const GAP_TIE: f32 = 1.4;
const GAP_TIE_OPEN: f32 = 2.4;
/// Gap that leaves room for a "+" with clearance on both sides, and the width of the widest mark.
const GAP_PLUS: f32 = 1.5;
const MARK_WIDTH: f32 = 1.2;
/// Space before the first column of a measure, and when a tie arrives from before.
pub(super) const LEAD: f32 = 0.8;
const LEAD_TIE: f32 = 1.8;
/// Width of an empty measure or one with a centred rest.
pub(super) const EMPTY_WIDTH: f32 = 4.0;
/// Vertical gap between accidentals of one stack, and horizontal between stack columns.
const ACC_COL_GAP: f32 = 0.15;
const ACC_V_GAP: f32 = 0.1;
/// Voice collisions: margin and step of a shift.
const COLLIDE_MARGIN: f32 = 0.08;
const SHIFT_STEP: f32 = 0.6;
/// Ideal space of a sixteenth, in staff spaces, and the clamp.
const SPACE_16TH: f32 = 1.2;
/// Duration of a sixteenth in quarter notes.
const D_MIN: f64 = 0.25;

/// What a time column holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ColKind {
    /// A clef, key or time change inside the measure.
    Attr,
    Grace,
    Main,
}

/// A change drawn inside the measure or at its start.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct AttrChange {
    pub clef: Option<Clef>,
    /// New key and the key before it.
    pub key: Option<(i32, i32)>,
    pub time: Option<TimeSignature>,
}

impl AttrChange {
    /// Whether nothing changes.
    pub fn is_empty(&self) -> bool {
        self.clef.is_none() && self.key.is_none() && self.time.is_none()
    }

    /// Width of the signs that announce the change.
    pub fn width(&self) -> f32 {
        let mut w = 0.0;
        if let Some(c) = &self.clef {
            w += staff::clef_width(c, true);
        }
        if let Some((k, p)) = self.key {
            w += staff::key_width(k, Some(p));
        }
        if let Some(t) = &self.time {
            w += staff::time_width(t);
        }
        w
    }
}

/// One time column.
#[derive(Clone, Debug)]
pub(super) struct Col {
    pub kind: ColKind,
    pub offset: Rational,
    pub elems: Vec<usize>,
    pub attr: Option<AttrChange>,
    /// Left of the heads relative to the column's left edge (accidentals and padding before).
    pub head_u: f32,
    /// Content width.
    pub cw: f32,
    /// Least gap after the content.
    pub gap: f32,
    /// Ideal advance (content, gap and spacing).
    pub ideal: f32,
    /// Non-continuation heads.
    pub heads: usize,
    /// Final advance and left edge, set by the system.
    pub adv: f32,
    pub x0: f32,
}

impl Col {
    /// Least advance to the next column: content plus the least gap.
    pub fn min_adv(&self) -> f32 {
        self.cw + self.gap
    }
}

/// Everything about a measure that does not depend on its place.
pub(super) struct MeasurePlan<'a> {
    pub m: &'a NotationMeasure,
    pub index: usize,
    /// Clef, key and time in force at the measure start (after its own attributes).
    pub clef: Clef,
    pub key: i32,
    pub time: Option<TimeSignature>,
    /// Changes at the measure start against the measure before.
    pub chg: AttrChange,
    pub elems: Vec<ElemPlan>,
    pub cols: Vec<Col>,
    pub groups: Vec<BeamGroup>,
    pub tuplets: Vec<TupletGroup>,
    /// Only whole-measure rests: centred in the measure.
    pub centered: bool,
    /// Lead before the first column.
    pub lead: f32,
    /// Natural width of the measure's core (lead and columns, at least `EMPTY_WIDTH`).
    pub core_w: f32,
}

impl MeasurePlan<'_> {
    /// Width taken by changes at the measure start.
    pub fn attr_w(&self) -> f32 {
        self.chg.width()
    }
    /// The barline at the start of the measure, if the score gives one.
    pub fn left(&self) -> Option<&Barline> {
        self.m.barline_left.as_ref()
    }

    /// The barline at the end of the measure, if the score gives one.
    pub fn right(&self) -> Option<&Barline> {
        self.m.barline_right.as_ref()
    }
}

/// A rational as a float.
fn f64_of(r: Rational) -> f64 {
    r.to_f64()
}

/// Plans the elements and columns of a measure, advancing `ctx` through its attributes.
pub(super) fn plan_measure<'a>(
    m: &'a NotationMeasure,
    ctx: &mut Context,
    reserve: bool,
) -> MeasurePlan<'a> {
    let (prev_clef, prev_key, prev_time) = (ctx.clef, ctx.key, ctx.time);
    if let Some(a) = &m.attributes {
        ctx.apply(a);
    }
    let chg = AttrChange {
        clef: (ctx.clef != prev_clef).then_some(ctx.clef),
        key: (ctx.key != prev_key).then_some((ctx.key, prev_key)),
        time: if ctx.time != prev_time {
            ctx.time
        } else {
            None
        },
    };
    let clef = ctx.clef;
    let key = ctx.key;
    let time = ctx.time;
    ctx.start_measure();

    // Voices in order of first appearance.
    let mut voices: Vec<&str> = Vec::new();
    for el in &m.elements {
        if !voices.contains(&el.voice.as_str()) {
            voices.push(&el.voice);
        }
    }
    let note_voices = voices
        .iter()
        .filter(|v| {
            m.elements
                .iter()
                .any(|e| e.voice == **v && e.kind == ElementKind::Chord)
        })
        .count();
    let two_voices = note_voices >= 2;

    let mut mids: Vec<usize> = (0..m.mid_attributes.len()).collect();
    mids.sort_by_key(|&k| (m.mid_attributes[k].offset, k));
    let mut next_mid = 0;
    let mut attr_cols: Vec<(Rational, AttrChange)> = Vec::new();
    let mut take_mids = |ctx: &mut Context, upto: Option<Rational>| {
        while let Some(&k) = mids.get(next_mid) {
            let mid = &m.mid_attributes[k];
            if upto.is_some_and(|o| mid.offset > o) {
                break;
            }
            let (c0, k0, t0) = (ctx.clef, ctx.key, ctx.time);
            ctx.apply(&mid.attributes);
            let ch = AttrChange {
                clef: (ctx.clef != c0).then_some(ctx.clef),
                key: (ctx.key != k0).then_some((ctx.key, k0)),
                time: if ctx.time != t0 { ctx.time } else { None },
            };
            if !ch.is_empty() {
                attr_cols.push((mid.offset, ch));
            }
            next_mid += 1;
        }
    };

    let mut plans: Vec<ElemPlan> = Vec::with_capacity(m.elements.len());
    for (i, el) in m.elements.iter().enumerate() {
        take_mids(ctx, Some(el.offset));
        let voice_order = voices.iter().position(|v| *v == el.voice).unwrap_or(0);
        plans.push(draft(i, el, voice_order, ctx));
    }
    take_mids(ctx, None);

    // Rests of overlapping voices move apart.
    let spans: Vec<(f64, f64, usize)> = plans
        .iter()
        .zip(&m.elements)
        .map(|(p, el)| {
            let s = f64_of(el.offset);
            (s, s + f64_of(el.duration).max(0.0), p.voice_order)
        })
        .collect();
    let rest_dys: Vec<f32> = plans
        .iter()
        .zip(&spans)
        .map(|(p, &(s, e, vo))| {
            if p.rest.is_none() {
                return 0.0;
            }
            let hit = spans.iter().enumerate().any(|(j, &(s2, e2, vo2))| {
                let _ = j;
                vo2 != vo
                    && if e2 > s2 {
                        s2 < e.max(s + 1e-9) && e2 > s
                    } else {
                        s2 >= s && s2 < e.max(s + 1e-9)
                    }
            });
            if !hit {
                0.0
            } else if vo % 2 == 0 {
                -2.0
            } else {
                2.0
            }
        })
        .collect();
    for (p, dy) in plans.iter_mut().zip(&rest_dys) {
        if let Some(r) = &mut p.rest {
            r.y += dy;
            p.rest_dy = *dy;
        }
    }

    let groups = beams::form_groups(m, &plans, two_voices);
    for (g, grp) in groups.iter().enumerate() {
        for &i in &grp.members {
            plans[i].group = Some(g);
        }
    }
    for p in plans.iter_mut() {
        let up = match p.group {
            Some(g) => Some(groups[g].up),
            None if p.wants_stem() => beams::own_dir(p, two_voices),
            None => None,
        };
        let slash = p.slash;
        notes::geometry(p, up, 0.0, slash);
    }
    let tuplets = beams::form_tuplets(m, &plans);

    let centered = !m.elements.is_empty()
        && m.elements
            .iter()
            .all(|e| e.kind == ElementKind::Rest && e.whole_measure);
    let mut cols = build_columns(m, &mut plans, attr_cols, centered, reserve);
    for c in &mut cols {
        c.adv = c.cw + c.gap;
    }
    let mut mp = MeasurePlan {
        m,
        index: m.index,
        clef,
        key,
        time,
        chg,
        elems: plans,
        cols,
        groups,
        tuplets,
        centered,
        lead: LEAD,
        core_w: EMPTY_WIDTH,
    };
    finalize(&mut mp, reserve);
    mp
}

/// An element's plan before geometry.
fn draft(i: usize, el: &NotationElement, voice_order: usize, ctx: &mut Context) -> ElemPlan {
    let t = notes::note_type_of(el);
    let (head_glyph, has_stem_type, flags) = notes::type_info(t);
    let grace = el.grace.is_some();
    let scale = if grace { notes::GRACE_SCALE } else { 1.0 };
    let is_rest = el.kind == ElementKind::Rest || el.heads.is_empty();
    let mut heads: Vec<HeadPlan> = Vec::new();
    let mut rest = None;
    if is_rest {
        let g = notes::rest_glyph(t, is_rest && el.whole_measure);
        let b = g.bounds();
        rest = Some(RestPlan {
            glyph: g,
            y: match g {
                crate::Glyph::RestWhole | crate::Glyph::RestDoubleWhole => 1.0,
                _ => 2.0,
            },
            w: (b.x + b.width) * scale,
        });
    } else {
        for (hi, h) in el.heads.iter().enumerate() {
            // Clamped so that absurd pitches cannot make a long ledger-line loop.
            // Under a treble 8vb clef the octave sign shifts the staff position, so a written G3
            // sits where G4 sits in a plain treble clef and reads as written.
            let pos = staff::staff_position(&ctx.clef, &h.written).clamp(-40, 50);
            let acc = ctx.accidental_for(h);
            heads.push(HeadPlan {
                head: hi,
                pos,
                y: staff::y_of_pos(pos),
                dx: 0.0,
                glyph: head_glyph,
                acc,
                acc_u: 0.0,
                tie_out: h.tie_start.then_some(TieEnd::Unfinished),
                tie_in: None,
                tie_up: false,
                entry: !h.continuation,
            });
        }
        heads.sort_by_key(|h| (h.pos, h.head));
    }
    let head_w = if is_rest {
        rest.map_or(0.0, |r| r.w / scale)
    } else {
        head_glyph.bounds().width
    };
    ElemPlan {
        idx: i,
        voice_order,
        grace,
        scale,
        col: 0,
        rest,
        heads,
        head_w,
        stem: None,
        flag: None,
        flags,
        dots: el.dots.min(4),
        dot_ys: Vec::new(),
        dot_x: 0.0,
        ledger_below: None,
        ledger_above: None,
        ledger_w: 0.0,
        fw: 0.0,
        shift: 0.0,
        group: None,
        slash: grace && el.grace.is_some_and(|g| g.slash),
        explicit: el.stem,
        beam1: el.beams.iter().find(|b| b.level == 1).map(|b| b.kind),
        rest_dy: 0.0,
        has_stem_type,
    }
}

/// A box as (left, top, right, bottom).
type Rect4 = (f32, f32, f32, f32);

/// Whether two boxes come closer than `margin`.
fn overlap(a: &Rect4, b: &Rect4, margin: f32) -> bool {
    a.0 < b.2 + margin && b.0 < a.2 + margin && a.1 < b.3 + margin && b.1 < a.3 + margin
}

/// Groups the elements and mid-measure changes of a measure into time columns, in order.
fn build_columns(
    m: &NotationMeasure,
    plans: &mut [ElemPlan],
    attrs: Vec<(Rational, AttrChange)>,
    centered: bool,
    reserve: bool,
) -> Vec<Col> {
    let mut groups: BTreeMap<(Rational, u8, usize), Vec<usize>> = BTreeMap::new();
    let mut attr_of: BTreeMap<(Rational, u8, usize), AttrChange> = BTreeMap::new();
    for (k, (o, a)) in attrs.into_iter().enumerate() {
        groups.insert((o, 0, k), Vec::new());
        attr_of.insert((o, 0, k), a);
    }
    for (i, el) in m.elements.iter().enumerate() {
        let key = if centered {
            (Rational::new(0, 1), 2, 0)
        } else if plans[i].grace {
            (el.offset, 1, i)
        } else {
            (el.offset, 2, 0)
        };
        groups.entry(key).or_default().push(i);
    }
    let mut cols = Vec::with_capacity(groups.len());
    for (key, elems) in groups {
        let (offset, rank, _) = key;
        let c = cols.len();
        for &i in &elems {
            plans[i].col = c;
        }
        if rank == 0 {
            let a = attr_of.remove(&key);
            let cw = a.as_ref().map_or(0.0, AttrChange::width);
            cols.push(Col {
                kind: ColKind::Attr,
                offset,
                elems,
                attr: a,
                head_u: 0.0,
                cw,
                gap: GAP_GRACE,
                ideal: 0.0,
                heads: 0,
                adv: 0.0,
                x0: 0.0,
            });
            continue;
        }
        let kind = if rank == 1 {
            ColKind::Grace
        } else {
            ColKind::Main
        };
        cols.push(element_column(m, plans, offset, kind, elems, reserve));
    }
    cols
}

/// Measures one column of elements: shifts colliding voices apart and stacks accidentals.
fn element_column(
    m: &NotationMeasure,
    plans: &mut [ElemPlan],
    offset: Rational,
    kind: ColKind,
    elems: Vec<usize>,
    reserve: bool,
) -> Col {
    // Voices that collide move right, one after the other.
    let mut placed: Vec<Rect4> = Vec::new();
    for &i in &elems {
        let foot: Vec<Rect4> = notes::footprint(&plans[i]);
        let mut s = 0.0_f32;
        for _ in 0..12 {
            let hit = foot.iter().any(|f| {
                let f = (f.0 + s, f.1, f.2 + s, f.3);
                placed.iter().any(|p| overlap(&f, p, COLLIDE_MARGIN))
            });
            if !hit {
                break;
            }
            s += SHIFT_STEP;
        }
        plans[i].shift = s;
        placed.extend(foot.iter().map(|f| (f.0 + s, f.1, f.2 + s, f.3)));
    }
    let has_ledger = elems
        .iter()
        .any(|&i| plans[i].ledger_below.is_some() || plans[i].ledger_above.is_some());
    let heads: usize = elems
        .iter()
        .map(|&i| plans[i].heads.iter().filter(|h| h.entry).count())
        .sum();

    // Accidentals in stacks, the topmost nearest the heads.
    /// An accidental waiting for a stack.
    struct Acc {
        elem: usize,
        head: usize,
        pos: i32,
        lo: f32,
        hi: f32,
        right: f32,
    }
    let mut accs: Vec<Acc> = Vec::new();
    for &i in &elems {
        let p = &plans[i];
        for (k, h) in p.heads.iter().enumerate() {
            if let Some(g) = h.acc {
                let b = g.bounds();
                accs.push(Acc {
                    elem: i,
                    head: k,
                    pos: h.pos,
                    lo: h.y + b.y * p.scale - ACC_V_GAP,
                    hi: h.y + (b.y + b.height) * p.scale + ACC_V_GAP,
                    right: (b.x + b.width) * p.scale,
                });
            }
        }
    }
    accs.sort_by_key(|a| (std::cmp::Reverse(a.pos), a.elem, a.head));
    let mut stacks: Vec<Vec<usize>> = Vec::new();
    for (n, a) in accs.iter().enumerate() {
        let slot = stacks
            .iter()
            .position(|st| st.iter().all(|&o| accs[o].hi <= a.lo || a.hi <= accs[o].lo));
        match slot {
            Some(s) => stacks[s].push(n),
            None => stacks.push(vec![n]),
        }
    }
    let widths: Vec<f32> = stacks
        .iter()
        .map(|st| st.iter().map(|&n| accs[n].right).fold(0.0, f32::max))
        .collect();
    let acc_gap = if has_ledger {
        notes::ACC_GAP_LEDGER
    } else {
        notes::ACC_GAP
    };
    let acc_total = if stacks.is_empty() {
        0.0
    } else {
        acc_gap + widths.iter().sum::<f32>() + ACC_COL_GAP * (stacks.len() - 1) as f32
    };

    // Left pad: ledger lines and string numerals reach left of the heads.
    let mut pad = 0.0_f32;
    let mut right = 0.0_f32;
    for &i in &elems {
        let p = &plans[i];
        let ledger = p.ledger_below.is_some() || p.ledger_above.is_some();
        let ext = LEDGER_LINE_EXTENSION * p.scale;
        if ledger {
            pad = pad.max(ext - p.shift);
            right = right.max(p.shift + p.ledger_w + ext);
        }
        right = right.max(p.shift + p.fw);
        for h in p.heads.iter().filter(|h| h.entry) {
            if let Some(w) = markings::text_width(&m.elements[i].heads[h.head]) {
                let cx = p.shift + h.dx + p.head_w * p.scale / 2.0;
                pad = pad.max(w / 2.0 - cx);
                right = right.max(cx + w / 2.0);
            }
        }
    }
    let head_u = acc_total.max(pad).max(0.0);
    let mut cw = head_u + right;
    if reserve && heads > 0 {
        cw = cw.max(MARK_WIDTH);
    }
    // Accidental positions, right-aligned to the heads.
    let mut edge = head_u - acc_gap;
    for (s, st) in stacks.iter().enumerate() {
        let w = widths[s];
        for &n in st {
            let a = &accs[n];
            plans[a.elem].heads[a.head].acc_u = edge - a.right;
        }
        edge -= w + ACC_COL_GAP;
    }
    Col {
        kind,
        offset,
        elems,
        attr: None,
        head_u,
        cw,
        gap: if kind == ColKind::Grace {
            GAP_GRACE
        } else {
            GAP_MIN
        },
        ideal: 0.0,
        heads,
        adv: 0.0,
        x0: 0.0,
    }
}

/// Ideal space after a column of time distance `d` quarter notes.
pub(super) fn ideal_space(d: f64) -> f32 {
    if d.is_finite() && d > 0.0 {
        (SPACE_16TH as f64 + detmath::log2(d / D_MIN)).max(SPACE_16TH as f64) as f32
    } else {
        SPACE_16TH
    }
}

/// Gaps, ideal spacing and the measure's natural width, once ties are known.
pub(super) fn finalize(mp: &mut MeasurePlan<'_>, reserve: bool) {
    let measure_end =
        mp.m.elements
            .iter()
            .map(|e| f64_of(e.offset) + f64_of(e.duration).max(0.0))
            .fold(0.0_f64, f64::max);
    let mut tie_lead = false;
    for ci in 0..mp.cols.len() {
        let col = &mut mp.cols[ci];
        if col.kind == ColKind::Attr {
            col.ideal = col.cw + col.gap;
            continue;
        }
        let mut gap = if col.kind == ColKind::Grace {
            GAP_GRACE
        } else {
            GAP_MIN
        };
        for &i in &col.elems {
            for h in mp.elems[i]
                .heads
                .iter()
                .filter(|h| h.entry || h.tie_out.is_some())
            {
                match h.tie_out {
                    Some(TieEnd::Unfinished) => gap = gap.max(GAP_TIE_OPEN),
                    Some(TieEnd::To(..)) => gap = gap.max(GAP_TIE),
                    None => {}
                }
            }
        }
        if reserve && col.heads > 0 {
            gap = gap.max(GAP_PLUS);
        }
        col.gap = gap;
    }
    // Ideal spacing by the time to the next column.
    let n = mp.cols.len();
    for ci in 0..n {
        if mp.cols[ci].kind == ColKind::Attr {
            continue;
        }
        let min_adv = mp.cols[ci].min_adv();
        if mp.cols[ci].kind == ColKind::Grace {
            mp.cols[ci].ideal = min_adv;
            continue;
        }
        let here = f64_of(mp.cols[ci].offset);
        let next = mp.cols[ci + 1..]
            .iter()
            .find(|c| c.kind != ColKind::Attr && f64_of(c.offset) > here)
            .map(|c| f64_of(c.offset));
        let d = next.unwrap_or(measure_end) - here;
        mp.cols[ci].ideal = min_adv.max(ideal_space(d));
    }
    if let Some(first) = mp.cols.iter().find(|c| c.kind != ColKind::Attr) {
        for &i in &first.elems {
            if mp.elems[i].heads.iter().any(|h| h.tie_in.is_some()) {
                tie_lead = true;
            }
        }
    }
    mp.lead = if tie_lead { LEAD_TIE } else { LEAD };
    let sum: f32 = mp.cols.iter().map(|c| c.ideal).sum();
    mp.core_w = (mp.lead + sum).max(EMPTY_WIDTH);
    for c in &mut mp.cols {
        c.adv = c.ideal;
    }
}
