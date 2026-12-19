//! The symbols of the note details, drawn with the notation's own outlines so no system font is
//! needed, in the palette hue of their role, and the cell widget that puts them beside the text.
//!
//! Usage: [`figure_cell`] builds the widget of one [`Cell`] of `present::symbols`; the symbols
//! themselves are [`SymbolIcon`]s that paint one [`Shape`].

use gtk::glib;
use gtk::glib::subclass::prelude::*;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gsk, pango};
use gtk4 as gtk;
use libadwaita as adw;

use hindsight_notation::Glyph;

use crate::ui::score_canvas::{rgba, system_style};
use hindsight_app::present::palette;
use hindsight_app::present::symbols::{Cell, NoteValue, Symbol};

/// The side of a symbol in line heights; a note symbol is two of these tall.
const SIDE: f32 = 0.9;
/// How much taller than a symbol a note symbol is.
const NOTE_HEIGHT: f32 = 2.0;
/// The length of a note symbol's stem in staff spaces, as in the notation.
const STEM_LEN: f32 = 3.5;
/// The thickness of a stem in staff spaces.
const STEM_THICKNESS: f32 = hindsight_notation::glyph::STEM_THICKNESS;

/// Widget names, so tests can find widgets by name.
pub mod names {
    pub const CELL: &str = "figure-cell";
    pub const ICON: &str = "symbol-icon";
}

/// What a [`SymbolIcon`] paints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Symbol(Symbol),
    Note(NoteValue),
}

