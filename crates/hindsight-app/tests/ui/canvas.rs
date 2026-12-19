//! The score canvas: layout at the fixed staff size, culling, style following, selection, the
//! keyboard model and the mark layer, over real notation from the engine.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk4 as gtk;
use gtk4::{gdk, gio, gsk};
use libadwaita as adw;

use hindsight_core::Notation;
use hindsight_notation::{
    AboveShape, BelowShape, DEFAULT_STAFF_SPACE, HeadShape, Mark, Role, Tier,
};

use hindsight_app::present::pages::{SystemSpan, page_of_measure, paginate};
use hindsight_app::present::palette::{self, Style};

use crate::Test;
use crate::support::{self, TestSession};
use crate::ui::score_canvas::{ScoreCanvas, Turn};

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "canvas::fixed_staff_size_and_text_scale",
            staff_size_and_text_scale,
        ),
        Test::new("canvas::lays_out_again_on_width_change", relayout_on_width),
        Test::new("canvas::no_zoom", no_zoom),
        Test::new(
            "canvas::scrolls_horizontally_only_for_wide_measures",
            horizontal_scroll,
        ),
        Test::new("canvas::paints_only_visible_systems", culling),
        Test::new(
            "canvas::repaints_on_style_notifications",
            style_notifications,
        ),
        Test::new("canvas::click_selects_through_note_at", click_selects),
        Test::new("canvas::arrow_keys_move_along_order", arrow_keys),
        Test::new("canvas::home_end_and_pages", home_end_pages),
        Test::new("canvas::enter_and_escape", enter_and_escape),
        Test::new(
            "canvas::selection_survives_relayout",
            selection_survives_relayout,
        ),
        Test::new("canvas::marks_appear_and_follow_layout", marks_layer),
        Test::new(
            "canvas::follows_light_dark_and_high_contrast",
            follows_style,
        ),
        Test::new("canvas::paged_count_follows_the_height", paged_count),
        Test::new(
            "canvas::paged_paints_exactly_the_current_page",
            paged_paints_the_page,
        ),
        Test::new("canvas::paged_is_inert", paged_inert),
        Test::new("canvas::paged_turn_stops_at_both_ends", paged_turns),
        Test::new("canvas::paged_reports_page_changes", paged_signal),
        Test::new(
            "canvas::paged_keeps_the_anchor_across_a_resize",
            paged_anchor,
        ),
        Test::new(
            "canvas::first_visible_measure_and_scroll_to_measure_agree",
            visible_measure,
        ),
    ]
}

/// Sets the system text scale for a test and restores it afterwards.
struct TextScale {
    settings: gtk::Settings,
    before: i32,
}

impl TextScale {
    /// Sets the text scale and returns the guard that restores the old one.
    fn set(scale: f32) -> TextScale {
        let settings = gtk::Settings::default().expect("default settings");
        let before = settings.gtk_xft_dpi();
        let guard = TextScale { settings, before };
        guard.change(scale);
        guard
    }

    /// Sets the text scale again while the guard lives.
    fn change(&self, scale: f32) {
        self.settings
            .set_gtk_xft_dpi((scale * 96.0 * 1024.0).round() as i32);
    }
}

impl Drop for TextScale {
    fn drop(&mut self) {
        self.settings.set_gtk_xft_dpi(self.before);
    }
}

/// Puts the style back to the system default.
struct SchemeGuard;

impl Drop for SchemeGuard {
    fn drop(&mut self) {
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        high_contrast(false);
    }
}

/// The notation of a score fixture imported into the session.
fn notation(session: &TestSession, file: &str) -> Notation {
    let id = crate::report::import(&session.session, file);
    (*session
        .session
        .notation(&id)
        .expect("notation of the score"))
    .clone()
}

/// A canvas in a scrolled window of a fixed size.
struct Fixture {
    _window: gtk::Window,
    scrolled: gtk::ScrolledWindow,
    canvas: ScoreCanvas,
    _session: TestSession,
}

/// Shows a score fixture on a canvas of the given size and waits for its first layout.
fn open(file: &str, width: i32, height: i32, reserve: bool) -> Fixture {
    let session = TestSession::new();
    let canvas = ScoreCanvas::new();
    canvas.set_reserve_mark_room(reserve);
    canvas.set_notation(Some(notation(&session, file)));
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&canvas)
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .build();
    // A fixed-size frame in a large window: the size of the canvas is the request of the frame,
    // not the compositor's decision.
    scrolled.set_size_request(width, height);
    let frame = gtk::Fixed::new();
    frame.put(&scrolled, 0.0, 0.0);
    let window = gtk::Window::builder()
        .default_width(1100)
        .default_height(760)
        .child(&frame)
        .build();
    window.present();
    assert!(
        support::wait_for(|| canvas.is_mapped() && canvas.layout().is_some()),
        "the canvas did not lay out"
    );
    support::settle();
    Fixture {
        _window: window,
        scrolled,
        canvas,
        _session: session,
    }
}

