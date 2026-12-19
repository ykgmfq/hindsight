//! The score canvas: paints what `hindsight-notation` placed and places nothing itself.
//!
//! It is a scrollable widget, so a scrolled window gives it both adjustments and it culls to
//! the viewport. Layout items are in layout pixels with absolute y; the snapshot translates by
//! the scroll offsets.

use std::rc::Rc;

use gtk::glib;
use gtk::glib::subclass::prelude::*;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, graphene, gsk, pango};
use gtk4 as gtk;
use libadwaita as adw;

use hindsight_core::Notation;
use hindsight_notation::{
    Align, DEFAULT_STAFF_SPACE, Item, Layout, LayoutRequest, Mark, MarkLayer, NoteEntry, Point,
    Rect, Role, draw_marks, layout,
};

use crate::i18n::tr;
use hindsight_app::present::pages::{Pages, SystemSpan, page_of_measure, paginate};
use hindsight_app::present::palette::{self, Style};

/// Smallest font size a `Text` item is shrunk to before it is drawn overflowing.
const MIN_TEXT_SIZE: f32 = 3.0;
/// The system text scale is followed within these bounds.
const TEXT_SCALE_RANGE: (f32, f32) = (0.5, 4.0);
/// Space between the notation and the edge of the scroller that holds it, in px.
pub const CANVAS_INSET: i32 = 12;

/// Margin kept around the selection when scrolling it into view, in staff spaces.
const SCROLL_MARGIN: f32 = 2.0;
/// Px per Xft dpi unit at the default scale: GTK reports dpi times 1024, 96 being scale 1.
const XFT_DPI_UNIT: f32 = 1024.0 * 96.0;

glib::wrapper! {
    /// The scrollable notation widget with its note selection.
    pub struct ScoreCanvas(ObjectSubclass<imp::ScoreCanvas>)
        @extends gtk::Widget,
        @implements gtk::Scrollable, gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for ScoreCanvas {
    fn default() -> Self {
        Self::new()
    }
}

/// A page turn of a paged canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Next,
    Previous,
    First,
    Last,
}

impl ScoreCanvas {
    /// An empty canvas.
    pub fn new() -> ScoreCanvas {
        glib::Object::new()
    }

    /// Shows `notation`, or nothing. The selection is dropped when the note it names is gone.
    pub fn set_notation(&self, notation: Option<Notation>) {
        self.imp().set_notation(notation);
    }

    /// Report views reserve room for the largest marks, so marks never move the notation.
    pub fn set_reserve_mark_room(&self, reserve: bool) {
        self.imp().set_reserve_mark_room(reserve);
    }

    /// The deviation marks to paint over the notation; they follow every later layout.
    pub fn set_marks(&self, marks: Vec<Mark>) {
        self.imp().set_marks(marks);
    }

    /// Selects an engine note without emitting `note-selected`, for owners that keep another
    /// view (the notes table) in step. `None` clears.
    pub fn select_note(&self, note_id: Option<&str>) {
        self.imp().select_id(note_id.map(str::to_owned));
    }

    /// The engine note id of the selection.
    pub fn selected_note_id(&self) -> Option<String> {
        self.imp().state.borrow().selected_id.clone()
    }

    /// `NoteEntry.order` of the selection.
    pub fn selected_order(&self) -> Option<usize> {
        self.imp().state.borrow().selected
    }

    /// The current layout, if a notation is shown and the canvas has a width.
    pub fn layout(&self) -> Option<Rc<Layout>> {
        self.imp().state.borrow().layout.clone()
    }

    /// The request the current layout was made for.
    pub fn request(&self) -> LayoutRequest {
        self.imp().state.borrow().request
    }

    /// The system text scale the layout follows.
    pub fn text_scale(&self) -> f32 {
        imp::text_scale(self.upcast_ref())
    }

    /// How often the notation was laid out.
    pub fn layout_count(&self) -> u32 {
        self.imp().layouts.get()
    }

    /// How often a system's render node was built.
    pub fn nodes_built(&self) -> u32 {
        self.imp().nodes_built.get()
    }

    /// How often the canvas was painted.
    pub fn snapshot_count(&self) -> u32 {
        self.imp().snapshots.get()
    }

    /// The systems painted by the last snapshot.
    pub fn painted_systems(&self) -> Vec<usize> {
        self.imp().painted.borrow().clone()
    }

    /// The cached render node of a system, if built.
    pub fn cached_node(&self, system: usize) -> Option<gsk::RenderNode> {
        self.imp()
            .state
            .borrow()
            .render_cache
            .get(system)
            .cloned()
            .flatten()
    }

    /// Switches the paged mode of the full-screen score: the canvas shows one page of whole
    /// systems, selects nothing, handles no key or click, cannot take the focus and gets no marks.
    pub fn set_paged(&self, paged: bool) {
        self.imp().set_paged(paged);
    }

    /// Whether the canvas is paged.
    pub fn is_paged(&self) -> bool {
        self.imp().state.borrow().paged
    }

    /// Turns the page; true when the page changed. Stops at both ends.
    pub fn turn(&self, turn: Turn) -> bool {
        self.imp().turn(turn)
    }

    /// Shows the page that holds `measure`, and keeps the place by it across later layouts.
    pub fn set_anchor_measure(&self, measure: usize) {
        self.imp().set_anchor_measure(measure);
    }

    /// The first measure of the page last shown, or the one set by
    /// [`set_anchor_measure`](ScoreCanvas::set_anchor_measure).
    pub fn anchor_measure(&self) -> usize {
        self.imp().state.borrow().anchor
    }

