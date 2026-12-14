//! Beam groups, their geometry, and tuplets, in system-local staff spaces.

use super::notes::{ElemPlan, natural_up};
use super::skyline::Skyline;
use super::text;
use crate::geom::{PathCmd, Point};
use crate::glyph::{BEAM_THICKNESS, STEM_THICKNESS};
use crate::items::{ItemTag, SysBuilder, TagKind};
use crate::{Align, Role};
use hindsight_core::{BeamKind, ElementKind, NotationMeasure, Stem};

/// Gap between beam levels.
const BEAM_GAP: f32 = 0.25;
/// Longest hook of a beam.
const HOOK: f32 = 1.0;
/// Largest rise of a beam over its whole length.
const MAX_SLOPE: f32 = 1.0;
const TUPLET_SIZE: f32 = 1.0;

/// A beamed group of stemmed notes of one voice.
#[derive(Clone, Debug)]
pub(super) struct BeamGroup {
    /// Element indices, in order.
    pub members: Vec<usize>,
    pub up: bool,
    pub levels: u32,
}

/// A tuplet over several elements of one voice.
#[derive(Clone, Debug)]
pub(super) struct TupletGroup {
    pub members: Vec<usize>,
    pub number: u32,
    pub bracket: bool,
    pub up: bool,
}

/// Stem direction of an element on its own: the score's, else the voice rule with two voices,
/// else the middle-line rule. `None` for no stem.
pub(super) fn own_dir(p: &ElemPlan, two_voices: bool) -> Option<bool> {
    match p.explicit {
        Some(Stem::Up) => Some(true),
        Some(Stem::Down) => Some(false),
        Some(Stem::None) => None,
        None if two_voices => Some(p.voice_order.is_multiple_of(2)),
        None => Some(natural_up(&p.poss())),
    }
}

/// Beam groups: runs of stemmed chords of one voice from a level-1 `begin` to an `end`.
pub(super) fn form_groups(
    m: &NotationMeasure,
    plans: &[ElemPlan],
    two_voices: bool,
) -> Vec<BeamGroup> {
    let mut open: Vec<(String, Vec<usize>)> = Vec::new();
    let mut done: Vec<Vec<usize>> = Vec::new();
    for (i, el) in m.elements.iter().enumerate() {
        let Some(p) = plans.get(i) else { break };
        if el.kind != ElementKind::Chord {
            continue;
        }
        let slot = open.iter().position(|(v, _)| *v == el.voice);
        let beamable = p.flags > 0 && p.wants_stem();
        let l1 = p.beam1.filter(|_| beamable);
        match (l1, slot) {
            (Some(BeamKind::Begin), s) => {
                if let Some(s) = s {
                    open.remove(s);
                }
                open.push((el.voice.clone(), vec![i]));
            }
            (Some(BeamKind::Continue), Some(s)) => open[s].1.push(i),
            (Some(BeamKind::End), Some(s)) => {
                let (_, mut v) = open.remove(s);
                v.push(i);
                if v.len() >= 2 {
                    done.push(v);
                }
            }
            (_, Some(s)) => {
                // A chord that breaks the run.
                open.remove(s);
            }
            _ => {}
        }
    }
    done.sort_by_key(|v| v[0]);
    done.into_iter()
        .map(|members| {
            let first_explicit = members.iter().find_map(|&i| match plans[i].explicit {
                Some(Stem::Up) => Some(true),
                Some(Stem::Down) => Some(false),
                _ => None,
            });
            let up = first_explicit.unwrap_or_else(|| {
                if two_voices {
                    plans[members[0]].voice_order.is_multiple_of(2)
                } else {
                    let all: Vec<i32> = members.iter().flat_map(|&i| plans[i].poss()).collect();
                    natural_up(&all)
                }
            });
            let levels = members.iter().map(|&i| plans[i].flags).max().unwrap_or(1);
            BeamGroup {
                members,
                up,
                levels,
            }
        })
        .collect()
}