impl Fixture {
    /// Changes the size of the frame the canvas sits in.
    fn resize(&self, width: i32, height: i32) {
        self.scrolled.set_size_request(width, height);
    }
}

/// Queues a redraw and waits until the canvas has painted.
fn paint(canvas: &ScoreCanvas) {
    let before = canvas.snapshot_count();
    canvas.queue_draw();
    assert!(
        support::wait_for(|| canvas.snapshot_count() > before),
        "the canvas did not paint"
    );
}

/// The canvas's event controller of type `T`.
fn controller<T: IsA<gtk::EventController> + IsA<glib::Object>>(canvas: &ScoreCanvas) -> T {
    canvas
        .observe_controllers()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .find_map(|o| o.downcast::<T>().ok())
        .expect("controller installed")
}

/// Sends a key press with modifiers to the canvas; true when the canvas handled it.
fn press_with(canvas: &ScoreCanvas, key: gdk::Key, state: gdk::ModifierType) -> bool {
    let keys: gtk::EventControllerKey = controller(canvas);
    keys.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &state])
}

/// Sends a key press without modifiers.
fn press(canvas: &ScoreCanvas, key: gdk::Key) -> bool {
    press_with(canvas, key, gdk::ModifierType::empty())
}

/// Sends a primary-button click at a point of the canvas.
fn click(canvas: &ScoreCanvas, x: f64, y: f64) {
    let gesture: gtk::GestureClick = controller(canvas);
    gesture.emit_by_name::<()>("pressed", &[&1i32, &x, &y]);
}

/// Appends every fill, stroke and text colour in a render node to `out`.
fn colours(node: &gsk::RenderNode, out: &mut Vec<gdk::RGBA>) {
    if let Some(n) = node.downcast_ref::<gsk::ContainerNode>() {
        for i in 0..n.n_children() {
            colours(&n.child(i), out);
        }
    } else if let Some(n) = node.downcast_ref::<gsk::FillNode>() {
        colours(&n.child(), out);
    } else if let Some(n) = node.downcast_ref::<gsk::StrokeNode>() {
        colours(&n.child(), out);
    } else if let Some(n) = node.downcast_ref::<gsk::TransformNode>() {
        colours(&n.child(), out);
    } else if let Some(n) = node.downcast_ref::<gsk::ColorNode>() {
        out.push(n.color());
    } else if let Some(n) = node.downcast_ref::<gsk::TextNode>() {
        out.push(n.color());
    }
}

/// The colours in the render nodes of the systems the last snapshot painted.
fn painted_colours(canvas: &ScoreCanvas) -> Vec<gdk::RGBA> {
    let mut out = Vec::new();
    for system in canvas.painted_systems() {
        if let Some(node) = canvas.cached_node(system) {
            colours(&node, &mut out);
        }
    }
    out
}

/// The GDK form of a palette colour.
fn rgba(c: palette::Rgba) -> gdk::RGBA {
    gdk::RGBA::new(c.r, c.g, c.b, c.a)
}

/// The staff size is fixed, and only the system text scale changes it.
fn staff_size_and_text_scale() {
    let scale = TextScale::set(1.0);
    let f = open("scale_g_major.musicxml", 700, 400, false);
    let layout = f.canvas.layout().unwrap();
    assert_eq!(layout.staff_space, DEFAULT_STAFF_SPACE);
    assert_eq!(f.canvas.request().staff_space, DEFAULT_STAFF_SPACE);
    assert_eq!(f.canvas.request().width, f.canvas.width() as f32);
    assert!(!f.canvas.request().reserve_mark_room);

    let before = f.canvas.layout_count();
    scale.change(1.5);
    assert!(support::wait_for(|| {
        f.canvas
            .layout()
            .is_some_and(|l| l.staff_space == DEFAULT_STAFF_SPACE * 1.5)
    }));
    assert!(f.canvas.layout_count() > before);
    assert_eq!(f.canvas.text_scale(), 1.5);
}

/// A wider canvas lays out again with the same staff size.
fn relayout_on_width() {
    let _scale = TextScale::set(1.0);
    let f = open("scale_g_major.musicxml", 500, 400, false);
    let width = f.canvas.width();
    let before = f.canvas.layout_count();
    f.resize(width + 300, 400);
    assert!(
        support::wait_for(
            || f.canvas.width() > width && f.canvas.request().width == f.canvas.width() as f32
        ),
        "the window did not widen"
    );
    assert!(f.canvas.layout_count() > before);
    assert_eq!(
        f.canvas.layout().unwrap().staff_space,
        DEFAULT_STAFF_SPACE,
        "width changes keep the staff size"
    );
}

