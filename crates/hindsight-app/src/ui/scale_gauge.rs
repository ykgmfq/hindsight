//! One scale of the note details: a line with ticks, a hollow ring for the target in the middle
//! and a filled disc for the note's value, painted with GTK's snapshot in the palette colours of
//! the current style. It paints what `present::symbols::Scale` gives and says nothing itself; the
//! words belong to the cell around it.

use std::cell::{Cell, RefCell};

use gtk::glib;
use gtk::glib::subclass::prelude::*;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gsk, pango};
use gtk4 as gtk;
use libadwaita as adw;

use crate::ui::score_canvas::{rgba, system_style};
use hindsight_app::present::palette;
use hindsight_app::present::symbols::Scale;

/// The width of a scale in the side panel, in line heights. It is the same for every range and a
/// minimum the gauge never gives up: a narrow layout moves other things instead.
const REGULAR_WIDTH: f32 = 7.0;
/// The width of a scale in the one-line version, in line heights.
const SMALL_WIDTH: f32 = 4.5;
/// The height of a scale in line heights.
const HEIGHT: f32 = 1.1;
/// The radius of the target ring, as a fraction of the height.
const TARGET_RADIUS: f32 = 0.3;
/// The radius of the value disc, as a fraction of the height; it fits inside the target ring.
const VALUE_RADIUS: f32 = 0.2;
/// The height of a tick and of an end-stop, as fractions of the height.
const TICK_HEIGHT: f32 = 0.35;
const END_HEIGHT: f32 = 0.7;
/// Line widths in px: the line and ticks, the target ring, and an end-stop (heavier where a
/// value past that end sits).
const LINE_WIDTH: f32 = 1.0;
const RING_WIDTH: f32 = 1.5;
const END_WIDTH: f32 = 1.0;
const END_WIDTH_BEYOND: f32 = 3.0;

/// Widget names, so tests can find widgets by name.
pub mod names {
    pub const GAUGE: &str = "scale-gauge";
}

/// How wide a scale is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GaugeSize {
    /// In the side panel.
    Regular,
    /// In the one-line version under the notation.
    Small,
}

impl GaugeSize {
    /// The width in line heights.
    fn width(self) -> f32 {
        match self {
            GaugeSize::Regular => REGULAR_WIDTH,
            GaugeSize::Small => SMALL_WIDTH,
        }
    }
}

glib::wrapper! {
    /// A scale with its target and value markers.
    pub struct ScaleGauge(ObjectSubclass<imp::ScaleGauge>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ScaleGauge {
    /// A gauge that paints `scale` in `size`.
    pub fn new(scale: &Scale, size: GaugeSize) -> ScaleGauge {
        let gauge: ScaleGauge = glib::Object::new();
        gauge.imp().scale.set(*scale);
        gauge.imp().size.set(size);
        gauge
    }

    /// What the gauge paints.
    pub fn scale(&self) -> Scale {
        self.imp().scale.get()
    }

    /// How wide it is drawn.
    pub fn size(&self) -> GaugeSize {
        self.imp().size.get()
    }
}

mod imp {
    use super::*;
    use hindsight_app::present::symbols::ScaleKind;

    pub struct ScaleGauge {
        pub scale: Cell<Scale>,
        pub size: Cell<GaugeSize>,
        style_handlers: RefCell<Vec<glib::SignalHandlerId>>,
    }

    impl Default for ScaleGauge {
        fn default() -> Self {
            ScaleGauge {
                scale: Cell::new(Scale {
                    kind: ScaleKind::Cents,
                    position: 0.0,
                    beyond: false,
                    steps: 5,
                }),
                size: Cell::new(GaugeSize::Regular),
                style_handlers: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ScaleGauge {
        const NAME: &'static str = "HindsightScaleGauge";
        type Type = super::ScaleGauge;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("scale-gauge");
            klass.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for ScaleGauge {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.set_widget_name(names::GAUGE);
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

    impl WidgetImpl for ScaleGauge {
        /// The width is both the minimum and the natural size, so the gauge is never shortened.
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let (width, height) = gauge_extent(&*self.obj(), self.size.get());
            let size = match orientation {
                gtk::Orientation::Horizontal => width,
                _ => height,
            };
            (size, size, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let (width, height) = (obj.width() as f32, obj.height() as f32);
            if width <= 0.0 || height <= 0.0 {
                return;
            }
            let ink = obj.color();
            let value = match self.scale.get().role() {
                hindsight_notation::Role::Ink => ink,
                role => rgba(palette::colour(system_style(), role)),
            };
            paint(snapshot, &self.scale.get(), width, height, &ink, &value);
        }
    }
}

/// The height of a line of the widget's own font, in px.
pub fn line_height(widget: &impl IsA<gtk::Widget>) -> f32 {
    let metrics = widget.pango_context().metrics(None, None);
    (metrics.ascent() + metrics.descent()) as f32 / pango::SCALE as f32
}

/// The width and height in px a scale of `size` takes in the font of `widget`.
pub fn gauge_extent(widget: &impl IsA<gtk::Widget>, size: GaugeSize) -> (i32, i32) {
    let line = line_height(widget);
    (
        (line * size.width()).ceil() as i32,
        (line * HEIGHT).ceil() as i32,
    )
}

/// Paints the line, the ticks, the end-stops, the target ring and the value disc.
fn paint(
    snapshot: &gtk::Snapshot,
    scale: &Scale,
    width: f32,
    height: f32,
    ink: &gdk::RGBA,
    value: &gdk::RGBA,
) {
    // Room at both ends for the end-stop and the disc on it.
    let pad = height * VALUE_RADIUS + END_WIDTH_BEYOND / 2.0;
    let (left, right) = (pad, width - pad);
    let x_of = |position: f64| left + (position as f32 + 1.0) / 2.0 * (right - left);
    let mid_y = height / 2.0;

    let bar = |x: f32, h: f32, w: f32| {
        gtk::graphene::Rect::new(x - w / 2.0, mid_y - h * height / 2.0, w, h * height)
    };
    snapshot.append_color(
        ink,
        &gtk::graphene::Rect::new(left, mid_y - LINE_WIDTH / 2.0, right - left, LINE_WIDTH),
    );
    for tick in Scale::ticks(scale.kind, scale.steps) {
        if tick.abs() < 1.0 {
            snapshot.append_color(ink, &bar(x_of(tick), TICK_HEIGHT, LINE_WIDTH));
        }
    }
    for end in [-1.0, 1.0] {
        let heavy = scale.beyond && scale.position == end;
        let w = if heavy { END_WIDTH_BEYOND } else { END_WIDTH };
        snapshot.append_color(ink, &bar(x_of(end), END_HEIGHT, w));
    }

    let ring = gsk::PathBuilder::new();
    ring.add_circle(
        &gtk::graphene::Point::new(x_of(0.0), mid_y),
        height * TARGET_RADIUS,
    );
    snapshot.append_stroke(&ring.to_path(), &gsk::Stroke::new(RING_WIDTH), ink);

    let disc = gsk::PathBuilder::new();
    disc.add_circle(
        &gtk::graphene::Point::new(x_of(scale.position), mid_y),
        height * VALUE_RADIUS,
    );
    snapshot.append_fill(&disc.to_path(), gsk::FillRule::Winding, value);
}
