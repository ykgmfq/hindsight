//! The status symbols of the note details, drawn as paths so no system font is needed, in the
//! palette hue of their role, and the cell widgets that put a figure, or room for one, in the
//! details.
//!
//! Usage: [`figure_cell`] builds the widget of one [`Cell`] of `present::symbols`;
//! [`blank_cell`] builds an invisible one of the same size; the symbols themselves are
//! [`SymbolIcon`]s that paint one [`Shape`].

use gtk::glib;
use gtk::glib::subclass::prelude::*;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gsk};
use gtk4 as gtk;
use libadwaita as adw;

use crate::i18n::tr;
use crate::ui::scale_gauge::{GaugeSize, ScaleGauge, gauge_extent, line_height};
use crate::ui::score_canvas::{rgba, system_style};
use hindsight_app::present::palette;
use hindsight_app::present::symbols::{Cell, Symbol};

/// The side of a symbol in line heights.
const SIDE: f32 = 0.9;
/// The space between a status symbol and its word, in px.
const SPACING: i32 = 6;

/// Widget names, so tests can find widgets by name.
pub mod names {
    pub const CELL: &str = "figure-cell";
    pub const BLANK: &str = "blank-cell";
    pub const ICON: &str = "symbol-icon";
}

/// What a [`SymbolIcon`] paints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Symbol(Symbol),
}

/// Which figure a cell holds, and so how big a blank one is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKind {
    Cents,
    Onset,
    Status,
}

glib::wrapper! {
    /// One status symbol, sized by the text it stands beside.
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

/// The widget of one figure of the details: its scale alone, or its status symbol and word, or
/// the dash of a missing figure. The words are the tooltip and the accessible description, and the
/// cell takes keyboard focus so that the tooltip shows there too.
pub fn figure_cell(cell: &Cell, size: GaugeSize) -> gtk::Widget {
    let row = gtk::Box::builder()
        .name(names::CELL)
        .orientation(gtk::Orientation::Horizontal)
        .spacing(SPACING)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Start)
        .focusable(true)
        .accessible_role(gtk::AccessibleRole::Group)
        .build();
    if let Some(scale) = &cell.scale {
        row.append(&ScaleGauge::new(scale, size));
    }
    if let Some(symbol) = cell.symbol {
        row.append(&SymbolIcon::new(Shape::Symbol(symbol)));
    }
    if !cell.text.is_empty() {
        row.append(&gtk::Label::builder().label(&cell.text).build());
    }
    if cell.scale.is_none() && cell.symbol.is_none() {
        // A missing figure keeps the height of a scale.
        let height = gauge_extent(&row, size).1;
        row.connect_map(move |row| row.set_height_request(gauge_extent(row, size).1));
        row.set_height_request(height);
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

/// An invisible cell of the size of the real one of `kind`: it holds no scale, symbol or text, is
/// not hidden so it keeps its place, and is neither read nor reachable.
pub fn blank_cell(kind: CellKind, size: GaugeSize) -> gtk::Widget {
    let blank = gtk::Box::builder()
        .name(names::BLANK)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Start)
        .opacity(0.0)
        .focusable(false)
        .can_target(false)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    blank.update_state(&[gtk::accessible::State::Hidden(true)]);
    let fit = move |blank: &gtk::Box| {
        let (width, height) = match kind {
            CellKind::Cents | CellKind::Onset => gauge_extent(blank, size),
            CellKind::Status => status_extent(blank),
        };
        blank.set_size_request(width, height);
    };
    fit(&blank);
    blank.connect_map(fit);
    blank.upcast()
}

/// The size of a status cell: the symbol, then the widest of the status words.
fn status_extent(widget: &gtk::Box) -> (i32, i32) {
    let side = (line_height(widget) * SIDE).ceil() as i32;
    let (mut width, mut height) = (0, side);
    for word in [tr("Correct"), tr("Wrong pitch"), tr("Missed")] {
        let (w, h) = widget.create_pango_layout(Some(&word)).pixel_size();
        width = width.max(w);
        height = height.max(h);
    }
    (side + SPACING + width, height)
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
                shape: Cell::new(Shape::Symbol(Symbol::Correct)),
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
        fn measure(&self, _orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let side = (line_height(&*self.obj()) * SIDE).ceil() as i32;
            (side, side, -1, -1)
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
            let Shape::Symbol(symbol) = self.shape.get();
            let side = width.min(height);
            let (dx, dy) = ((width - side) / 2.0, (height - side) / 2.0);
            snapshot.translate(&gtk::graphene::Point::new(dx, dy));
            paint_symbol(snapshot, symbol, side, &colour(symbol.role()));
        }
    }
}

/// Paints `symbol` into a square of `side` px at the origin.
fn paint_symbol(snapshot: &gtk::Snapshot, symbol: Symbol, side: f32, colour: &gdk::RGBA) {
    let u = |v: f32| v * side;
    let builder = gsk::PathBuilder::new();
    match symbol {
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