/// The canvas has no zoom property and ignores the zoom shortcuts.
fn no_zoom() {
    let _scale = TextScale::set(1.0);
    let f = open("scale_g_major.musicxml", 700, 400, false);
    assert!(f.canvas.find_property("zoom").is_none());
    let ctrl = gdk::ModifierType::CONTROL_MASK;
    for key in [
        gdk::Key::plus,
        gdk::Key::minus,
        gdk::Key::equal,
        gdk::Key::_0,
    ] {
        assert!(!press_with(&f.canvas, key, ctrl));
    }
    assert_eq!(f.canvas.layout().unwrap().staff_space, DEFAULT_STAFF_SPACE);
    assert!(
        f.canvas
            .list_properties()
            .iter()
            .all(|p| !p.name().contains("zoom"))
    );
    assert!(f.canvas.layout().unwrap().staff_space > 0.0);
}

/// Horizontal scrolling appears only when a measure is wider than the window.
fn horizontal_scroll() {
    let scale = TextScale::set(1.0);
    let f = open("suite_prelude.musicxml", 900, 500, false);
    let h = f.scrolled.hadjustment();
    assert!(
        h.upper() <= h.page_size() + 0.5,
        "no horizontal scrolling when every measure fits"
    );

    scale.change(4.0);
    assert!(support::wait_for(|| {
        f.canvas
            .layout()
            .is_some_and(|l| l.staff_space == 4.0 * DEFAULT_STAFF_SPACE)
    }));
    support::settle();
    let layout = f.canvas.layout().unwrap();
    assert!(
        layout.width > f.canvas.width() as f32,
        "a measure wider than the window gets a system of its own"
    );
    assert!(h.upper() >= f64::from(layout.width) - 0.5);
    assert!(h.upper() > h.page_size());
}

/// Only the systems in view are painted, and their nodes stay cached.
fn culling() {
    let _scale = TextScale::set(1.0);
    let f = open("suite_prelude.musicxml", 420, 220, false);
    let layout = f.canvas.layout().unwrap();
    let systems = layout.systems.len();
    assert!(
        systems >= 4,
        "the fixture needs several systems, has {systems}"
    );
    paint(&f.canvas);

    let top = f.canvas.painted_systems();
    assert!(top.contains(&0));
    assert!(top.len() < systems, "painted {top:?} of {systems}");
    assert!(f.canvas.nodes_built() as usize <= top.len());

    let v = f.scrolled.vadjustment();
    v.set_value(v.upper());
    paint(&f.canvas);
    let bottom = f.canvas.painted_systems();
    assert!(bottom.contains(&(systems - 1)));
    assert!(!bottom.contains(&0));
    assert!(bottom.len() < systems);
    assert!(f.canvas.cached_node(systems - 1).is_some());
    assert!(
        f.canvas.cached_node(systems - 1).is_some() && f.canvas.cached_node(0).is_some(),
        "systems that were painted stay cached"
    );

    let built = f.canvas.nodes_built();
    paint(&f.canvas);
    assert_eq!(
        f.canvas.nodes_built(),
        built,
        "a repaint reuses the cached nodes"
    );
}

/// Each style notification repaints with rebuilt render nodes.
fn style_notifications() {
    let _scale = TextScale::set(1.0);
    let f = open("scale_g_major.musicxml", 700, 400, false);
    paint(&f.canvas);
    let manager = adw::StyleManager::default();

    for property in ["dark", "high-contrast", "accent-color"] {
        let (built, snapshots) = (f.canvas.nodes_built(), f.canvas.snapshot_count());
        manager.notify(property);
        assert!(
            support::wait_for(|| f.canvas.snapshot_count() > snapshots),
            "no repaint on notify::{property}"
        );
        assert!(
            f.canvas.nodes_built() > built,
            "notify::{property} did not rebuild the render nodes"
        );
    }
}

/// The widget-space centre of the notehead of `order`.
fn head_centre(canvas: &ScoreCanvas, order: usize) -> (f64, f64) {
    let layout = canvas.layout().unwrap();
    let entry = layout.notes().find(|n| n.order == order).unwrap();
    (
        f64::from(entry.head.x + entry.head.width / 2.0),
        f64::from(entry.head.y + entry.head.height / 2.0),
    )
}

/// Collects the ids of the notes the player selects.
fn record_selection(canvas: &ScoreCanvas) -> Rc<RefCell<Vec<String>>> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    canvas.connect_note_selected(move |_, id| sink.borrow_mut().push(id.to_owned()));
    seen
}

