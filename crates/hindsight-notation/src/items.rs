//! Internal drawing helpers shared by layout, marks, SVG and the overlap check.
//!
//! Layout and marks build items in **system-local staff-space units**: x from the system's left
//! edge, y with the top staff line at 0 (y down), and a `Glyph` item's `staff_space` field holding
//! the glyph's scale in staff spaces (1.0 for full size). [`scale_item`] converts to logical px.

use crate::geom::{PathCmd, Point, Rect, flatten_path};
use crate::{Item, Role};

/// What an item is, for the overlap check (tests) and for the skyline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagKind {
    StaffLine,
    Barline,
    Clef,
    KeySig,
    TimeSig,
    Head,
    Accidental,
    Dot,
    Stem,
    Flag,
    Beam,
    Ledger,
    Rest,
    Tie,
    Tuplet,
    Ending,
    Marking,
    Text,
    GraceSlash,
    /// A mark: `Above`/`Below`/`After`/`Jump` shapes and their text.
    Mark,
    /// A ring or dashed ring; owner is the note it surrounds.
    Ring,
}

/// Kind and owner of one item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemTag {
    pub kind: TagKind,
    /// Owning measure index, `usize::MAX` for none.
    pub measure: usize,
    /// Owning element index within the measure, `usize::MAX` for none.
    pub element: usize,
    /// Owning head index within the element, `usize::MAX` for none.
    pub head: usize,
    /// Beam group (stems and beams of one group share it), `usize::MAX` for none.
    pub group: usize,
}

impl ItemTag {
    /// A tag with no owner.
    pub fn new(kind: TagKind) -> ItemTag {
        ItemTag {
            kind,
            measure: usize::MAX,
            element: usize::MAX,
            head: usize::MAX,
            group: usize::MAX,
        }
    }
    /// With an owning measure and element.
    pub fn owned(kind: TagKind, measure: usize, element: usize) -> ItemTag {
        ItemTag {
            measure,
            element,
            ..ItemTag::new(kind)
        }
    }
}

/// Items of one system under construction, with one tag per item.
#[derive(Clone, Debug, Default)]
pub struct SysBuilder {
    pub items: Vec<Item>,
    pub tags: Vec<ItemTag>,
}

impl SysBuilder {
    /// Append an item with its tag.
    pub fn push(&mut self, item: Item, tag: ItemTag) {
        self.items.push(item);
        self.tags.push(tag);
    }
    /// A role-`Ink` glyph at `origin` with scale `scale`.
    pub fn glyph(&mut self, glyph: crate::Glyph, x: f32, y: f32, scale: f32, tag: ItemTag) {
        self.push(
            Item::Glyph {
                glyph,
                origin: Point { x, y },
                staff_space: scale,
                role: Role::Ink,
            },
            tag,
        );
    }
    /// A role-`Ink` solid line.
    pub fn line(&mut self, from: Point, to: Point, thickness: f32, tag: ItemTag) {
        self.push(
            Item::Line {
                from,
                to,
                thickness,
                dash: None,
                role: Role::Ink,
            },
            tag,
        );
    }
    /// A role-`Ink` filled path.
    pub fn fill(&mut self, path: Vec<PathCmd>, tag: ItemTag) {
        self.push(
            Item::Fill {
                path,
                role: Role::Ink,
            },
            tag,
        );
    }
    /// A role-`Ink` stroked path.
    pub fn stroke(&mut self, path: Vec<PathCmd>, thickness: f32, tag: ItemTag) {
        self.push(
            Item::Stroke {
                path,
                thickness,
                dash: None,
                role: Role::Ink,
            },
            tag,
        );
    }
}

fn map_pt(p: Point, k: f32, dx: f32, dy: f32) -> Point {
    Point {
        x: p.x * k + dx,
        y: p.y * k + dy,
    }
}

fn map_path(path: &[PathCmd], k: f32, dx: f32, dy: f32) -> Vec<PathCmd> {
    path.iter()
        .map(|c| match *c {
            PathCmd::MoveTo(p) => PathCmd::MoveTo(map_pt(p, k, dx, dy)),
            PathCmd::LineTo(p) => PathCmd::LineTo(map_pt(p, k, dx, dy)),
            PathCmd::CubicTo(a, b, c) => PathCmd::CubicTo(
                map_pt(a, k, dx, dy),
                map_pt(b, k, dx, dy),
                map_pt(c, k, dx, dy),
            ),
            PathCmd::Close => PathCmd::Close,
        })
        .collect()
}