    /// How many pages the current layout has; 0 without systems or when not paged.
    pub fn page_count(&self) -> usize {
        self.imp().state.borrow().pages.len()
    }

    /// The zero-based page shown.
    pub fn current_page(&self) -> usize {
        self.imp().state.borrow().page
    }

    /// How far the canvas itself is scrolled down.
    pub fn vertical_offset(&self) -> f64 {
        self.imp().scroll_offset().1
    }

    /// The first measure of the first system whose bottom is below the vertical scroll offset;
    /// 0 without a layout.
    pub fn first_visible_measure(&self) -> usize {
        self.measure_below(self.vertical_offset())
    }

    /// The first measure of the first system whose bottom is below `offset`, a distance from the
    /// top of the layout; 0 without a layout. Owners that scroll the canvas from outside use it.
    pub fn measure_below(&self, offset: f64) -> usize {
        let st = self.imp().state.borrow();
        st.layout
            .as_ref()
            .and_then(|l| {
                l.systems
                    .iter()
                    .find(|s| f64::from(s.bounds.y + s.bounds.height) > offset)
                    .or(l.systems.last())
            })
            .map_or(0, |s| s.measures.start)
    }

    /// The top of the system whose measures contain `measure` (the last system when it is beyond
    /// the end), in layout coordinates.
    pub fn system_top(&self, measure: usize) -> Option<f64> {
        let st = self.imp().state.borrow();
        let systems = &st.layout.as_ref()?.systems;
        let i = systems
            .iter()
            .rposition(|s| s.measures.start <= measure)
            .unwrap_or(0);
        systems.get(i).map(|s| f64::from(s.bounds.y))
    }

    /// Scrolls to the top of the system that holds `measure`, within the scroll range.
    pub fn scroll_to_measure(&self, measure: usize) {
        if let Some(top) = self.system_top(measure)
            && let Some(adjustment) = self.imp().vadjustment_ref()
        {
            scroll_within(&adjustment, top);
        }
    }

    /// `f` runs with the zero-based page and the page count when either changes.
    pub fn connect_page_changed<F: Fn(&Self, usize, usize) + 'static>(
        &self,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_closure(
            "page-changed",
            false,
            glib::closure_local!(move |canvas: &ScoreCanvas, page: u32, count: u32| f(
                canvas,
                page as usize,
                count as usize
            )),
        )
    }

    /// `f` runs with the note id when the player selects a note.
    pub fn connect_note_selected<F: Fn(&Self, &str) + 'static>(
        &self,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_closure(
            "note-selected",
            false,
            glib::closure_local!(move |canvas: &ScoreCanvas, id: String| f(canvas, &id)),
        )
    }

    /// `f` runs when the player clears the selection.
    pub fn connect_selection_cleared<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_closure(
            "selection-cleared",
            false,
            glib::closure_local!(move |canvas: &ScoreCanvas| f(canvas)),
        )
    }

    /// Enter on a selected note: the owner moves focus to the note details.
    pub fn connect_details_requested<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_closure(
            "details-requested",
            false,
            glib::closure_local!(move |canvas: &ScoreCanvas| f(canvas)),
        )
    }
}

/// Moves `adjustment` to `value`, kept inside the range a view can show: the end of the range
/// is where the page ends, not where the content does.
pub fn scroll_within(adjustment: &gtk::Adjustment, value: f64) {
    let end = (adjustment.upper() - adjustment.page_size()).max(adjustment.lower());
    adjustment.set_value(value.clamp(adjustment.lower(), end));
}

/// The palette style of the system appearance.
pub fn system_style() -> Style {
    let manager = adw::StyleManager::default();
    // High contrast on a dark scheme keeps the dark palette, whose roles are light.
    if manager.is_dark() {
        Style::Dark
    } else if manager.is_high_contrast() {
        Style::HighContrast
    } else {
        Style::Light
    }
}

/// The GDK form of a palette colour.
pub fn rgba(c: palette::Rgba) -> gdk::RGBA {
    gdk::RGBA::new(c.r, c.g, c.b, c.a)
}

/// The horizontal centre of the note head.
fn centre_x(entry: &NoteEntry) -> f32 {
    entry.head.x + entry.head.width / 2.0
}

/// The vertical centre of the note head.
fn centre_y(entry: &NoteEntry) -> f32 {
    entry.head.y + entry.head.height / 2.0
}

/// The widget implementation behind [`ScoreCanvas`].
mod imp {
    use std::cell::{Cell, RefCell};
    use std::sync::OnceLock;

    use glib::subclass::Signal;

    use super::*;

    /// What the canvas shows and has computed for it.
    #[derive(Default)]
    pub struct State {
        pub notation: Option<Notation>,
        pub layout: Option<Rc<Layout>>,
        pub request: LayoutRequest,
        pub marks: Option<Rc<MarkLayer>>,
        pub mark_list: Vec<Mark>,
        pub selected_id: Option<String>,
        pub selected: Option<usize>,
        pub render_cache: Vec<Option<gsk::RenderNode>>,
        pub cache_key: Option<(Style, gdk::RGBA)>,
        /// `(system, index in system)` per note, sorted by `NoteEntry.order`.
        pub order_index: Vec<(usize, usize)>,
        pub dirty: bool,
        pub reserve_mark_room: bool,
        pub width: i32,
        pub height: i32,
        /// The full-screen mode: one page of whole systems, inert.
        pub paged: bool,
        /// The first measure of the page last shown.
        pub anchor: usize,
        pub spans: Vec<SystemSpan>,
        pub pages: Pages,
        pub page: usize,
    }