/// A click selects the note under it, and a click on empty space keeps the selection.
fn click_selects() {
    let _scale = TextScale::set(1.0);
    let f = open("scale_g_major.musicxml", 700, 400, false);
    let seen = record_selection(&f.canvas);
    let layout = f.canvas.layout().unwrap();
    let target = layout.notes().nth(3).unwrap().clone();
    assert_eq!(f.canvas.selected_order(), None);

    let (x, y) = head_centre(&f.canvas, target.order);
    click(&f.canvas, x, y);
    assert_eq!(f.canvas.selected_order(), Some(target.order));
    assert_eq!(
        f.canvas.selected_note_id().as_deref(),
        Some(target.note_id.as_str())
    );
    assert_eq!(*seen.borrow(), vec![target.note_id.clone()]);
    assert!(f.canvas.is_focus());
    assert!(
        layout.note(&target.note_id).is_some(),
        "the id is an engine note id"
    );
    let (x, y) = (
        f64::from(layout.width) - 2.0,
        f64::from(layout.height) - 2.0,
    );
    let empty = hindsight_notation::Point {
        x: x as f32,
        y: y as f32,
    };
    assert!(layout.note_at(empty).is_none());
    click(&f.canvas, x, y);
    assert_eq!(
        f.canvas.selected_order(),
        Some(target.order),
        "a click away from every note keeps the selection"
    );
    paint(&f.canvas);
}

/// The arrow keys move the selection by note and by system.
fn arrow_keys() {
    let _scale = TextScale::set(1.0);
    let f = open("suite_prelude.musicxml", 420, 400, false);
    let layout = f.canvas.layout().unwrap();
    let count = layout.notes().count();
    assert!(count > 8);

    assert!(press(&f.canvas, gdk::Key::Right));
    assert_eq!(
        f.canvas.selected_order(),
        Some(0),
        "the first arrow selects the first note"
    );
    assert!(press(&f.canvas, gdk::Key::Right));
    assert!(press(&f.canvas, gdk::Key::Right));
    assert_eq!(f.canvas.selected_order(), Some(2));
    assert!(press(&f.canvas, gdk::Key::Left));
    assert_eq!(f.canvas.selected_order(), Some(1));
    for _ in 0..5 {
        press(&f.canvas, gdk::Key::Left);
    }
    assert_eq!(
        f.canvas.selected_order(),
        Some(0),
        "the selection stops at the first note"
    );

    let system_of = |c: &ScoreCanvas| {
        let order = c.selected_order().unwrap();
        c.layout()
            .unwrap()
            .notes()
            .find(|n| n.order == order)
            .unwrap()
            .system_index
    };
    assert_eq!(system_of(&f.canvas), 0);
    assert!(press(&f.canvas, gdk::Key::Down));
    assert_eq!(system_of(&f.canvas), 1);
    assert!(press(&f.canvas, gdk::Key::Up));
    assert_eq!(system_of(&f.canvas), 0);
    assert!(press(&f.canvas, gdk::Key::Up));
    assert_eq!(system_of(&f.canvas), 0, "no system above the first");

    let seen = record_selection(&f.canvas);
    press(&f.canvas, gdk::Key::Right);
    assert_eq!(seen.borrow().len(), 1);
    let id = seen.borrow()[0].clone();
    assert!(layout.note(&id).is_some());
}

/// Home and End jump to the first and last note, and the page keys move by about a screen.
fn home_end_pages() {
    let _scale = TextScale::set(1.0);
    let f = open("suite_prelude.musicxml", 420, 220, false);
    let layout = f.canvas.layout().unwrap();
    let last = layout.notes().count() - 1;

    assert!(press(&f.canvas, gdk::Key::End));
    assert_eq!(f.canvas.selected_order(), Some(last));
    assert!(press(&f.canvas, gdk::Key::Home));
    assert_eq!(f.canvas.selected_order(), Some(0));

    let system_of = |c: &ScoreCanvas| {
        let order = c.selected_order().unwrap();
        c.layout()
            .unwrap()
            .notes()
            .find(|n| n.order == order)
            .unwrap()
            .system_index
    };
    let v = f.scrolled.vadjustment();
    assert!(press(&f.canvas, gdk::Key::Page_Down));
    let after_down = system_of(&f.canvas);
    assert!(after_down >= 1, "Page Down moves down");
    assert!(
        v.value() > 0.0 || layout.height <= f.canvas.height() as f32,
        "the selection stays in view"
    );
    assert!(press(&f.canvas, gdk::Key::Page_Down));
    assert!(system_of(&f.canvas) >= after_down);
    assert!(press(&f.canvas, gdk::Key::Page_Up));
    assert!(system_of(&f.canvas) < layout.systems.len());
    for _ in 0..layout.systems.len() {
        press(&f.canvas, gdk::Key::Page_Up);
    }
    assert_eq!(system_of(&f.canvas), 0);
}