/// Convert a system-local item in staff spaces to logical px: multiply by `k` (px per staff
/// space) and move by (`dx`, `dy`) px. A glyph's scale field becomes `scale * k`.
pub fn scale_item(item: &Item, k: f32, dx: f32, dy: f32) -> Item {
    match item {
        Item::Glyph {
            glyph,
            origin,
            staff_space,
            role,
        } => Item::Glyph {
            glyph: *glyph,
            origin: map_pt(*origin, k, dx, dy),
            staff_space: staff_space * k,
            role: *role,
        },
        Item::Line {
            from,
            to,
            thickness,
            dash,
            role,
        } => Item::Line {
            from: map_pt(*from, k, dx, dy),
            to: map_pt(*to, k, dx, dy),
            thickness: thickness * k,
            dash: dash.map(|d| d * k),
            role: *role,
        },
        Item::Fill { path, role } => Item::Fill {
            path: map_path(path, k, dx, dy),
            role: *role,
        },
        Item::Stroke {
            path,
            thickness,
            dash,
            role,
        } => Item::Stroke {
            path: map_path(path, k, dx, dy),
            thickness: thickness * k,
            dash: dash.map(|d| d * k),
            role: *role,
        },
        Item::Text {
            text,
            frame,
            size,
            align,
            role,
        } => Item::Text {
            text: text.clone(),
            frame: Rect {
                x: frame.x * k + dx,
                y: frame.y * k + dy,
                width: frame.width * k,
                height: frame.height * k,
            },
            size: size * k,
            align: *align,
            role: *role,
        },
    }
}

/// The extent of an item in its own units (a glyph's bounds scaled by its `staff_space` field
/// and placed at its origin, a line widened by half its thickness, a text item's frame).
pub fn item_bounds(item: &Item) -> Option<Rect> {
    match item {
        Item::Glyph {
            glyph,
            origin,
            staff_space,
            ..
        } => {
            let b = glyph.bounds();
            Some(Rect {
                x: origin.x + b.x * staff_space,
                y: origin.y + b.y * staff_space,
                width: b.width * staff_space,
                height: b.height * staff_space,
            })
        }
        Item::Line {
            from,
            to,
            thickness,
            ..
        } => {
            let h = thickness / 2.0;
            let x0 = from.x.min(to.x) - h;
            let y0 = from.y.min(to.y) - h;
            Some(Rect {
                x: x0,
                y: y0,
                width: from.x.max(to.x) + h - x0,
                height: from.y.max(to.y) + h - y0,
            })
        }
        Item::Fill { path, .. } => crate::geom::path_bounds(path),
        Item::Stroke {
            path, thickness, ..
        } => crate::geom::path_bounds(path).map(|b| Rect {
            x: b.x - thickness / 2.0,
            y: b.y - thickness / 2.0,
            width: b.width + thickness,
            height: b.height + thickness,
        }),
        Item::Text { frame, .. } => Some(*frame),
    }
}

/// The polylines that outline an item (for the skyline and the SVG): flattened glyph outlines
/// placed and scaled, a line as a quad, fills and strokes flattened, a text frame as a box.
/// Units are the item's own.
pub fn item_outline(item: &Item) -> Vec<Vec<Point>> {
    match item {
        Item::Glyph {
            glyph,
            origin,
            staff_space,
            ..
        } => flatten_path(glyph.outline())
            .into_iter()
            .map(|poly| {
                poly.into_iter()
                    .map(|p| map_pt(p, *staff_space, origin.x, origin.y))
                    .collect()
            })
            .collect(),
        Item::Line {
            from,
            to,
            thickness,
            ..
        } => {
            let (dx, dy) = (to.x - from.x, to.y - from.y);
            let len = (dx * dx + dy * dy).sqrt();
            let h = thickness / 2.0;
            let (nx, ny) = if len > 0.0 {
                (-dy / len * h, dx / len * h)
            } else {
                (0.0, h)
            };
            vec![vec![
                Point {
                    x: from.x + nx,
                    y: from.y + ny,
                },
                Point {
                    x: to.x + nx,
                    y: to.y + ny,
                },
                Point {
                    x: to.x - nx,
                    y: to.y - ny,
                },
                Point {
                    x: from.x - nx,
                    y: from.y - ny,
                },
            ]]
        }
        Item::Fill { path, .. } | Item::Stroke { path, .. } => flatten_path(path),
        Item::Text { frame, .. } => vec![vec![
            Point {
                x: frame.x,
                y: frame.y,
            },
            Point {
                x: frame.x + frame.width,
                y: frame.y,
            },
            Point {
                x: frame.x + frame.width,
                y: frame.y + frame.height,
            },
            Point {
                x: frame.x,
                y: frame.y + frame.height,
            },
        ]],
    }
}
