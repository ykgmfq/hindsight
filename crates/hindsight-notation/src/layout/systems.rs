//! Systems: greedy breaking, justification, x placement and the drawing of one system's items.
//! System-local staff spaces; see `items.rs`.

use super::barlines::{self, EndingPart};
use super::beams;
use super::columns::{ColKind, MeasurePlan};
use super::markings::{self, MarkReq};
use super::notes;
use super::skyline::Skyline;
use super::staff;
use super::text;
use super::ties::{self, MeasureGeom};
use super::{ColPrivate, MeasurePrivate};
use crate::geom::Rect;
use crate::items::{ItemTag, SysBuilder, TagKind};
use crate::marks::{RESERVE_ABOVE, RESERVE_BELOW, RING_HALF, RING_PAD};
use crate::{Align, Role};
use hindsight_core::{EndingType, Rational};

/// Space before the clef.
pub(super) const MARGIN: f32 = 0.5;
/// Size of a measure number and gap above things.
const NUMBER_SIZE: f32 = 1.2;
const GAP: f32 = 0.3;
/// Half the widest tier-4 mark.
const MARK_HALF_W: f32 = 0.6;
/// Height of a jump lane.
pub(super) const LANE_HEIGHT: f32 = 1.86;
pub(super) const LANES: f32 = 2.0;

/// The measures of one system and its natural width.
pub(super) struct SysSpec {
    pub first: usize,
    pub last: usize,
    pub natural: f32,
}