    /// The canvas state, with counters the tests read.
    #[derive(glib::Properties)]
    #[properties(wrapper_type = super::ScoreCanvas)]
    pub struct ScoreCanvas {
        #[property(override_interface = gtk::Scrollable, get, set = Self::set_hadjustment, nullable)]
        hadjustment: RefCell<Option<gtk::Adjustment>>,
        #[property(override_interface = gtk::Scrollable, get, set = Self::set_vadjustment, nullable)]
        vadjustment: RefCell<Option<gtk::Adjustment>>,
        #[property(override_interface = gtk::Scrollable, get, set)]
        hscroll_policy: Cell<gtk::ScrollablePolicy>,
        #[property(override_interface = gtk::Scrollable, get, set)]
        vscroll_policy: Cell<gtk::ScrollablePolicy>,

        pub state: RefCell<State>,
        pub layouts: Cell<u32>,
        pub nodes_built: Cell<u32>,
        pub snapshots: Cell<u32>,
        pub painted: RefCell<Vec<usize>>,
        /// The page and count of the last `page-changed`.
        reported: Cell<Option<(u32, u32)>>,
        adjustment_handlers: RefCell<Vec<(gtk::Adjustment, glib::SignalHandlerId)>>,
        style_handlers: RefCell<Vec<(glib::Object, glib::SignalHandlerId)>>,
    }

    impl Default for ScoreCanvas {
        fn default() -> Self {
            ScoreCanvas {
                hadjustment: RefCell::default(),
                vadjustment: RefCell::default(),
                hscroll_policy: Cell::new(gtk::ScrollablePolicy::Minimum),
                vscroll_policy: Cell::new(gtk::ScrollablePolicy::Minimum),
                state: RefCell::default(),
                layouts: Cell::default(),
                nodes_built: Cell::default(),
                snapshots: Cell::default(),
                painted: RefCell::default(),
                reported: Cell::new(None),
                adjustment_handlers: RefCell::default(),
                style_handlers: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ScoreCanvas {
        const NAME: &'static str = "HindsightScoreCanvas";
        type Type = super::ScoreCanvas;
        type ParentType = gtk::Widget;
        type Interfaces = (gtk::Scrollable,);

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("score-canvas");
            klass.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for ScoreCanvas {
        fn signals() -> &'static [Signal] {
            static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| {
                vec![
                    Signal::builder("note-selected")
                        .param_types([String::static_type()])
                        .build(),
                    Signal::builder("selection-cleared").build(),
                    Signal::builder("details-requested").build(),
                    Signal::builder("page-changed")
                        .param_types([u32::static_type(), u32::static_type()])
                        .build(),
                ]
            })
        }

        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.set_focusable(true);
            obj.set_hexpand(true);
            obj.update_property(&[gtk::accessible::Property::Label(&tr("Score notation"))]);

            if self.hadjustment.borrow().is_none() {
                self.set_hadjustment(None);
            }
            if self.vadjustment.borrow().is_none() {
                self.set_vadjustment(None);
            }

            let keys = gtk::EventControllerKey::new();
            keys.connect_key_pressed(glib::clone!(
                #[weak]
                obj,
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |_, key, _, state| obj.imp().key_pressed(key, state)
            ));
            obj.add_controller(keys);

            let click = gtk::GestureClick::builder()
                .button(gdk::BUTTON_PRIMARY)
                .build();
            click.connect_pressed(glib::clone!(
                #[weak]
                obj,
                move |_, _, x, y| obj.imp().clicked(x, y)
            ));
            obj.add_controller(click);

            self.follow_style();
        }

        fn dispose(&self) {
            for (object, id) in self.style_handlers.take() {
                object.disconnect(id);
            }
            for (adjustment, id) in self.adjustment_handlers.take() {
                adjustment.disconnect(id);
            }
        }
    }

    impl WidgetImpl for ScoreCanvas {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let st = self.state.borrow();
            if st.paged {
                // A page fills what it is given.
                return (0, 0, -1, -1);
            }
            let natural = st.layout.as_ref().map_or(0.0, |l| match orientation {
                gtk::Orientation::Horizontal => l.width,
                _ => l.height,
            });
            (0, natural.ceil() as i32, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            let before = self.natural_height();
            {
                let mut st = self.state.borrow_mut();
                st.width = width;
                st.height = height;
            }
            self.update_layout();
            self.configure_adjustments();
            if self.natural_height() != before {
                self.obj().queue_resize();
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.snapshots.set(self.snapshots.get() + 1);
            self.paint(snapshot);
        }
    }

    impl ScrollableImpl for ScoreCanvas {}

    impl ScoreCanvas {
        /// Takes over the horizontal scroll adjustment.
        fn set_hadjustment(&self, adjustment: Option<gtk::Adjustment>) {
            self.install(&self.hadjustment, adjustment);
        }

        /// Takes over the vertical scroll adjustment.
        fn set_vadjustment(&self, adjustment: Option<gtk::Adjustment>) {
            self.install(&self.vadjustment, adjustment);
        }