glib::wrapper! {
    /// One symbol or note symbol, sized by the text it stands beside.
    pub struct SymbolIcon(ObjectSubclass<imp::SymbolIcon>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl SymbolIcon {
    /// An icon that paints `shape`.
    pub fn new(shape: Shape) -> SymbolIcon {
        let icon: SymbolIcon = glib::Object::new();
        icon.imp().shape.set(shape);
        icon
    }

    /// What the icon paints.
    pub fn shape(&self) -> Shape {
        self.imp().shape.get()
    }
}

/// The widget of one figure of the details: its symbol, a ">" where the deviation is more than
/// the note value, its note symbol and its text. The words are the tooltip and the accessible
/// description, and the cell takes keyboard focus so that the tooltip shows there too.
pub fn figure_cell(cell: &Cell) -> gtk::Widget {
    let row = gtk::Box::builder()
        .name(names::CELL)
        .orientation(gtk::Orientation::Horizontal)
        .spacing(6)
        .valign(gtk::Align::Center)
        .focusable(true)
        .accessible_role(gtk::AccessibleRole::Group)
        .build();
    if let Some(symbol) = cell.symbol {
        row.append(&icon(Shape::Symbol(symbol)));
    }
    if cell.over {
        row.append(&text_label(">"));
    }
    if let Some(note) = cell.note {
        row.append(&icon(Shape::Note(note)));
    }
    if !cell.text.is_empty() {
        row.append(&text_label(&cell.text));
    }
    if !cell.words.is_empty() {
        row.set_tooltip_text(Some(&cell.words));
    }
    row.update_property(&[
        gtk::accessible::Property::Label(cell.spoken()),
        gtk::accessible::Property::Description(&cell.words),
    ]);
    row.upcast()
}

/// A symbol icon; it is presentation only, the cell carries the words.
fn icon(shape: Shape) -> gtk::Widget {
    SymbolIcon::new(shape).upcast()
}

/// The text of a cell.
fn text_label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .css_classes(["numeric"])
        .build()
}

/// The widget implementation behind [`SymbolIcon`].
mod imp {
    use std::cell::{Cell, RefCell};

    use super::*;

    pub struct SymbolIcon {
        pub shape: Cell<Shape>,
        style_handlers: RefCell<Vec<glib::SignalHandlerId>>,
    }

    impl Default for SymbolIcon {
        fn default() -> Self {
            SymbolIcon {
                shape: Cell::new(Shape::Symbol(Symbol::Neutral)),
                style_handlers: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SymbolIcon {
        const NAME: &'static str = "HindsightSymbolIcon";
        type Type = super::SymbolIcon;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("symbol-icon");
            klass.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for SymbolIcon {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.set_widget_name(names::ICON);
            obj.set_valign(gtk::Align::Center);
            obj.set_halign(gtk::Align::Start);
            let manager = adw::StyleManager::default();
            let mut handlers = self.style_handlers.borrow_mut();
            for property in ["dark", "high-contrast"] {
                handlers.push(manager.connect_notify_local(
                    Some(property),
                    glib::clone!(
                        #[weak]
                        obj,
                        move |_, _| obj.queue_draw()
                    ),
                ));
            }
        }

        fn dispose(&self) {
            let manager = adw::StyleManager::default();
            for id in self.style_handlers.take() {
                manager.disconnect(id);
            }
        }
    }

    impl WidgetImpl for SymbolIcon {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let (width, height) = self.size();
            let size = match orientation {
                gtk::Orientation::Horizontal => width,
                _ => height,
            };
            let size = size.ceil() as i32;
            (size, size, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let style = system_style();
            let (width, height) = (obj.width() as f32, obj.height() as f32);
            if width <= 0.0 || height <= 0.0 {
                return;
            }
            let ink = obj.color();
            let colour = |role| match role {
                hindsight_notation::Role::Ink => ink,
                role => rgba(palette::colour(style, role)),
            };
            match self.shape.get() {
                Shape::Symbol(symbol) => {
                    let side = width.min(height);
                    let (dx, dy) = ((width - side) / 2.0, (height - side) / 2.0);
                    snapshot.translate(&gtk::graphene::Point::new(dx, dy));
                    paint_symbol(snapshot, symbol, side, &colour(symbol.role()));
                }
                Shape::Note(note) => paint_note(snapshot, note, height, &ink),
            }
        }
    }

    impl SymbolIcon {
        /// The natural size in px: a symbol is a square of 0.9 line heights, a note symbol is
        /// twice as tall with the width its outlines need.
        fn size(&self) -> (f32, f32) {
            let line = self.line_height();
            let side = line * SIDE;
            match self.shape.get() {
                Shape::Symbol(_) => (side, side),
                Shape::Note(note) => {
                    let height = side * NOTE_HEIGHT;
                    let extent = note_extent(note);
                    (extent.width() * height / extent.height(), height)
                }
            }
        }

        /// The height of a line of the widget's own font, in px.
        fn line_height(&self) -> f32 {
            let context = self.obj().pango_context();
            let metrics = context.metrics(None, None);
            (metrics.ascent() + metrics.descent()) as f32 / pango::SCALE as f32
        }
    }
}

/// Paints `symbol` into a square of `side` px at the origin.
fn paint_symbol(snapshot: &gtk::Snapshot, symbol: Symbol, side: f32, colour: &gdk::RGBA) {
    let u = |v: f32| v * side;
    let builder = gsk::PathBuilder::new();
    match symbol {
        Symbol::Sharp | Symbol::Flat => {
            let (tip, base) = if symbol == Symbol::Sharp {
                (0.15, 0.82)
            } else {
                (0.85, 0.18)
            };
            builder.move_to(u(0.5), u(tip));
            builder.line_to(u(0.9), u(base));
            builder.line_to(u(0.1), u(base));
            builder.close();
            snapshot.append_fill(&builder.to_path(), gsk::FillRule::Winding, colour);
        }
        Symbol::Early | Symbol::Late => {
            let (tip, back) = if symbol == Symbol::Early {
                (0.28, 0.7)
            } else {
                (0.72, 0.3)
            };
            builder.move_to(u(back), u(0.15));
            builder.line_to(u(tip), u(0.5));
            builder.line_to(u(back), u(0.85));
            stroke(snapshot, &builder.to_path(), u(0.17), None, colour);
        }
        Symbol::Neutral => {
            builder.add_circle(&gtk::graphene::Point::new(u(0.5), u(0.5)), u(0.17));
            snapshot.append_fill(&builder.to_path(), gsk::FillRule::Winding, colour);
        }
        Symbol::Correct => {
            builder.move_to(u(0.16), u(0.54));
            builder.line_to(u(0.4), u(0.78));
            builder.line_to(u(0.85), u(0.24));
            stroke(snapshot, &builder.to_path(), u(0.15), None, colour);
        }
        Symbol::WrongPitch | Symbol::Missed => {
            builder.add_circle(&gtk::graphene::Point::new(u(0.5), u(0.5)), u(0.34));
            let dash = (symbol == Symbol::Missed).then_some([u(0.14), u(0.13)]);
            stroke(snapshot, &builder.to_path(), u(0.12), dash, colour);
        }
    }
}

/// Strokes `path`, dashed with the given dash and gap when `dash` is set.
fn stroke(
    snapshot: &gtk::Snapshot,
    path: &gsk::Path,
    thickness: f32,
    dash: Option<[f32; 2]>,
    colour: &gdk::RGBA,
) {
    let mut builder = gsk::Stroke::builder(thickness)
        .line_cap(gsk::LineCap::Round)
        .line_join(gsk::LineJoin::Round);
    if let Some(dash) = dash {
        builder = builder.dash(&dash);
    }
    snapshot.append_stroke(path, &builder.build(), colour);
}

/// The box of a note symbol in staff spaces, from the head's top-left corner.
struct Extent {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Extent {
    fn width(&self) -> f32 {
        self.right - self.left
    }

    fn height(&self) -> f32 {
        self.bottom - self.top
    }
}

/// The flag glyph of a note value, none for a quarter note.
fn flag_glyph(note: NoteValue) -> Option<Glyph> {
    match note {
        NoteValue::Quarter => None,
        NoteValue::Eighth => Some(Glyph::Flag8thUp),
        NoteValue::Sixteenth => Some(Glyph::Flag16thUp),
        NoteValue::ThirtySecond => Some(Glyph::Flag32ndUp),
    }
}

/// Where the parts of a note symbol sit, in staff spaces with y down and the head's origin at
/// zero: the stem's x and its two ends.
fn stem(note: NoteValue) -> (f32, f32, f32) {
    let se = Glyph::NoteheadBlack
        .stem_up_se()
        .expect("a black notehead has a stem attachment");
    let flag_height = flag_glyph(note).map_or(0.0, |g| g.bounds().height + 0.25);
    let len = STEM_LEN.max(flag_height);
    (se.x - STEM_THICKNESS / 2.0, se.y, se.y - len)
}

/// The box a note symbol takes.
fn note_extent(note: NoteValue) -> Extent {
    let head = Glyph::NoteheadBlack.bounds();
    let (x, _, tip) = stem(note);
    let mut e = Extent {
        left: head.x,
        top: tip,
        right: head.x + head.width,
        bottom: head.y + head.height,
    };
    if let Some(g) = flag_glyph(note) {
        e.right = e.right.max(x - STEM_THICKNESS / 2.0 + g.bounds().width);
    }
    e
}

/// Paints a note symbol: a black head, a stem up and the flags of `note`, scaled to fill
/// `height` px, from the top left of the widget.
fn paint_note(snapshot: &gtk::Snapshot, note: NoteValue, height: f32, ink: &gdk::RGBA) {
    let extent = note_extent(note);
    let scale = height / extent.height();
    let map = |x: f32, y: f32| ((x - extent.left) * scale, (y - extent.top) * scale);

    let outline = |glyph: Glyph, origin: (f32, f32)| {
        let builder = gsk::PathBuilder::new();
        let at = |p: hindsight_notation::Point| map(origin.0 + p.x, origin.1 + p.y);
        for cmd in glyph.outline() {
            use hindsight_notation::PathCmd;
            match *cmd {
                PathCmd::MoveTo(p) => {
                    let (x, y) = at(p);
                    builder.move_to(x, y);
                }
                PathCmd::LineTo(p) => {
                    let (x, y) = at(p);
                    builder.line_to(x, y);
                }
                PathCmd::CubicTo(a, b, c) => {
                    let (a, b, c) = (at(a), at(b), at(c));
                    builder.cubic_to(a.0, a.1, b.0, b.1, c.0, c.1);
                }
                PathCmd::Close => builder.close(),
            }
        }
        builder.to_path()
    };

    snapshot.append_fill(
        &outline(Glyph::NoteheadBlack, (0.0, 0.0)),
        gsk::FillRule::Winding,
        ink,
    );
    let (x, base, tip) = stem(note);
    let (left, top) = map(x - STEM_THICKNESS / 2.0, tip);
    let (right, bottom) = map(x + STEM_THICKNESS / 2.0, base);
    snapshot.append_color(
        ink,
        &gtk::graphene::Rect::new(left, top, right - left, bottom - top),
    );
    if let Some(flag) = flag_glyph(note) {
        snapshot.append_fill(
            &outline(flag, (x - STEM_THICKNESS / 2.0, tip)),
            gsk::FillRule::Winding,
            ink,
        );
    }
}