/// Width of what precedes the first measure's content when measure `i` starts a system.
fn start_width(plans: &[MeasurePlan<'_>], i: usize) -> f32 {
    let p = &plans[i];
    let prev_key = if i == 0 {
        None
    } else {
        p.chg.key.map(|(_, k)| k)
    };
    let mut w = MARGIN + staff::clef_width(&p.clef, false) + staff::key_width(p.key, prev_key);
    if let Some(t) = start_time(plans, i) {
        w += staff::time_width(&t);
    }
    w + barlines::start_width(p.left())
}

/// The time signature to draw at the start of a system that begins with measure `i`: the one in
/// force for the first measure, a changed one otherwise.
fn start_time(plans: &[MeasurePlan<'_>], i: usize) -> Option<hindsight_core::TimeSignature> {
    if i == 0 {
        plans[i].time
    } else {
        plans[i].chg.time
    }
}

/// Width of the barline that ends a system with measure `i`.
fn end_width(plans: &[MeasurePlan<'_>], i: usize) -> f32 {
    barlines::boundary_width(plans[i].right(), None)
}

/// Width added to a system by appending measure `k`: the barline before it, its changes and its
/// core.
fn add_width(plans: &[MeasurePlan<'_>], k: usize) -> f32 {
    barlines::boundary_width(plans[k - 1].right(), plans[k].left())
        + plans[k].attr_w()
        + plans[k].core_w
}

/// Fills systems greedily up to `width` staff spaces.
pub(super) fn break_systems(plans: &[MeasurePlan<'_>], width: f32) -> Vec<SysSpec> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < plans.len() {
        let mut total = start_width(plans, i) + plans[i].core_w + end_width(plans, i);
        let mut j = i + 1;
        while j < plans.len() {
            let t = total - end_width(plans, j - 1) + add_width(plans, j) + end_width(plans, j);
            if t > width {
                break;
            }
            total = t;
            j += 1;
        }
        out.push(SysSpec {
            first: i,
            last: j,
            natural: total,
        });
        i = j;
    }
    out
}

/// Adds an item to a skyline. Glyphs enter by their bounding box (cheap, and slightly cautious);
/// everything else by its outline.
pub(super) fn sky_add(sky: &mut Skyline, item: &crate::Item) {
    match item {
        crate::Item::Glyph { .. } => {
            if let Some(r) = crate::items::item_bounds(item) {
                sky.add_rect(r.x, r.x + r.width, r.y, r.y + r.height);
            }
        }
        _ => sky.add_item(item),
    }
}

/// An ending bracket's state at one measure.
#[derive(Clone, Debug)]
pub(super) struct EndInfo {
    id: usize,
    numbers: Vec<u32>,
    starts_here: bool,
    ends_here: bool,
    kind: EndingType,
}

/// For every measure, the ending bracket it lies under.
pub(super) fn ending_info(plans: &[MeasurePlan<'_>]) -> Vec<Option<EndInfo>> {
    let mut out = vec![None; plans.len()];
    let mut open: Option<(usize, Vec<u32>)> = None;
    let mut next_id = 0;
    for (i, p) in plans.iter().enumerate() {
        let mut starts = false;
        if let Some(e) = p.left().and_then(|b| b.ending.as_ref())
            && e.kind == EndingType::Start
        {
            open = Some((next_id, e.numbers.clone()));
            next_id += 1;
            starts = true;
        }
        let Some((id, numbers)) = open.clone() else {
            continue;
        };
        let right = p
            .right()
            .and_then(|b| b.ending.as_ref())
            .map(|e| e.kind)
            .filter(|k| *k != EndingType::Start);
        let next_starts = plans.get(i + 1).is_some_and(|n| {
            n.left()
                .and_then(|b| b.ending.as_ref())
                .is_some_and(|e| e.kind == EndingType::Start)
        });
        let ends = right.is_some() || next_starts || i + 1 == plans.len();
        out[i] = Some(EndInfo {
            id,
            numbers,
            starts_here: starts,
            ends_here: ends,
            kind: right.unwrap_or(EndingType::Discontinue),
        });
        if ends {
            open = None;
        }
    }
    out
}

/// Box `[x0, y0, x1, y1]` of the ring `draw_marks` puts around a head and its accidental.
fn ring_box(d: &NoteDraw) -> [f32; 4] {
    let r = d.acc_rect.map_or(d.rect, |a| d.rect.union(&a));
    let (cx, cy) = (r.x + r.width / 2.0, r.y + r.height / 2.0);
    let (rx, ry) = (r.width / 2.0 + RING_PAD, r.height / 2.0 + RING_PAD);
    [
        cx - rx - RING_HALF,
        cy - ry - RING_HALF,
        cx + rx + RING_HALF,
        cy + ry + RING_HALF,
    ]
}

/// One drawn note, before entries are made.
pub(super) struct NoteDraw {
    pub note_id: String,
    pub measure_index: usize,
    pub element: usize,
    pub head: usize,
    pub offset: Rational,
    pub grace: bool,
    pub voice_order: usize,
    pub pitch: i32,
    pub pos: i32,
    pub col: usize,
    pub rect: Rect,
    pub acc_rect: Option<Rect>,
    pub cx: f32,
}

/// A finished system in local staff spaces.
pub(super) struct Built {
    pub b: SysBuilder,
    pub width: f32,
    pub top: f32,
    pub bottom: f32,
    pub room_top: f32,
    pub sky: Skyline,
    pub columns: Vec<ColPrivate>,
    pub draws: Vec<NoteDraw>,
    pub measures: Vec<MeasurePrivate>,
}

/// The rectangle with the given edges.
fn rect_of(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
    Rect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

/// A number that orders heads by written pitch, in semitones from C0; saturating, never panics.
fn pitch_value(h: &hindsight_core::NoteHead) -> i32 {
    use hindsight_core::Step;
    let semis = match h.written.step {
        Step::C => 0,
        Step::D => 2,
        Step::E => 4,
        Step::F => 5,
        Step::G => 7,
        Step::A => 9,
        Step::B => 11,
    };
    h.written
        .octave
        .saturating_mul(12)
        .saturating_add(semis)
        .saturating_add(h.written.alter)
}

/// Builds one system. `target` is the width to justify to, or `None` for natural width.
pub(super) fn build(
    plans: &mut [MeasurePlan<'_>],
    spec: &SysSpec,
    target: Option<f32>,
    ends: &[Option<EndInfo>],
    reserve: bool,
    group_base: &mut usize,
) -> Built {
    let (first, last) = (spec.first, spec.last);
    let end_w = end_width(plans, last - 1);
    let width = target.unwrap_or(spec.natural);
    let slack = (width - spec.natural).max(0.0);
    // Justification: slack in proportion to ideal space over measure columns only.
    let mut weight = 0.0_f32;
    for p in &plans[first..last] {
        let cols: f32 = p.cols.iter().map(|c| c.ideal).sum();
        weight += if p.cols.is_empty() || p.centered {
            p.core_w
        } else {
            cols
        };
    }
    let k = if target.is_some() && weight > 0.0 {
        slack / weight
    } else {
        0.0
    };

    let mut b = SysBuilder::default();
    staff::staff_lines(0.0, width, &mut b);

    let mut x = MARGIN;
    {
        let p = &plans[first];
        x += staff::clef_items(&p.clef, x, false, p.index, &mut b);
        let prev_key = if first == 0 {
            None
        } else {
            p.chg.key.map(|(_, k)| k)
        };
        x += staff::key_items(p.key, prev_key, &p.clef, x, p.index, &mut b);
        if let Some(t) = start_time(plans, first) {
            x += staff::time_items(&t, x, p.index, &mut b);
        }
        x += barlines::start_items(x, p.left(), p.index, &mut b);
    }

    let mut measures: Vec<MeasurePrivate> = Vec::new();
    let mut geoms: Vec<MeasureGeom> = Vec::new();
    for mi in first..last {
        if mi > first {
            let (a, c) = (&plans[mi - 1], &plans[mi]);
            x += barlines::boundary_items(x, a.right(), c.left(), a.index, &mut b);
        }
        let m_x0 = x;
        let p = &plans[mi];
        // Changes at the measure start.
        if mi > first && !p.chg.is_empty() {
            if let Some(c) = &p.chg.clef {
                x += staff::clef_items(c, x, true, p.index, &mut b);
            }
            if let Some((kk, prev)) = p.chg.key {
                x += staff::key_items(kk, Some(prev), &p.clef, x, p.index, &mut b);
            }
            if let Some(t) = &p.chg.time {
                x += staff::time_items(t, x, p.index, &mut b);
            }
        }
        let core_start = x;
        let cols_sum: f32 = p.cols.iter().map(|c| c.ideal).sum();
        let pad = (p.core_w - p.lead - cols_sum).max(0.0);
        let extra_pad = if p.cols.is_empty() || p.centered {
            k * p.core_w
        } else {
            0.0
        };
        let stretch = if p.centered { 0.0 } else { k * cols_sum };
        let core_final = p.lead + cols_sum + stretch + pad + extra_pad;
        let mut x1 = core_start + core_final;
        if mi + 1 == last && target.is_some() {
            x1 = width - end_w;
        }
        let mp = &mut plans[mi];
        let mut cursor = core_start + mp.lead;
        for c in mp.cols.iter_mut() {
            c.adv = c.ideal * if mp.centered { 1.0 } else { 1.0 + k };
            c.x0 = cursor;
            cursor += c.adv;
        }
        if mp.centered {
            let mid = (core_start + x1) / 2.0;
            for c in mp.cols.iter_mut().filter(|c| c.kind != ColKind::Attr) {
                c.x0 = mid - c.cw / 2.0;
            }
        }
        let mut xs = vec![0.0; mp.elems.len()];
        for c in &mp.cols {
            for &e in &c.elems {
                xs[e] = c.x0 + c.head_u + mp.elems[e].shift;
            }
        }
        geoms.push(MeasureGeom {
            core_start,
            x1,
            xs,
            col_x0: mp.cols.iter().map(|c| c.x0).collect(),
        });
        measures.push(MeasurePrivate {
            index: mp.index,
            x0: m_x0,
            x1,
        });
        x = x1;
    }
    let end_x = width - end_w;
    let _ = x;
    {
        let p = &plans[last - 1];
        barlines::end_items(end_x, p.right(), p.index, &mut b);
    }

    let mut draws: Vec<NoteDraw> = Vec::new();
    for (n, mi) in (first..last).enumerate() {
        let p = &plans[mi];
        let g = &geoms[n];
        let mut tips: Vec<Option<f32>> = vec![None; p.elems.len()];
        let mut gids: Vec<usize> = vec![usize::MAX; p.elems.len()];
        let mut beam_geoms = Vec::new();
        for (gi, grp) in p.groups.iter().enumerate() {
            let geom = beams::layout_group(grp, &p.elems, &g.xs, p.m);
            for (t, &e) in geom.tips.iter().zip(&grp.members) {
                tips[e] = Some(*t);
                gids[e] = *group_base + gi;
            }
            beam_geoms.push(geom);
        }
        for c in &p.cols {
            if let Some(a) = &c.attr {
                let mut ax = c.x0;
                if let Some(cl) = &a.clef {
                    ax += staff::clef_items(cl, ax, true, p.index, &mut b);
                }
                if let Some((kk, prev)) = a.key {
                    ax += staff::key_items(kk, Some(prev), &p.clef, ax, p.index, &mut b);
                }
                if let Some(t) = &a.time {
                    staff::time_items(t, ax, p.index, &mut b);
                }
            }
            for &e in &c.elems {
                let pe = &p.elems[e];
                notes::emit(pe, g.xs[e], c.x0, tips[e], p.index, gids[e], &mut b);
            }
        }
        for (gi, geom) in beam_geoms.iter().enumerate() {
            let first_el = p.groups[gi].members[0];
            beams::emit_beams(geom, first_el, p.index, *group_base + gi, &mut b);
        }
        *group_base += p.groups.len();
        ties::emit(p, g, &mut b);
    }

    // Skyline of the notation so far.
    let mut sky = Skyline::new(width);
    for item in &b.items {
        sky_add(&mut sky, item);
    }
    for (n, mi) in (first..last).enumerate() {
        let p = &plans[mi];
        for t in &p.tuplets {
            beams::emit_tuplet(t, &p.elems, &geoms[n].xs, p.index, &mut sky, &mut b);
        }
    }

    // Columns, note records and markings, in x order.
    let mut columns: Vec<ColPrivate> = Vec::new();
    // Where the gap after a column must end: before a clef, key or time change that follows it.
    let mut limits: Vec<Option<f32>> = Vec::new();
    let tighten = |limits: &mut Vec<Option<f32>>, at: f32| {
        if let Some(l) = limits.last_mut() {
            *l = Some(l.map_or(at, |v| v.min(at)));
        }
    };
    for (n, mi) in (first..last).enumerate() {
        let p = &plans[mi];
        let g = &geoms[n];
        if n > 0 && !p.chg.is_empty() {
            tighten(&mut limits, measures[n - 1].x1);
        }
        for c in &p.cols {
            if c.kind == ColKind::Attr {
                tighten(&mut limits, c.x0);
                continue;
            }
            limits.push(None);
            let ci = columns.len();
            columns.push(ColPrivate {
                x0: c.x0,
                x1: c.x0 + c.cw,
                next_x0: end_x,
                reserve_above: 0.0,
                reserve_below: 0.0,
                grace: c.kind == ColKind::Grace,
            });
            // Heads of the column, lowest first.
            let mut hs: Vec<(i32, usize, usize)> = Vec::new();
            for &e in &c.elems {
                for (k, h) in p.elems[e].heads.iter().enumerate() {
                    if h.entry {
                        hs.push((h.pos, e, k));
                    }
                }
            }
            hs.sort();
            for &(pos, e, k) in &hs {
                let pe = &p.elems[e];
                let h = &pe.heads[k];
                let el = &p.m.elements[e];
                let nh = &el.heads[h.head];
                let hb = h.glyph.bounds();
                let sc = pe.scale;
                let hx = g.xs[e] + h.dx;
                let rect = rect_of(
                    hx + hb.x * sc,
                    h.y + hb.y * sc,
                    hx + (hb.x + hb.width) * sc,
                    h.y + (hb.y + hb.height) * sc,
                );
                let acc_rect = h.acc.map(|a| {
                    let ab = a.bounds();
                    let ax = c.x0 + h.acc_u;
                    rect_of(
                        ax + ab.x * sc,
                        h.y + ab.y * sc,
                        ax + (ab.x + ab.width) * sc,
                        h.y + (ab.y + ab.height) * sc,
                    )
                });
                draws.push(NoteDraw {
                    note_id: nh.note_id.clone(),
                    measure_index: p.index,
                    element: e,
                    head: h.head,
                    offset: el.offset,
                    grace: pe.grace,
                    voice_order: pe.voice_order,
                    pitch: pitch_value(nh),
                    pos,
                    col: ci,
                    rect,
                    acc_rect,
                    cx: (rect.x + rect.x + rect.width) / 2.0,
                });
            }
        }
    }
    for i in 0..columns.len().saturating_sub(1) {
        let next = columns[i + 1].x0;
        columns[i].next_x0 = limits[i].map_or(next, |l| l.min(next));
    }
    {
        let mut order: Vec<(usize, i32, usize, usize, usize)> = Vec::new();
        let mut ci = 0;
        for (n, mi) in (first..last).enumerate() {
            let p = &plans[mi];
            for c in &p.cols {
                if c.kind == ColKind::Attr {
                    continue;
                }
                for &e in &c.elems {
                    for (k, h) in p.elems[e].heads.iter().enumerate() {
                        let nh = &p.m.elements[e].heads[h.head];
                        if h.entry && (nh.string.is_some() || nh.fingering.is_some()) {
                            order.push((ci, h.pos, e, n, k));
                        }
                    }
                }
                ci += 1;
            }
        }
        order.sort();
        for (_, _, e, n, k) in order {
            let p = &plans[first + n];
            let h = &p.elems[e].heads[k];
            let nh = &p.m.elements[e].heads[h.head];
            let cx = geoms[n].xs[e] + h.dx + p.elems[e].head_w * p.elems[e].scale / 2.0;
            markings::place(
                &MarkReq {
                    cx,
                    measure: p.index,
                    element: e,
                    head: h.head,
                    string: nh.string,
                    fingering: nh.fingering,
                },
                &mut sky,
                &mut b,
            );
        }
    }

    // Reserved room per column, once the skyline is complete. `draw_marks` stacks from the sky over
    // the heads' own x-range, or from a ring around a head and its accidental if that reaches
    // further, so the room is measured the same way.
    let mut spans: Vec<(f32, f32)> = columns.iter().map(|c| (c.x0, c.x1)).collect();
    if reserve {
        let rings: Vec<[f32; 4]> = draws.iter().map(ring_box).collect();
        for (ci, c) in columns.iter_mut().enumerate() {
            let mine: Vec<&NoteDraw> = draws.iter().filter(|d| d.col == ci).collect();
            if mine.is_empty() {
                continue;
            }
            let n = mine.len() as f32;
            let lo = mine.iter().map(|d| d.cx).fold(f32::INFINITY, f32::min) - MARK_HALF_W;
            let hi = mine.iter().map(|d| d.cx).fold(f32::NEG_INFINITY, f32::max) + MARK_HALF_W;
            let near = rings.iter().filter(|r| r[0] < hi && lo < r[2]);
            let ring_top = near.clone().map(|r| r[1]).fold(f32::INFINITY, f32::min);
            let ring_bottom = near.map(|r| r[3]).fold(f32::NEG_INFINITY, f32::max);
            let own_top = mine
                .iter()
                .map(|d| sky.top_over(d.cx - 0.01, d.cx + 0.01))
                .fold(0.0, f32::min);
            let own_bottom = mine
                .iter()
                .map(|d| sky.bottom_over(d.cx - 0.01, d.cx + 0.01))
                .fold(4.0, f32::max);
            c.reserve_above = (own_top - ring_top).max(GAP) + RESERVE_ABOVE * n - GAP;
            c.reserve_below = (ring_bottom - own_bottom).max(GAP) + RESERVE_BELOW * n - GAP;
            spans[ci] = (c.x0.min(lo), c.x1.max(hi));
        }
    }
    // Placement skyline: with reserved room, brackets and numbers go above the room.
    let mut psky = sky.clone();
    if reserve {
        for (c, &(x0, x1)) in columns.iter().zip(&spans) {
            if c.reserve_above > 0.0 {
                let top = sky.top_over(x0, x1) - c.reserve_above;
                psky.add_rect(x0, x1, top, top);
            }
        }
    }
    let first_new = b.items.len();
    // Measure number at the start of every system but the first.
    if first > 0 {
        let num = plans[first].m.number.as_str();
        let w = text::estimate_width(num, NUMBER_SIZE);
        let h = text::FRAME_HEIGHT_EM * NUMBER_SIZE;
        let yc = psky.top_over(MARGIN, MARGIN + w) - GAP - h / 2.0;
        b.push(
            text::text_item(num, NUMBER_SIZE, MARGIN, yc, Align::Start, Role::Ink),
            ItemTag::owned(TagKind::Text, plans[first].index, usize::MAX),
        );
        for item in &b.items[first_new..] {
            sky_add(&mut psky, item);
            if !reserve {
                sky_add(&mut sky, item);
            }
        }
    }
    // Ending brackets, one part per system.
    let mut mi = first;
    while mi < last {
        let Some(info) = ends[mi].clone() else {
            mi += 1;
            continue;
        };
        let mut j = mi;
        while j + 1 < last
            && !ends[j].as_ref().is_some_and(|e| e.ends_here)
            && ends[j + 1].as_ref().is_some_and(|e| e.id == info.id)
        {
            j += 1;
        }
        let last_info = ends[j].clone().unwrap_or_else(|| info.clone());
        let part = EndingPart {
            x0: measures[mi - first].x0,
            x1: measures[j - first].x1,
            numbers: info.numbers.clone(),
            show_numbers: info.starts_here,
            starts_here: info.starts_here,
            ends_here: last_info.ends_here,
            end_kind: last_info.kind,
            measure: plans[mi].index,
        };
        // Measure the bracket's own extent, then put it beyond the skyline.
        let mut tmp = SysBuilder::default();
        barlines::ending_items(&part, 0.0, &mut tmp);
        let bottom = tmp
            .items
            .iter()
            .filter_map(crate::items::item_bounds)
            .map(|r| r.y + r.height)
            .fold(0.0_f32, f32::max);
        let y = psky.top_over(part.x0, part.x1) - GAP - bottom;
        let at = b.items.len();
        barlines::ending_items(&part, y, &mut b);
        for t in &mut b.tags[at..] {
            t.kind = TagKind::Ending;
            t.measure = part.measure;
        }
        for item in &b.items[at..] {
            sky_add(&mut psky, item);
            if !reserve {
                sky_add(&mut sky, item);
            }
        }
        mi = j + 1;
    }
    let room_top = if reserve {
        psky.top_over(0.0, width)
    } else {
        sky.top_over(0.0, width)
    };
    let mut bottom = sky.bottom_over(0.0, width);
    for (c, &(x0, x1)) in columns.iter().zip(&spans) {
        if c.reserve_below > 0.0 {
            bottom = bottom.max(sky.bottom_over(x0, x1) + c.reserve_below);
        }
    }
    let room_top = room_top.min(-0.07);
    let top = if reserve {
        room_top - LANES * LANE_HEIGHT
    } else {
        room_top
    };
    Built {
        b,
        width,
        top,
        bottom: bottom.max(4.07),
        room_top,
        sky,
        columns,
        draws,
        measures,
    }
}