        /// Stores `adjustment` in `slot` and repaints when it changes.
        ///
        /// The handler of the adjustment it replaces is disconnected.
        fn install(
            &self,
            slot: &RefCell<Option<gtk::Adjustment>>,
            adjustment: Option<gtk::Adjustment>,
        ) {
            let adjustment = adjustment.unwrap_or_default();
            let obj = self.obj();
            let id = adjustment.connect_value_changed(glib::clone!(
                #[weak]
                obj,
                move |_| obj.queue_draw()
            ));
            let old = slot.replace(Some(adjustment.clone()));
            let mut handlers = self.adjustment_handlers.borrow_mut();
            if let Some(old) = old
                && let Some(i) = handlers.iter().position(|(a, _)| *a == old)
            {
                let (a, id) = handlers.remove(i);
                a.disconnect(id);
            }
            handlers.push((adjustment, id));
            drop(handlers);
            self.configure_adjustments();
        }

        /// Repaints on the three style notifications and lays out again when the text scale
        /// changes.
        fn follow_style(&self) {
            let obj = self.obj();
            let manager = adw::StyleManager::default();
            let mut handlers = self.style_handlers.borrow_mut();
            for property in ["dark", "high-contrast", "accent-color"] {
                let id = manager.connect_notify_local(
                    Some(property),
                    glib::clone!(
                        #[weak]
                        obj,
                        move |_, _| obj.imp().style_changed()
                    ),
                );
                handlers.push((manager.clone().upcast(), id));
            }
            let settings = obj.settings();
            let id = settings.connect_gtk_xft_dpi_notify(glib::clone!(
                #[weak]
                obj,
                move |_| obj.imp().text_scale_changed()
            ));
            handlers.push((settings.clone().upcast(), id));
            let id = settings.connect_gtk_font_name_notify(glib::clone!(
                #[weak]
                obj,
                move |_| obj.imp().style_changed()
            ));
            handlers.push((settings.upcast(), id));
        }

        /// Redraws with fresh nodes, because the cached ones carry the old colours.
        fn style_changed(&self) {
            self.invalidate_cache();
            self.obj().queue_draw();
        }

        /// Lays out again for the new text scale.
        fn text_scale_changed(&self) {
            self.state.borrow_mut().dirty = true;
            self.update_layout();
            self.configure_adjustments();
            self.obj().queue_resize();
        }

        /// Forgets every cached render node.
        fn invalidate_cache(&self) {
            let mut st = self.state.borrow_mut();
            let n = st.render_cache.len();
            st.render_cache = vec![None; n];
            st.cache_key = None;
        }

        /// The height of the current layout, 0 without one.
        fn natural_height(&self) -> f32 {
            self.state
                .borrow()
                .layout
                .as_ref()
                .map_or(0.0, |l| l.height)
        }

        /// See [`ScoreCanvas::set_notation`](super::ScoreCanvas::set_notation).
        pub fn set_notation(&self, notation: Option<Notation>) {
            {
                let mut st = self.state.borrow_mut();
                st.notation = notation;
                st.dirty = true;
            }
            self.reported.set(None);
            self.update_layout();
            self.configure_adjustments();
            self.obj().queue_resize();
        }

        /// See [`ScoreCanvas::set_reserve_mark_room`](super::ScoreCanvas::set_reserve_mark_room).
        pub fn set_reserve_mark_room(&self, reserve: bool) {
            {
                let mut st = self.state.borrow_mut();
                if st.reserve_mark_room == reserve {
                    return;
                }
                st.reserve_mark_room = reserve;
            }
            self.update_layout();
            self.configure_adjustments();
            self.obj().queue_resize();
        }

        /// See [`ScoreCanvas::set_marks`](super::ScoreCanvas::set_marks).
        pub fn set_marks(&self, marks: Vec<Mark>) {
            {
                let mut st = self.state.borrow_mut();
                if st.paged {
                    return;
                }
                st.mark_list = marks;
                Self::place_marks(&mut st);
            }
            self.invalidate_cache();
            self.obj().queue_draw();
        }

        /// Places the marks on the current layout, or drops them without one.
        fn place_marks(st: &mut State) {
            st.marks = match (&st.layout, st.mark_list.is_empty()) {
                (Some(layout), false) => Some(Rc::new(draw_marks(layout, &st.mark_list))),
                _ => None,
            };
        }

        /// Lays out again when the notation, the width, the text scale or the mark room changed,
        /// and cuts the pages again.
        fn update_layout(&self) {
            self.relayout();
            self.update_pages();
        }

        /// Lays out again when the notation, the width, the text scale or the mark room changed.
        fn relayout(&self) {
            let obj = self.obj();
            let mut st = self.state.borrow_mut();
            if st.width <= 0 {
                return;
            }
            let request = LayoutRequest {
                width: st.width as f32,
                staff_space: DEFAULT_STAFF_SPACE * text_scale(obj.upcast_ref()),
                reserve_mark_room: st.reserve_mark_room,
            };
            if !st.dirty && st.layout.is_some() && st.request == request {
                return;
            }
            st.dirty = false;
            st.request = request;
            let laid_out = st.notation.as_ref().map(|n| layout(n, &request));
            st.layout = laid_out.map(Rc::new);
            st.render_cache = vec![None; st.layout.as_ref().map_or(0, |l| l.systems.len())];
            st.cache_key = None;
            self.layouts.set(self.layouts.get() + 1);

            st.order_index = st.layout.as_ref().map_or_else(Vec::new, |l| {
                let mut index: Vec<(usize, usize, usize)> = l
                    .systems
                    .iter()
                    .enumerate()
                    .flat_map(|(s, sys)| {
                        sys.notes
                            .iter()
                            .enumerate()
                            .map(move |(i, n)| (n.order, s, i))
                    })
                    .collect();
                index.sort_by_key(|&(order, ..)| order);
                index.into_iter().map(|(_, s, i)| (s, i)).collect()
            });
            Self::place_marks(&mut st);
            let selected = st
                .selected_id
                .as_deref()
                .and_then(|id| st.layout.as_ref()?.note(id))
                .map(|n| n.order);
            st.selected = selected;
            if selected.is_none() {
                st.selected_id = None;
            }
            drop(st);
            obj.queue_draw();
        }

