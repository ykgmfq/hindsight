//! Note entries: reading order, notehead bounds and hit areas.

use super::systems::NoteDraw;
use super::{ColPrivate, NotePrivate};
use crate::NoteEntry;
use crate::geom::Rect;

/// (x0, y0, x1, y1) in staff spaces.
type R4 = (f32, f32, f32, f32);

/// `r` as edges.
fn r4(r: &Rect) -> R4 {
    (r.x, r.y, r.x + r.width, r.y + r.height)
}

/// Split `cell` between heads so that each area contains its head and none overlap: cut along
/// y between heads that do not overlap vertically, else along x.
fn split(items: &[(usize, R4)], cell: R4, out: &mut [R4]) {
    match items {
        [] => {}
        [(i, _)] => out[*i] = cell,
        _ => {
            for axis in [1, 0] {
                let key = |r: &R4| if axis == 1 { (r.1, r.3) } else { (r.0, r.2) };
                let mut sorted: Vec<(usize, R4)> = items.to_vec();
                sorted.sort_by(|a, b| {
                    let (ka, kb) = (key(&a.1), key(&b.1));
                    (ka.0 + ka.1).total_cmp(&(kb.0 + kb.1)).then(a.0.cmp(&b.0))
                });
                for t in 1..sorted.len() {
                    let upper_end = sorted[..t]
                        .iter()
                        .map(|s| key(&s.1).1)
                        .fold(f32::MIN, f32::max);
                    let lower_start = sorted[t..]
                        .iter()
                        .map(|s| key(&s.1).0)
                        .fold(f32::MAX, f32::min);
                    if upper_end <= lower_start {
                        let cut = ((upper_end + lower_start) / 2.0).clamp(
                            if axis == 1 { cell.1 } else { cell.0 },
                            if axis == 1 { cell.3 } else { cell.2 },
                        );
                        let (c_up, c_lo) = if axis == 1 {
                            ((cell.0, cell.1, cell.2, cut), (cell.0, cut, cell.2, cell.3))
                        } else {
                            ((cell.0, cell.1, cut, cell.3), (cut, cell.1, cell.2, cell.3))
                        };
                        split(&sorted[..t], c_up, out);
                        split(&sorted[t..], c_lo, out);
                        return;
                    }
                }
            }
            // Heads that overlap on both axes (not produced by the layout): cut at the midpoint
            // between the first two centres.
            let mut sorted: Vec<(usize, R4)> = items.to_vec();
            sorted.sort_by(|a, b| {
                (a.1.1 + a.1.3)
                    .total_cmp(&(b.1.1 + b.1.3))
                    .then(a.0.cmp(&b.0))
            });
            let cut = ((sorted[0].1.1 + sorted[0].1.3 + sorted[1].1.1 + sorted[1].1.3) / 4.0)
                .clamp(cell.1, cell.3);
            split(&sorted[..1], (cell.0, cell.1, cell.2, cut), out);
            split(&sorted[1..], (cell.0, cut, cell.2, cell.3), out);
        }
    }
}

/// Entries of one system in reading order. `top`/`bottom` are the system's local extent.
#[allow(clippy::too_many_arguments)]
pub(super) fn build(
    draws: Vec<NoteDraw>,
    columns: &[ColPrivate],
    width: f32,
    top: f32,
    bottom: f32,
    ss: f32,
    staff_top_px: f32,
    system_index: usize,
    first_order: usize,
) -> (Vec<NoteEntry>, Vec<NotePrivate>) {
    let n = draws.len();
    // Note columns in x order.
    let mut cols: Vec<usize> = draws.iter().map(|d| d.col).collect();
    cols.sort_unstable();
    cols.dedup();
    let mut hits: Vec<R4> = vec![(0.0, top, width, bottom); n];
    let mut edges: Vec<f32> = Vec::with_capacity(cols.len() + 1);
    edges.push(0.0);
    for w in cols.windows(2) {
        let (a, b) = (&columns[w[0]], &columns[w[1]]);
        edges.push((a.x1 + b.x0) / 2.0);
    }
    edges.push(width);
    for (ci, &c) in cols.iter().enumerate() {
        let items: Vec<(usize, R4)> = draws
            .iter()
            .enumerate()
            .filter(|(_, d)| d.col == c)
            .map(|(i, d)| (i, r4(&d.rect)))
            .collect();
        split(&items, (edges[ci], top, edges[ci + 1], bottom), &mut hits);
    }
    // Ranks within a column, low pitch first.
    let mut rank = vec![0usize; n];
    let mut count = vec![0usize; n];
    for &c in &cols {
        let mut idx: Vec<usize> = (0..n).filter(|&i| draws[i].col == c).collect();
        idx.sort_by_key(|&i| (draws[i].pos, draws[i].element, draws[i].head));
        for (r, &i) in idx.iter().enumerate() {
            rank[i] = r;
            count[i] = idx.len();
        }
    }
    // Reading order.
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        let (x, y) = (&draws[a], &draws[b]);
        let key = |d: &NoteDraw| {
            (
                d.measure_index,
                d.offset,
                !d.grace,
                d.voice_order,
                d.element,
                d.pitch,
                d.pos,
                d.head,
            )
        };
        key(x).cmp(&key(y))
    });
    let px_x = |v: f32| v * ss;
    let px_y = |v: f32| staff_top_px + v * ss;
    let mut entries = Vec::with_capacity(n);
    let mut privs = Vec::with_capacity(n);
    let mut draws: Vec<Option<NoteDraw>> = draws.into_iter().map(Some).collect();
    for (k, &i) in order.iter().enumerate() {
        let Some(d) = draws[i].take() else { continue };
        let h = hits[i];
        let (hx0, hx1) = (px_x(h.0), px_x(h.2));
        let (hy0, hy1) = (px_y(h.1), px_y(h.3));
        let mut hw = hx1 - hx0;
        if hx0 + hw > hx1 {
            hw = f32::from_bits(hw.to_bits().saturating_sub(1));
        }
        let mut hh = hy1 - hy0;
        if hy0 + hh > hy1 {
            hh = f32::from_bits(hh.to_bits().saturating_sub(1));
        }
        let hit = Rect {
            x: hx0,
            y: hy0,
            width: hw,
            height: hh,
        };
        // The head's px bounds, kept inside the hit area against rounding.
        let r = &d.rect;
        let x0 = px_x(r.x).max(hit.x);
        let x1 = px_x(r.x + r.width).min(hit.x + hit.width).max(x0);
        let y0 = px_y(r.y).max(hit.y);
        let y1 = px_y(r.y + r.height).min(hit.y + hit.height).max(y0);
        let head = Rect {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        };
        entries.push(NoteEntry {
            note_id: d.note_id,
            order: first_order + k,
            head,
            hit,
            measure_index: d.measure_index,
            system_index,
        });
        let union = d.acc_rect.map_or(d.rect, |a| d.rect.union(&a));
        privs.push(NotePrivate {
            column: d.col,
            cx: d.cx,
            head: d.rect,
            head_and_accidental: union,
            measure_index: d.measure_index,
            element: d.element,
            offset: d.offset,
            rank_in_column: rank[i],
            heads_in_column: count[i],
        });
    }
    (entries, privs)
}