/// Tuplets from the score's bracket marks, with whether a bracket is drawn.
pub(super) fn form_tuplets(m: &NotationMeasure, plans: &[ElemPlan]) -> Vec<TupletGroup> {
    let mut open: Vec<(String, u32, Vec<usize>)> = Vec::new();
    let mut done: Vec<(u32, Vec<usize>)> = Vec::new();
    let close = |open: &mut Vec<(String, u32, Vec<usize>)>,
                 done: &mut Vec<(u32, Vec<usize>)>,
                 voice: &str| {
        if let Some(s) = open.iter().position(|(v, _, _)| v == voice) {
            let (_, n, v) = open.remove(s);
            done.push((n, v));
        }
    };
    for (i, el) in m.elements.iter().enumerate() {
        match el.tuplet {
            Some(t) => {
                if t.bracket_start {
                    close(&mut open, &mut done, &el.voice);
                }
                match open.iter_mut().find(|(v, _, _)| *v == el.voice) {
                    Some((_, _, v)) => v.push(i),
                    None => open.push((el.voice.clone(), t.actual, vec![i])),
                }
                if t.bracket_stop {
                    close(&mut open, &mut done, &el.voice);
                }
            }
            None => close(&mut open, &mut done, &el.voice),
        }
    }
    for (_, n, v) in open {
        done.push((n, v));
    }
    done.sort_by_key(|(_, v)| v[0]);
    done.into_iter()
        .map(|(number, members)| {
            let groups: Vec<Option<usize>> = members.iter().map(|&i| plans[i].group).collect();
            let beamed = groups[0].is_some()
                && groups.iter().all(|g| *g == groups[0])
                && members.iter().all(|&i| plans[i].rest.is_none());
            let up = members
                .iter()
                .find_map(|&i| plans[i].stem.map(|s| s.up))
                .unwrap_or(true);
            TupletGroup {
                bracket: !beamed && members.len() >= 2,
                members,
                number,
                up,
            }
        })
        .collect()
}

/// Geometry of one group: the stem tip of every member and the beam polygons.
pub(super) struct GroupGeom {
    pub tips: Vec<f32>,
    pub polys: Vec<Vec<PathCmd>>,
}

/// Computes the stem tips and beam polygons of a group. `xs[i]` is the origin x of element `i`.
pub(super) fn layout_group(
    g: &BeamGroup,
    plans: &[ElemPlan],
    xs: &[f32],
    m: &NotationMeasure,
) -> GroupGeom {
    let scale = plans[g.members[0]].scale;
    let th = BEAM_THICKNESS * scale;
    let pitch = th + BEAM_GAP * scale;
    let t = STEM_THICKNESS;
    let stems: Vec<(f32, f32)> = g
        .members
        .iter()
        .map(|&i| {
            let s = plans[i].stem;
            (xs[i] + s.map_or(0.0, |s| s.x), s.map_or(0.0, |s| s.tip))
        })
        .collect();
    let (xa, xb) = (stems[0].0, stems[stems.len() - 1].0);
    let len = xb - xa;
    // Deep beams need longer stems than the natural ones.
    let extra = (g.levels as f32 - 2.0).max(0.0) * pitch;
    let tips: Vec<f32> = stems
        .iter()
        .map(|s| if g.up { s.1 - extra } else { s.1 + extra })
        .collect();
    let dy = if len > 1e-3 {
        (tips[tips.len() - 1] - tips[0]).clamp(-MAX_SLOPE, MAX_SLOPE)
    } else {
        0.0
    };
    let slope = if len > 1e-3 { dy / len } else { 0.0 };
    // The line y at xa such that no stem is shorter than its natural length.
    let mut ya = if g.up {
        f32::INFINITY
    } else {
        f32::NEG_INFINITY
    };
    for (s, &tip) in stems.iter().zip(&tips) {
        let v = tip - slope * (s.0 - xa);
        ya = if g.up { ya.min(v) } else { ya.max(v) };
    }
    let line = |x: f32| ya + slope * (x - xa);
    let poly = |x0: f32, x1: f32, level: u32| -> Vec<PathCmd> {
        let o = (level.saturating_sub(1)) as f32 * pitch;
        let (a, b) = (line(x0), line(x1));
        let (ta, tb) = if g.up {
            (a + o, b + o)
        } else {
            (a - o - th, b - o - th)
        };
        vec![
            PathCmd::MoveTo(Point { x: x0, y: ta }),
            PathCmd::LineTo(Point { x: x1, y: tb }),
            PathCmd::LineTo(Point { x: x1, y: tb + th }),
            PathCmd::LineTo(Point { x: x0, y: ta + th }),
            PathCmd::Close,
        ]
    };
    let mut polys = vec![poly(xa - t / 2.0, xb + t / 2.0, 1)];
    let hook = HOOK * scale;
    for level in 2..=g.levels {
        let kinds: Vec<Option<BeamKind>> = g
            .members
            .iter()
            .map(|&i| {
                m.elements[i]
                    .beams
                    .iter()
                    .find(|b| b.level == level)
                    .map(|b| b.kind)
            })
            .collect();
        let mut start: Option<usize> = None;
        for (k, kind) in kinds.iter().enumerate() {
            let x = stems[k].0;
            match kind {
                Some(BeamKind::Begin) => start = Some(k),
                Some(BeamKind::Continue) => {
                    start.get_or_insert(k);
                }
                Some(BeamKind::End) => {
                    let s = start.take().unwrap_or(k);
                    polys.push(poly(stems[s].0 - t / 2.0, x + t / 2.0, level));
                }
                Some(BeamKind::ForwardHook) => {
                    polys.push(poly(x - t / 2.0, x - t / 2.0 + hook, level));
                }
                Some(BeamKind::BackwardHook) => {
                    polys.push(poly(x + t / 2.0 - hook, x + t / 2.0, level));
                }
                None => start = None,
            }
        }
    }
    // The line passes through the stem tips: tip i is the line at the stem's x.
    let tips = stems.iter().map(|s| line(s.0)).collect();
    GroupGeom { tips, polys }
}