        /// The vertical scroll adjustment.
        pub fn vadjustment_ref(&self) -> Option<gtk::Adjustment> {
            self.vadjustment.borrow().clone()
        }

        /// See [`ScoreCanvas::set_paged`](super::ScoreCanvas::set_paged).
        pub fn set_paged(&self, paged: bool) {
            {
                let mut st = self.state.borrow_mut();
                if st.paged == paged {
                    return;
                }
                st.paged = paged;
                if paged {
                    st.selected = None;
                    st.selected_id = None;
                    st.mark_list.clear();
                    st.marks = None;
                    st.render_cache = vec![None; st.render_cache.len()];
                }
            }
            self.obj().set_focusable(!paged);
            self.update_pages();
            self.obj().queue_resize();
            self.obj().queue_draw();
        }

        /// Cuts the layout into pages for the height given and shows the page of the anchor.
        fn update_pages(&self) {
            {
                let mut st = self.state.borrow_mut();
                if !st.paged {
                    st.spans.clear();
                    st.pages = Pages::default();
                    st.page = 0;
                    drop(st);
                    self.reported.set(None);
                    return;
                }
                st.spans = st.layout.as_ref().map_or_else(Vec::new, |l| {
                    l.systems
                        .iter()
                        .map(|s| SystemSpan {
                            first_measure: s.measures.start,
                            top: s.bounds.y,
                            bottom: s.bounds.y + s.bounds.height,
                        })
                        .collect()
                });
                st.pages = paginate(&st.spans, st.height as f32);
                st.page = page_of_measure(&st.pages, &st.spans, st.anchor);
            }
            self.obj().queue_draw();
            self.report_page();
        }

        /// Emits `page-changed` when the page or the count differs from the last report.
        fn report_page(&self) {
            let now = {
                let st = self.state.borrow();
                if st.height <= 0 {
                    // Not allocated yet: the pages are not the ones that will be shown.
                    return;
                }
                (st.page as u32, st.pages.len() as u32)
            };
            if self.reported.replace(Some(now)) != Some(now) {
                self.obj()
                    .emit_by_name::<()>("page-changed", &[&now.0, &now.1]);
            }
        }

        /// See [`ScoreCanvas::set_anchor_measure`](super::ScoreCanvas::set_anchor_measure).
        pub fn set_anchor_measure(&self, measure: usize) {
            self.state.borrow_mut().anchor = measure;
            self.update_pages();
        }

        /// See [`ScoreCanvas::turn`](super::ScoreCanvas::turn).
        pub fn turn(&self, turn: Turn) -> bool {
            {
                let mut st = self.state.borrow_mut();
                let count = st.pages.len();
                if !st.paged || count == 0 {
                    return false;
                }
                let target = match turn {
                    Turn::Next => (st.page + 1).min(count - 1),
                    Turn::Previous => st.page.saturating_sub(1),
                    Turn::First => 0,
                    Turn::Last => count - 1,
                };
                if target == st.page {
                    return false;
                }
                st.page = target;
                let first_system = st.pages.ranges[target].start;
                st.anchor = st.spans[first_system].first_measure;
            }
            self.obj().queue_draw();
            self.report_page();
            true
        }

        /// Sizes both scroll ranges to the layout and the allocation.
        fn configure_adjustments(&self) {
            let st = self.state.borrow();
            let (w, h) = (f64::from(st.width), f64::from(st.height));
            let (cw, ch, step) = st.layout.as_ref().map_or((0.0, 0.0, 1.0), |l| {
                (
                    f64::from(l.width),
                    f64::from(l.height),
                    f64::from(l.staff_space),
                )
            });
            drop(st);
            if let Some(a) = self.hadjustment.borrow().as_ref() {
                a.configure(a.value(), 0.0, cw.max(w), step * 4.0, w * 0.9, w);
            }
            if let Some(a) = self.vadjustment.borrow().as_ref() {
                a.configure(a.value(), 0.0, ch.max(h), step * 4.0, h * 0.9, h);
            }
        }

        /// The horizontal and vertical scroll values.
        pub fn scroll_offset(&self) -> (f64, f64) {
            let value = |a: &RefCell<Option<gtk::Adjustment>>| {
                a.borrow().as_ref().map_or(0.0, |a| a.value())
            };
            (value(&self.hadjustment), value(&self.vadjustment))
        }

        /// The palette style of the system appearance.
        fn current_style(&self) -> Style {
            super::system_style()
        }