/// Enter asks for the note details and Escape clears the selection, each only with a selection.
fn enter_and_escape() {
    let _scale = TextScale::set(1.0);
    let f = open("scale_g_major.musicxml", 700, 400, false);
    let requested = Rc::new(Cell::new(0));
    let cleared = Rc::new(Cell::new(0));
    let (r, c) = (requested.clone(), cleared.clone());
    f.canvas
        .connect_details_requested(move |_| r.set(r.get() + 1));
    f.canvas
        .connect_selection_cleared(move |_| c.set(c.get() + 1));

    assert!(
        !press(&f.canvas, gdk::Key::Return),
        "nothing to show without a selection"
    );
    assert!(
        !press(&f.canvas, gdk::Key::Escape),
        "Escape passes on without a selection"
    );
    assert_eq!((requested.get(), cleared.get()), (0, 0));

    press(&f.canvas, gdk::Key::Right);
    assert!(press(&f.canvas, gdk::Key::Return));
    assert_eq!(requested.get(), 1);
    assert!(
        f.canvas.selected_order().is_some(),
        "Enter keeps the selection"
    );

    assert!(press(&f.canvas, gdk::Key::Escape));
    assert_eq!(cleared.get(), 1);
    assert_eq!(f.canvas.selected_order(), None);
    assert_eq!(f.canvas.selected_note_id(), None);
}

/// A selection by note id outlives a new layout.
fn selection_survives_relayout() {
    let _scale = TextScale::set(1.0);
    let f = open("scale_g_major.musicxml", 700, 400, false);
    let layout = f.canvas.layout().unwrap();
    let id = layout.notes().nth(5).unwrap().note_id.clone();

    f.canvas.select_note(Some(&id));
    assert_eq!(f.canvas.selected_note_id().as_deref(), Some(id.as_str()));
    let order = f.canvas.selected_order().unwrap();

    let width = f.canvas.width();
    f.resize(width + 200, 400);
    assert!(support::wait_for(
        || f.canvas.width() > width && f.canvas.request().width == f.canvas.width() as f32
    ));
    assert_eq!(f.canvas.selected_note_id().as_deref(), Some(id.as_str()));
    assert_eq!(f.canvas.selected_order(), Some(order));

    f.canvas.select_note(None);
    assert_eq!(f.canvas.selected_order(), None);
}

/// An above, a below and a head mark on the first three notes.
fn sample_marks(canvas: &ScoreCanvas) -> Vec<Mark> {
    let layout = canvas.layout().unwrap();
    let ids: Vec<String> = layout.notes().take(3).map(|n| n.note_id.clone()).collect();
    vec![
        Mark::Above {
            note_id: ids[0].clone(),
            shape: AboveShape::TriangleUp,
            tier: Tier::new(3).unwrap(),
            role: Role::Sharp,
        },
        Mark::Below {
            note_id: ids[1].clone(),
            shape: BelowShape::ChevronLeft,
            tier: Tier::new(2).unwrap(),
            role: Role::Early,
        },
        Mark::Head {
            note_id: ids[2].clone(),
            shape: HeadShape::Ring,
            role: Role::Attention,
        },
    ]
}

/// Whether `c` is among `colours`.
fn has(colours: &[gdk::RGBA], c: gdk::RGBA) -> bool {
    colours.contains(&c)
}

/// Marks are painted in their palette colours, follow a new layout and go away when cleared.
fn marks_layer() {
    let _scale = TextScale::set(1.0);
    let f = open("scale_g_major.musicxml", 700, 400, true);
    paint(&f.canvas);
    let style = Style::Light;
    let sharp = rgba(palette::colour(style, Role::Sharp));
    let before = painted_colours(&f.canvas);
    assert!(!has(&before, sharp), "no marks before they are set");
    assert!(f.canvas.layout().unwrap().reserve_mark_room);

    let nodes = f.canvas.nodes_built();
    f.canvas.set_marks(sample_marks(&f.canvas));
    paint(&f.canvas);
    assert!(f.canvas.nodes_built() > nodes, "marks repaint the systems");
    let after = painted_colours(&f.canvas);
    for role in [Role::Sharp, Role::Early, Role::Attention] {
        assert!(
            has(&after, rgba(palette::colour(style, role))),
            "{role:?} is painted"
        );
    }

    let layout_before = f.canvas.layout().unwrap();
    let width = f.canvas.width();
    f.resize(width + 250, 400);
    assert!(support::wait_for(
        || f.canvas.width() > width && f.canvas.request().width == f.canvas.width() as f32
    ));
    paint(&f.canvas);
    assert!(
        has(&painted_colours(&f.canvas), sharp),
        "marks follow a new layout"
    );
    assert_ne!(f.canvas.layout().unwrap().width, layout_before.width);

    f.canvas.set_marks(Vec::new());
    paint(&f.canvas);
    assert!(
        !has(&painted_colours(&f.canvas), sharp),
        "empty marks remove the layer"
    );
}