/// Emits the polygons of a beam group, tagged with the group.
pub(super) fn emit_beams(
    geom: &GroupGeom,
    first: usize,
    measure: usize,
    group: usize,
    b: &mut SysBuilder,
) {
    for p in &geom.polys {
        let mut tag = ItemTag::owned(TagKind::Beam, measure, first);
        tag.group = group;
        b.fill(p.clone(), tag);
    }
}

/// Draws a tuplet's number and bracket beyond the skyline on its stem side, and adds them to the
/// skyline. `xs[i]` is the origin x of element `i`.
pub(super) fn emit_tuplet(
    t: &TupletGroup,
    plans: &[ElemPlan],
    xs: &[f32],
    measure: usize,
    sky: &mut Skyline,
    b: &mut SysBuilder,
) {
    let (Some(&f), Some(&l)) = (t.members.first(), t.members.last()) else {
        return;
    };
    let left = xs[f];
    let right = xs[l] + plans[l].fw;
    let cx = (left + right) / 2.0;
    let label = t.number.to_string();
    let w = text::estimate_width(&label, TUPLET_SIZE);
    let h = text::FRAME_HEIGHT_EM * TUPLET_SIZE;
    let draw_bracket = t.bracket && right - left > w + 1.0;
    let (r0, r1) = if draw_bracket {
        (left, right)
    } else {
        (cx - w / 2.0, cx + w / 2.0)
    };
    let tag = ItemTag::owned(TagKind::Tuplet, measure, f);
    let yc = if t.up {
        sky.top_over(r0, r1) - 0.3 - h / 2.0
    } else {
        sky.bottom_over(r0, r1) + 0.3 + h / 2.0
    };
    let first_new = b.items.len();
    b.push(
        text::text_item(&label, TUPLET_SIZE, cx, yc, Align::Center, Role::Ink),
        tag,
    );
    if draw_bracket {
        let hook = if t.up { 0.6 } else { -0.6 };
        let gap = w / 2.0 + 0.15;
        b.stroke(
            vec![
                PathCmd::MoveTo(Point {
                    x: left,
                    y: yc + hook,
                }),
                PathCmd::LineTo(Point { x: left, y: yc }),
                PathCmd::LineTo(Point { x: cx - gap, y: yc }),
            ],
            0.12,
            tag,
        );
        b.stroke(
            vec![
                PathCmd::MoveTo(Point { x: cx + gap, y: yc }),
                PathCmd::LineTo(Point { x: right, y: yc }),
                PathCmd::LineTo(Point {
                    x: right,
                    y: yc + hook,
                }),
            ],
            0.12,
            tag,
        );
    }
    for item in &b.items[first_new..] {
        super::systems::sky_add(sky, item);
    }
}