        /// Paints the systems that intersect the viewport from cached nodes, then the selection.
        fn paint(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let Some(layout) = self.state.borrow().layout.clone() else {
                self.painted.borrow_mut().clear();
                return;
            };
            let key = (self.current_style(), obj.color());
            {
                let mut st = self.state.borrow_mut();
                if st.cache_key.as_ref() != Some(&key) {
                    let n = st.render_cache.len();
                    st.render_cache = vec![None; n];
                    st.cache_key = Some(key);
                }
            }

            // A paged canvas draws the systems of its page, the first at the top.
            let page = {
                let st = self.state.borrow();
                st.paged.then(|| {
                    let range = st.pages.ranges.get(st.page).cloned().unwrap_or(0..0);
                    let top = st.spans.get(range.start).map_or(0.0, |s| s.top);
                    (range, f64::from(top))
                })
            };
            let (hx, vy) = match &page {
                Some((_, top)) => (0.0, *top),
                None => self.scroll_offset(),
            };
            let (w, h) = {
                let st = self.state.borrow();
                (st.width as f32, st.height as f32)
            };
            let view = Rect {
                x: hx as f32,
                y: vy as f32,
                width: w,
                height: h,
            };
            let pad = layout.staff_space;
            let mut painted = Vec::new();

            snapshot.save();
            snapshot.translate(&graphene::Point::new(-hx as f32, -vy as f32));
            for (i, system) in layout.systems.iter().enumerate() {
                let b = system.bounds;
                let padded = Rect {
                    x: b.x,
                    y: b.y - pad,
                    width: b.width,
                    height: b.height + 2.0 * pad,
                };
                let wanted = match &page {
                    Some((range, _)) => range.contains(&i),
                    None => padded.intersects(&view),
                };
                if !wanted {
                    continue;
                }
                painted.push(i);
                let cached = self.state.borrow().render_cache.get(i).cloned().flatten();
                let node = cached.unwrap_or_else(|| {
                    let node = self.build_node(i, key.0, &key.1);
                    if let Some(slot) = self.state.borrow_mut().render_cache.get_mut(i) {
                        *slot = Some(node.clone());
                    }
                    node
                });
                snapshot.append_node(&node);
            }
            self.paint_selection(snapshot);
            snapshot.restore();
            *self.painted.borrow_mut() = painted;
        }

        /// The render node of one system: its layout items, then its marks.
        fn build_node(&self, system: usize, style: Style, ink: &gdk::RGBA) -> gsk::RenderNode {
            self.nodes_built.set(self.nodes_built.get() + 1);
            let st = self.state.borrow();
            let snapshot = gtk::Snapshot::new();
            if let Some(layout) = &st.layout {
                let marks = st.marks.as_ref().and_then(|m| m.systems.get(system));
                for item in layout.systems[system]
                    .items
                    .iter()
                    .chain(marks.into_iter().flatten())
                {
                    self.paint_item(&snapshot, item, style, ink);
                }
            }
            snapshot
                .to_node()
                .unwrap_or_else(|| gsk::ContainerNode::new(&[]).upcast())
        }

        /// Draws one layout item; `ink` is the colour of the `Ink` role.
        fn paint_item(&self, snapshot: &gtk::Snapshot, item: &Item, style: Style, ink: &gdk::RGBA) {
            let colour = |role: Role| match role {
                Role::Ink => *ink,
                role => rgba(palette::colour(style, role)),
            };
            match item {
                Item::Glyph {
                    glyph,
                    origin,
                    staff_space,
                    role,
                } => {
                    let map =
                        |p: Point| (origin.x + p.x * staff_space, origin.y + p.y * staff_space);
                    let path = build_path(glyph.outline(), map);
                    snapshot.append_fill(&path, gsk::FillRule::Winding, &colour(*role));
                }
                Item::Fill { path, role } => {
                    let path = build_path(path, |p| (p.x, p.y));
                    snapshot.append_fill(&path, gsk::FillRule::Winding, &colour(*role));
                }
                Item::Line {
                    from,
                    to,
                    thickness,
                    dash,
                    role,
                } => {
                    let builder = gsk::PathBuilder::new();
                    builder.move_to(from.x, from.y);
                    builder.line_to(to.x, to.y);
                    stroke(
                        snapshot,
                        &builder.to_path(),
                        *thickness,
                        *dash,
                        &colour(*role),
                    );
                }
                Item::Stroke {
                    path,
                    thickness,
                    dash,
                    role,
                } => {
                    let path = build_path(path, |p| (p.x, p.y));
                    stroke(snapshot, &path, *thickness, *dash, &colour(*role));
                }
                Item::Text {
                    text,
                    frame,
                    size,
                    align,
                    role,
                } => self.paint_text(snapshot, text, frame, *size, *align, &colour(*role)),
            }
        }

        /// The system font at `size`, shrunk until the text fits `frame`, centred vertically.
        fn paint_text(
            &self,
            snapshot: &gtk::Snapshot,
            text: &str,
            frame: &Rect,
            size: f32,
            align: Align,
            colour: &gdk::RGBA,
        ) {
            let obj = self.obj();
            let pango_layout = obj.create_pango_layout(Some(text));
            let mut font = obj.pango_context().font_description().unwrap_or_default();
            let mut size = size.max(MIN_TEXT_SIZE);
            let (mut w, mut h);
            let mut tries = 0;
            loop {
                font.set_absolute_size(f64::from(size) * f64::from(pango::SCALE));
                pango_layout.set_font_description(Some(&font));
                let (_, logical) = pango_layout.extents();
                w = logical.width() as f32 / pango::SCALE as f32;
                h = logical.height() as f32 / pango::SCALE as f32;
                tries += 1;
                let fits = w <= frame.width && h <= frame.height;
                if fits || size <= MIN_TEXT_SIZE || tries >= 12 {
                    break;
                }
                let factor = (frame.width / w).min(frame.height / h) * 0.98;
                size = (size * factor).clamp(MIN_TEXT_SIZE, size - 0.25);
            }
            let x = match align {
                Align::Start => frame.x,
                Align::Center => frame.x + (frame.width - w) / 2.0,
                Align::End => frame.x + frame.width - w,
            };
            snapshot.save();
            snapshot.translate(&graphene::Point::new(x, frame.y + (frame.height - h) / 2.0));
            snapshot.append_layout(&pango_layout, colour);
            snapshot.restore();
        }