/// The accessibility setting libadwaita follows; the in-memory settings backend keeps it private
/// to the test process.
fn high_contrast(on: bool) {
    let settings = gio::Settings::new("org.gnome.desktop.a11y.interface");
    settings
        .set_boolean("high-contrast", on)
        .expect("set high contrast");
}

/// Forces the style, then waits until the style manager reports it.
fn force(style: Style) {
    let manager = adw::StyleManager::default();
    match style {
        Style::Light => {
            high_contrast(false);
            manager.set_color_scheme(adw::ColorScheme::ForceLight);
            assert!(support::wait_for(
                || !manager.is_dark() && !manager.is_high_contrast()
            ));
        }
        Style::Dark => {
            manager.set_color_scheme(adw::ColorScheme::ForceDark);
            assert!(support::wait_for(|| manager.is_dark()));
        }
        Style::HighContrast => {
            manager.set_color_scheme(adw::ColorScheme::ForceLight);
            high_contrast(true);
            assert!(
                support::wait_for(|| manager.is_high_contrast() && !manager.is_dark()),
                "high contrast could not be forced"
            );
        }
    }
    support::settle();
}

/// The canvas repaints in the palette of the light, dark and high-contrast styles.
fn follows_style() {
    let _scale = TextScale::set(1.0);
    let _restore = SchemeGuard;
    let f = open("scale_g_major.musicxml", 700, 400, true);
    force(Style::Light);
    f.canvas.set_marks(sample_marks(&f.canvas));
    paint(&f.canvas);

    let light = painted_colours(&f.canvas);
    assert!(has(
        &light,
        rgba(palette::colour(Style::Light, Role::Sharp))
    ));
    let mut seen = vec![(Style::Light, f.canvas.color())];
    for style in [Style::Dark, Style::HighContrast, Style::Dark, Style::Light] {
        let snapshots = f.canvas.snapshot_count();
        force(style);
        assert!(
            support::wait_for(|| f.canvas.snapshot_count() > snapshots),
            "{style:?}: no repaint after the style changed"
        );
        paint(&f.canvas);
        let painted = painted_colours(&f.canvas);
        for role in [Role::Sharp, Role::Early, Role::Attention] {
            assert!(
                has(&painted, rgba(palette::colour(style, role))),
                "{style:?}: {role:?} not painted in the palette colour"
            );
        }
        assert!(
            has(&painted, f.canvas.color()),
            "{style:?}: the ink is not the widget colour"
        );
        seen.push((style, f.canvas.color()));
    }
    let ink = |style: Style| {
        seen.iter()
            .find(|(s, _)| *s == style)
            .map(|(_, c)| *c)
            .unwrap()
    };
    assert_ne!(ink(Style::Light), ink(Style::Dark), "dark changes the ink");
}

/// A paged canvas of a fixed size, in a plain frame.
struct Paged {
    _window: gtk::Window,
    frame: gtk::Fixed,
    canvas: ScoreCanvas,
    _session: TestSession,
}

/// Shows a score fixture on a paged canvas of the given size and waits for its first layout.
fn open_paged(file: &str, width: i32, height: i32) -> Paged {
    let session = TestSession::new();
    let canvas = ScoreCanvas::new();
    canvas.set_reserve_mark_room(false);
    canvas.set_paged(true);
    canvas.set_notation(Some(notation(&session, file)));
    canvas.set_size_request(width, height);
    let frame = gtk::Fixed::new();
    frame.put(&canvas, 0.0, 0.0);
    let window = gtk::Window::builder()
        .default_width(1100)
        .default_height(760)
        .child(&frame)
        .build();
    window.present();
    assert!(
        support::wait_for(|| canvas.is_mapped()
            && canvas.layout().is_some()
            && canvas.height() == height
            && canvas.page_count() > 0),
        "the paged canvas did not lay out"
    );
    support::settle();
    Paged {
        _window: window,
        frame,
        canvas,
        _session: session,
    }
}

impl Paged {
    /// Changes the size of the canvas and waits until it has it and has cut its pages.
    fn resize(&self, width: i32, height: i32) {
        self.canvas.set_size_request(width, height);
        assert!(
            support::wait_for(|| self.canvas.width() == width && self.canvas.height() == height),
            "the canvas did not resize"
        );
        support::settle();
    }
}