        /// Highlights the selected note head in the accent colour.
        fn paint_selection(&self, snapshot: &gtk::Snapshot) {
            let st = self.state.borrow();
            let Some(entry) = st.selected.and_then(|o| Self::entry_in(&st, o)) else {
                return;
            };
            let pad = st.request.staff_space * 0.4;
            let head = entry.head;
            let rect = graphene::Rect::new(
                head.x - pad,
                head.y - pad,
                head.width + 2.0 * pad,
                head.height + 2.0 * pad,
            );
            let accent = adw::StyleManager::default().accent_color_rgba();
            let builder = gsk::PathBuilder::new();
            builder.add_rounded_rect(&gsk::RoundedRect::from_rect(rect, pad));
            let path = builder.to_path();
            let mut fill = accent;
            fill.set_alpha(0.25);
            snapshot.append_fill(&path, gsk::FillRule::Winding, &fill);
            let outline = gsk::Stroke::new(2.0);
            snapshot.append_stroke(&path, &outline, &accent);
        }

        /// The note with this reading order in `st`'s layout.
        fn entry_in(st: &State, order: usize) -> Option<&NoteEntry> {
            let layout = st.layout.as_ref()?;
            let &(s, i) = st.order_index.get(order)?;
            layout.systems.get(s)?.notes.get(i)
        }

        /// A copy of the note with this reading order.
        fn entry(&self, order: usize) -> Option<NoteEntry> {
            Self::entry_in(&self.state.borrow(), order).cloned()
        }

        /// See [`ScoreCanvas::select_note`](super::ScoreCanvas::select_note).
        pub fn select_id(&self, id: Option<String>) {
            {
                let mut st = self.state.borrow_mut();
                if st.paged {
                    return;
                }
                st.selected = id
                    .as_deref()
                    .and_then(|id| st.layout.as_ref()?.note(id))
                    .map(|n| n.order);
                st.selected_id = id;
            }
            self.scroll_to_selection();
            self.obj().queue_draw();
        }

        /// A selection the user made: emits `note-selected` when it changed.
        fn select_order(&self, order: usize) {
            let Some(entry) = self.entry(order) else {
                return;
            };
            {
                let mut st = self.state.borrow_mut();
                if st.selected == Some(order) {
                    drop(st);
                    self.scroll_to_selection();
                    return;
                }
                st.selected = Some(order);
                st.selected_id = Some(entry.note_id.clone());
            }
            self.scroll_to_selection();
            self.obj().queue_draw();
            self.obj()
                .emit_by_name::<()>("note-selected", &[&entry.note_id]);
        }

        /// Clears the selection and emits `selection-cleared`; false when nothing was selected.
        fn clear_selection(&self) -> bool {
            {
                let mut st = self.state.borrow_mut();
                if st.selected.is_none() && st.selected_id.is_none() {
                    return false;
                }
                st.selected = None;
                st.selected_id = None;
            }
            self.obj().queue_draw();
            self.obj().emit_by_name::<()>("selection-cleared", &[]);
            true
        }

        /// Keeps the selected system, or the note when the system is taller than the view, in view.
        fn scroll_to_selection(&self) {
            let st = self.state.borrow();
            let Some(entry) = st.selected.and_then(|o| Self::entry_in(&st, o)) else {
                return;
            };
            let Some(layout) = &st.layout else { return };
            let margin = f64::from(layout.staff_space * SCROLL_MARGIN);
            let head = entry.head;
            let bounds = layout.systems[entry.system_index].bounds;
            let (view_h, view_w) = (f64::from(st.height), f64::from(st.width));
            let (top, bottom) = if f64::from(bounds.height) + 2.0 * margin <= view_h {
                (f64::from(bounds.y), f64::from(bounds.y + bounds.height))
            } else {
                (f64::from(head.y), f64::from(head.y + head.height))
            };
            let (left, right) = (f64::from(head.x), f64::from(head.x + head.width));
            drop(st);
            reveal(
                self.vadjustment.borrow().as_ref(),
                top,
                bottom,
                view_h,
                margin,
            );
            reveal(
                self.hadjustment.borrow().as_ref(),
                left,
                right,
                view_w,
                margin,
            );
        }

        /// Focuses the canvas and selects the note under the click.
        fn clicked(&self, x: f64, y: f64) {
            if self.state.borrow().paged {
                return;
            }
            let obj = self.obj();
            obj.grab_focus();
            let (hx, vy) = self.scroll_offset();
            let point = Point {
                x: (x + hx) as f32,
                y: (y + vy) as f32,
            };
            let hit = self
                .state
                .borrow()
                .layout
                .as_ref()
                .and_then(|l| l.note_at(point).map(|n| n.order));
            if let Some(order) = hit {
                self.select_order(order);
            }
        }