/// The spans of a canvas's layout, as the pagination sees them.
fn spans(canvas: &ScoreCanvas) -> Vec<SystemSpan> {
    canvas
        .layout()
        .unwrap()
        .systems
        .iter()
        .map(|s| SystemSpan {
            first_measure: s.measures.start,
            top: s.bounds.y,
            bottom: s.bounds.y + s.bounds.height,
        })
        .collect()
}

/// The page count follows the height the canvas is given.
fn paged_count() {
    let _scale = TextScale::set(1.0);
    let f = open_paged("suite_prelude.musicxml", 420, 220);
    let systems = f.canvas.layout().unwrap().systems.len();
    assert!(systems >= 4, "the fixture needs several systems");
    let short = f.canvas.page_count();
    assert!(short >= 2, "{short} pages of {systems} systems at 220");
    assert!(short <= systems);

    f.resize(420, 5000);
    assert_eq!(f.canvas.page_count(), 1, "everything fits one tall page");

    f.resize(420, 60);
    assert_eq!(
        f.canvas.page_count(),
        systems,
        "a page too short for any system holds one system"
    );
    assert_eq!(
        f.canvas.page_count(),
        paginate(&spans(&f.canvas), 60.0).len()
    );
}

/// A snapshot draws the systems of the current page and no others.
fn paged_paints_the_page() {
    let _scale = TextScale::set(1.0);
    let f = open_paged("suite_prelude.musicxml", 420, 260);
    let pages = paginate(&spans(&f.canvas), f.canvas.height() as f32);
    assert!(pages.len() >= 2);

    paint(&f.canvas);
    let first: Vec<usize> = pages.ranges[0].clone().collect();
    assert_eq!(f.canvas.painted_systems(), first);

    assert!(f.canvas.turn(Turn::Next));
    paint(&f.canvas);
    let second: Vec<usize> = pages.ranges[1].clone().collect();
    assert_eq!(f.canvas.painted_systems(), second);

    assert!(f.canvas.turn(Turn::Last));
    paint(&f.canvas);
    let last: Vec<usize> = pages.ranges[pages.len() - 1].clone().collect();
    assert_eq!(f.canvas.painted_systems(), last);
}

/// A paged canvas selects nothing, handles no key, takes no focus and shows no marks.
fn paged_inert() {
    let _scale = TextScale::set(1.0);
    let f = open_paged("scale_g_major.musicxml", 700, 400);
    assert!(f.canvas.is_paged());
    assert!(!f.canvas.is_focusable(), "a page cannot take the focus");

    let layout = f.canvas.layout().unwrap();
    let head = layout.notes().next().unwrap().head;
    click(
        &f.canvas,
        f64::from(head.x + head.width / 2.0),
        f64::from(head.y + head.height / 2.0),
    );
    assert_eq!(f.canvas.selected_order(), None, "a click selects nothing");

    for key in [
        gdk::Key::Left,
        gdk::Key::Right,
        gdk::Key::Up,
        gdk::Key::Down,
        gdk::Key::Home,
        gdk::Key::End,
        gdk::Key::Page_Down,
        gdk::Key::Return,
        gdk::Key::Escape,
    ] {
        assert!(!press(&f.canvas, key), "{key:?} is not the canvas's");
    }
    assert_eq!(f.canvas.selected_order(), None);

    let id = layout.notes().next().unwrap().note_id.clone();
    f.canvas.select_note(Some(&id));
    assert_eq!(f.canvas.selected_note_id(), None, "nothing can be selected");

    let nodes = f.canvas.nodes_built();
    f.canvas.set_marks(sample_marks(&f.canvas));
    paint(&f.canvas);
    let sharp = rgba(palette::colour(Style::Light, Role::Sharp));
    assert!(
        !has(&painted_colours(&f.canvas), sharp),
        "marks are never drawn on a page"
    );
    assert!(f.canvas.nodes_built() >= nodes);
}

/// `turn` stops at both ends and says whether the page changed.
fn paged_turns() {
    let _scale = TextScale::set(1.0);
    let f = open_paged("suite_prelude.musicxml", 420, 260);
    let count = f.canvas.page_count();
    assert!(count >= 3, "{count} pages");
    assert_eq!(f.canvas.current_page(), 0);

    assert!(!f.canvas.turn(Turn::Previous), "no page before the first");
    assert!(!f.canvas.turn(Turn::First), "already on the first");
    assert_eq!(f.canvas.current_page(), 0);

    assert!(f.canvas.turn(Turn::Next));
    assert_eq!(f.canvas.current_page(), 1);
    assert!(f.canvas.turn(Turn::Previous));
    assert_eq!(f.canvas.current_page(), 0);

    assert!(f.canvas.turn(Turn::Last));
    assert_eq!(f.canvas.current_page(), count - 1);
    assert!(!f.canvas.turn(Turn::Next), "no page after the last");
    assert!(!f.canvas.turn(Turn::Last));
    assert_eq!(f.canvas.current_page(), count - 1);

    assert!(f.canvas.turn(Turn::First));
    assert_eq!(f.canvas.current_page(), 0);

    let layout_spans = spans(&f.canvas);
    let pages = paginate(&layout_spans, f.canvas.height() as f32);
    assert!(f.canvas.turn(Turn::Next));
    assert_eq!(
        f.canvas.anchor_measure(),
        layout_spans[pages.ranges[1].start].first_measure,
        "a turn moves the anchor to the first measure of the new page"
    );
}