        /// Handles the navigation keys, leaving shortcuts with a command modifier to the window.
        fn key_pressed(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
            if self.state.borrow().paged {
                return glib::Propagation::Proceed;
            }
            let command = gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK
                | gdk::ModifierType::META_MASK;
            if state.intersects(command) {
                return glib::Propagation::Proceed;
            }
            let handled = match key {
                gdk::Key::Left | gdk::Key::KP_Left => self.step(Move::Previous),
                gdk::Key::Right | gdk::Key::KP_Right => self.step(Move::Next),
                gdk::Key::Up | gdk::Key::KP_Up => self.step(Move::PreviousSystem),
                gdk::Key::Down | gdk::Key::KP_Down => self.step(Move::NextSystem),
                gdk::Key::Home | gdk::Key::KP_Home => self.step(Move::First),
                gdk::Key::End | gdk::Key::KP_End => self.step(Move::Last),
                gdk::Key::Page_Up | gdk::Key::KP_Page_Up => self.step(Move::PageUp),
                gdk::Key::Page_Down | gdk::Key::KP_Page_Down => self.step(Move::PageDown),
                gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter => {
                    let selected = self.state.borrow().selected.is_some();
                    if selected {
                        self.obj().emit_by_name::<()>("details-requested", &[]);
                    }
                    selected
                }
                gdk::Key::Escape => self.clear_selection(),
                _ => false,
            };
            if handled {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }

        /// Moves the selection; true when the key was handled.
        fn step(&self, movement: Move) -> bool {
            let (count, current) = {
                let st = self.state.borrow();
                (st.order_index.len(), st.selected)
            };
            if count == 0 {
                return false;
            }
            let target = match (current, movement) {
                (None, Move::Last) => Some(count - 1),
                (None, _) => Some(0),
                (Some(_), Move::First) => Some(0),
                (Some(_), Move::Last) => Some(count - 1),
                (Some(o), Move::Previous) => Some(o.saturating_sub(1)),
                (Some(o), Move::Next) => Some((o + 1).min(count - 1)),
                (Some(o), movement) => self.vertical_target(o, movement),
            };
            if let Some(order) = target {
                self.select_order(order);
            }
            true
        }

        /// The note nearest in x on the system above or below, or a screen away.
        fn vertical_target(&self, order: usize, movement: Move) -> Option<usize> {
            let current = self.entry(order)?;
            let layout = self.state.borrow().layout.clone()?;
            let page = f64::from(self.state.borrow().height) as f32;
            let last = layout.systems.len() - 1;
            let forward = matches!(movement, Move::NextSystem | Move::PageDown);
            let adjacent = if forward {
                (current.system_index + 1).min(last)
            } else {
                current.system_index.saturating_sub(1)
            };
            let target_system = if matches!(movement, Move::PageUp | Move::PageDown) {
                let y = centre_y(&current) + if forward { page } else { -page };
                let by_y = layout
                    .systems
                    .iter()
                    .position(|s| s.bounds.y + s.bounds.height >= y)
                    .unwrap_or(last);
                // A page shorter than a system still moves on.
                if forward {
                    by_y.max(adjacent)
                } else {
                    by_y.min(adjacent)
                }
            } else {
                adjacent
            };
            let candidates: Box<dyn Iterator<Item = usize>> = if forward {
                Box::new(target_system..=last)
            } else {
                Box::new((0..=target_system).rev())
            };
            let cx = centre_x(&current);
            for s in candidates {
                let nearest = layout.systems[s].notes.iter().min_by(|a, b| {
                    (centre_x(a) - cx)
                        .abs()
                        .total_cmp(&(centre_x(b) - cx).abs())
                });
                if let Some(note) = nearest {
                    if s == current.system_index {
                        return None;
                    }
                    return Some(note.order);
                }
            }
            None
        }
    }

    /// A keyboard move of the selection.
    #[derive(Clone, Copy)]
    enum Move {
        Previous,
        Next,
        PreviousSystem,
        NextSystem,
        First,
        Last,
        PageUp,
        PageDown,
    }

    /// Scrolls `adjustment` so that `[start, end]` plus `margin` is in view, if it fits.
    fn reveal(adjustment: Option<&gtk::Adjustment>, start: f64, end: f64, page: f64, margin: f64) {
        let Some(a) = adjustment else { return };
        let value = a.value();
        if start - margin < value {
            a.set_value(start - margin);
        } else if end + margin > value + page {
            a.set_value(end + margin - page);
        }
    }

    /// A GSK path from outline commands, with every point passed through `map`.
    fn build_path(
        path: &[hindsight_notation::PathCmd],
        map: impl Fn(Point) -> (f32, f32),
    ) -> gsk::Path {
        use hindsight_notation::PathCmd;
        let builder = gsk::PathBuilder::new();
        for cmd in path {
            match *cmd {
                PathCmd::MoveTo(p) => {
                    let (x, y) = map(p);
                    builder.move_to(x, y);
                }
                PathCmd::LineTo(p) => {
                    let (x, y) = map(p);
                    builder.line_to(x, y);
                }
                PathCmd::CubicTo(a, b, c) => {
                    let (a, b, c) = (map(a), map(b), map(c));
                    builder.cubic_to(a.0, a.1, b.0, b.1, c.0, c.1);
                }
                PathCmd::Close => builder.close(),
            }
        }
        builder.to_path()
    }

    /// Strokes `path`, dashed with equal dash and gap when `dash` is set.
    fn stroke(
        snapshot: &gtk::Snapshot,
        path: &gsk::Path,
        thickness: f32,
        dash: Option<f32>,
        colour: &gdk::RGBA,
    ) {
        let mut builder = gsk::Stroke::builder(thickness);
        if let Some(d) = dash {
            builder = builder.dash(&[d, d]);
        }
        snapshot.append_stroke(path, &builder.build(), colour);
    }

    /// The system text scale, from the Xft resolution GTK mirrors from the desktop setting.
    pub fn text_scale(widget: &gtk::Widget) -> f32 {
        let dpi = widget.settings().gtk_xft_dpi();
        if dpi <= 0 {
            1.0
        } else {
            (dpi as f32 / XFT_DPI_UNIT).clamp(TEXT_SCALE_RANGE.0, TEXT_SCALE_RANGE.1)
        }
    }
}