/// `page-changed` carries the zero-based page and the count, when either changes.
fn paged_signal() {
    let _scale = TextScale::set(1.0);
    let f = open_paged("suite_prelude.musicxml", 420, 260);
    let seen = Rc::new(RefCell::new(Vec::<(usize, usize)>::new()));
    {
        let seen = seen.clone();
        f.canvas
            .connect_page_changed(move |_, page, count| seen.borrow_mut().push((page, count)));
    }
    let count = f.canvas.page_count();

    assert!(f.canvas.turn(Turn::Next));
    assert_eq!(seen.borrow().as_slice(), &[(1, count)]);
    assert!(!f.canvas.turn(Turn::First) || f.canvas.current_page() == 0);
    f.canvas.turn(Turn::First);
    seen.borrow_mut().clear();
    f.canvas.turn(Turn::Previous);
    assert!(seen.borrow().is_empty(), "no signal when nothing turned");

    f.resize(420, 5000);
    assert_eq!(
        seen.borrow().last().copied(),
        Some((0, 1)),
        "a re-cut reports the new count"
    );
}

/// After a width change the page that holds the anchor measure is shown.
fn paged_anchor() {
    let _scale = TextScale::set(1.0);
    let f = open_paged("suite_prelude.musicxml", 600, 260);
    let before = spans(&f.canvas);
    let target = before[before.len() - 1].first_measure;
    f.canvas.set_anchor_measure(target);
    let pages = paginate(&before, f.canvas.height() as f32);
    assert_eq!(
        f.canvas.current_page(),
        page_of_measure(&pages, &before, target),
        "setting the anchor shows its page"
    );
    assert_eq!(f.canvas.current_page(), pages.len() - 1);

    f.resize(300, 260);
    let after = spans(&f.canvas);
    assert_ne!(after.len(), before.len(), "the width changed the systems");
    let pages = paginate(&after, f.canvas.height() as f32);
    let page = f.canvas.current_page();
    assert_eq!(page, page_of_measure(&pages, &after, target));
    let held: Vec<usize> = pages.ranges[page]
        .clone()
        .map(|i| after[i].first_measure)
        .collect();
    let system = after
        .iter()
        .rposition(|s| s.first_measure <= target)
        .unwrap();
    assert!(
        pages.ranges[page].contains(&system),
        "the anchor's system is on page {page} with {held:?}"
    );
    assert_eq!(
        f.canvas.anchor_measure(),
        target,
        "a re-cut keeps the anchor"
    );

    f.resize(600, 260);
    assert_eq!(f.canvas.anchor_measure(), target);
    assert_eq!(
        f.canvas.current_page(),
        page_of_measure(
            &paginate(&spans(&f.canvas), 260.0),
            &spans(&f.canvas),
            target
        )
    );
    let _ = &f.frame;
}

/// The first visible measure and the scroll to a measure are each other's inverse by system.
fn visible_measure() {
    let _scale = TextScale::set(1.0);
    let f = open("suite_prelude.musicxml", 420, 220, false);
    let layout = f.canvas.layout().unwrap();
    let systems = &layout.systems;
    assert!(systems.len() >= 4);
    assert_eq!(
        f.canvas.first_visible_measure(),
        0,
        "unscrolled shows the start"
    );

    let v = f.scrolled.vadjustment();
    v.set_value(f64::from(systems[2].bounds.y));
    assert_eq!(f.canvas.first_visible_measure(), systems[2].measures.start);

    v.set_value(0.0);
    f.canvas.scroll_to_measure(systems[3].measures.end - 1);
    let wanted = f64::from(systems[3].bounds.y).min(v.upper() - v.page_size());
    assert!(
        (v.value() - wanted).abs() < 1.0,
        "{} vs {wanted}",
        v.value()
    );

    v.set_value(0.0);
    f.canvas.scroll_to_measure(1_000_000);
    let last = systems.len() - 1;
    let wanted = f64::from(systems[last].bounds.y).min(v.upper() - v.page_size());
    assert!(
        (v.value() - wanted).abs() < 1.0,
        "beyond the end is the last system"
    );
    assert!(f.canvas.first_visible_measure() <= systems[last].measures.start);
}
