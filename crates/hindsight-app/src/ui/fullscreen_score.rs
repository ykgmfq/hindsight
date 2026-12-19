//! The full-screen score: one page of notation at a time, a quiet status line below it, and the
//! page-turn input. It shows written notation only, with no marks, selection or report figure.
//!
//! Usage: add [`FullscreenScore::widget`] to a stack, call [`FullscreenScore::show`] when the mode
//! starts and read [`FullscreenScore::anchor_measure`] when it ends. The owner connects
//! [`FullscreenScore::connect_leave`] to Escape.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use gtk4 as gtk;
use gtk4::prelude::*;
use gtk4::{gdk, pango};
use hindsight_core::{Notation, ScoreSummary};

use crate::ui::score_canvas::{ScoreCanvas, Turn};
use crate::ui::score_words::review_status_words;
use hindsight_app::present::pages::Page;

/// The part of the width, from the left edge, where a click or tap turns back.
pub const PREVIOUS_ZONE_FRACTION: f64 = 0.3;

/// The space around the page on every side.
const PAGE_MARGIN: i32 = 24;

/// Widget names, so tests can find widgets by name.
pub mod names {
    pub const PAGE: &str = "fullscreen-score";
    pub const CANVAS: &str = "fullscreen-canvas";
    pub const STATUS_LINE: &str = "fullscreen-status-line";
    pub const TITLE: &str = "fullscreen-title";
    pub const REVIEW: &str = "fullscreen-review-status";
    pub const PAGE_NUMBER: &str = "fullscreen-page-number";
}

/// Widgets and state shared by every clone of [`FullscreenScore`].
struct Inner {
    root: gtk::Box,
    canvas: ScoreCanvas,
    title: gtk::Label,
    review: gtk::Label,
    page_number: gtk::Label,
    on_leave: RefCell<Vec<Rc<dyn Fn()>>>,
    announcements: RefCell<Vec<String>>,
}

/// The page of the full-screen mode. Clones share the widgets.
#[derive(Clone)]
pub struct FullscreenScore {
    inner: Rc<Inner>,
}

impl FullscreenScore {
    /// An empty page; call [`show`](FullscreenScore::show) to fill it.
    pub fn new() -> FullscreenScore {
        let canvas = ScoreCanvas::new();
        canvas.set_widget_name(names::CANVAS);
        canvas.set_reserve_mark_room(false);
        canvas.set_paged(true);
        canvas.set_vexpand(true);
        canvas.set_hexpand(true);
        canvas.set_margin_top(PAGE_MARGIN);
        canvas.set_margin_start(PAGE_MARGIN);
        canvas.set_margin_end(PAGE_MARGIN);
        canvas.set_overflow(gtk::Overflow::Hidden);

        let title = gtk::Label::builder()
            .name(names::TITLE)
            .xalign(0.0)
            .ellipsize(pango::EllipsizeMode::Middle)
            .single_line_mode(true)
            .css_classes(["caption", "dim-label"])
            .build();
        let review = gtk::Label::builder()
            .name(names::REVIEW)
            .css_classes(["caption", "dim-label"])
            .build();
        let page_number = gtk::Label::builder()
            .name(names::PAGE_NUMBER)
            .hexpand(true)
            .halign(gtk::Align::End)
            .xalign(1.0)
            .css_classes(["caption", "dim-label", "numeric"])
            .build();
        let status_line = gtk::Box::builder()
            .name(names::STATUS_LINE)
            .orientation(gtk::Orientation::Horizontal)
            .spacing(12)
            .margin_top(8)
            .margin_bottom(8)
            .margin_start(PAGE_MARGIN)
            .margin_end(PAGE_MARGIN)
            .build();
        status_line.append(&title);
        status_line.append(&review);
        status_line.append(&page_number);

        let root = gtk::Box::builder()
            .name(names::PAGE)
            .orientation(gtk::Orientation::Vertical)
            .focusable(true)
            .hexpand(true)
            .vexpand(true)
            .build();
        root.append(&canvas);
        root.append(&status_line);

        let this = FullscreenScore {
            inner: Rc::new(Inner {
                root,
                canvas,
                title,
                review,
                page_number,
                on_leave: RefCell::new(Vec::new()),
                announcements: RefCell::new(Vec::new()),
            }),
        };
        this.connect_input();
        this.connect_page_changed();
        this
    }

    /// A handle for signal handlers, so they do not keep the page alive.
    fn weak(&self) -> Weak<Inner> {
        Rc::downgrade(&self.inner)
    }

    /// The page, to add to the window's stack.
    pub fn widget(&self) -> &gtk::Box {
        &self.inner.root
    }

    /// The paged canvas.
    pub fn canvas(&self) -> &ScoreCanvas {
        &self.inner.canvas
    }

    /// Shows `notation` from the page that holds `anchor_measure`, with the title and review
    /// status of `summary` on the status line, and takes the focus for the page-turn keys.
    pub fn show(&self, summary: &ScoreSummary, notation: Notation, anchor_measure: usize) {
        let inner = &self.inner;
        inner.page_number.set_label("");
        inner.title.set_label(&summary.title);
        inner
            .review
            .set_label(&review_status_words(summary.review_status));
        inner.canvas.set_notation(Some(notation));
        inner.canvas.set_anchor_measure(anchor_measure);
        inner.root.grab_focus();
        self.announce_page(false);
    }

    /// The first measure of the page last shown, to scroll the Score view to on leaving.
    pub fn anchor_measure(&self) -> usize {
        self.inner.canvas.anchor_measure()
    }

    /// Gives the page the keyboard focus.
    pub fn grab_focus(&self) {
        self.inner.root.grab_focus();
    }

    /// The title and the review status as the status line reads them.
    pub fn status_text(&self) -> String {
        format!(
            "{}  {}",
            self.inner.title.label(),
            self.inner.review.label()
        )
    }

    /// The title on the status line.
    pub fn title_text(&self) -> String {
        self.inner.title.label().to_string()
    }

    /// The review status on the status line.
    pub fn review_text(&self) -> String {
        self.inner.review.label().to_string()
    }

    /// "Page n of m", or empty when there is no page.
    pub fn page_text(&self) -> String {
        self.inner.page_number.label().to_string()
    }

    /// Everything announced to screen readers so far, oldest first.
    pub fn announcements(&self) -> Vec<String> {
        self.inner.announcements.borrow().clone()
    }

    /// `f` runs when the player asks to leave the page with Escape.
    pub fn connect_leave(&self, f: impl Fn() + 'static) {
        self.inner.on_leave.borrow_mut().push(Rc::new(f));
    }

    /// Turns the page; true when it changed.
    pub fn turn(&self, turn: Turn) -> bool {
        self.inner.canvas.turn(turn)
    }

    /// Wires the keys and the click zones to the page's root.
    fn connect_input(&self) {
        let root = &self.inner.root;
        let keys = gtk::EventControllerKey::new();
        let weak = self.weak();
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(inner) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if (FullscreenScore { inner }).key_pressed(key, state) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        root.add_controller(keys);

        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_PRIMARY)
            .build();
        let weak = self.weak();
        click.connect_pressed(move |_, _, x, _| {
            if let Some(inner) = weak.upgrade() {
                (FullscreenScore { inner }).clicked(x);
            }
        });
        root.add_controller(click);
    }

    /// Keeps the page number and the announcement in step with the canvas.
    fn connect_page_changed(&self) {
        let weak = self.weak();
        self.inner.canvas.connect_page_changed(move |_, _, _| {
            if let Some(inner) = weak.upgrade() {
                (FullscreenScore { inner }).announce_page(false);
            }
        });
        // The first allocation after the page appears settles the pages, so the entry is
        // announced once the layout has run.
        let weak = self.weak();
        self.inner.root.connect_map(move |_| {
            let weak = weak.clone();
            glib::idle_add_local_once(move || {
                if let Some(inner) = weak.upgrade() {
                    (FullscreenScore { inner }).announce_page(true);
                }
            });
        });
    }

    /// Writes "Page n of m" on the status line, or clears it with no page. It is announced to
    /// screen readers when the page is on screen and the text changed, or when `force` asks.
    fn announce_page(&self, force: bool) {
        let inner = &self.inner;
        let count = inner.canvas.page_count();
        if count == 0 {
            inner.page_number.set_label("");
            return;
        }
        let text = Page {
            index: inner.canvas.current_page(),
            of: count,
        }
        .text();
        let changed = inner.page_number.label() != text;
        if changed {
            inner.page_number.set_label(&text);
        }
        if inner.root.is_mapped() && (changed || force) {
            inner.announcements.borrow_mut().push(text.clone());
            inner
                .root
                .announce(&text, gtk::AccessibleAnnouncementPriority::Medium);
        }
    }

    /// Handles a page-turn key or Escape; keys with a command modifier are left to the window.
    fn key_pressed(&self, key: gdk::Key, state: gdk::ModifierType) -> bool {
        let command = gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK
            | gdk::ModifierType::META_MASK;
        if state.intersects(command) {
            return false;
        }
        let turn = match key {
            gdk::Key::Right
            | gdk::Key::KP_Right
            | gdk::Key::Page_Down
            | gdk::Key::KP_Page_Down
            | gdk::Key::space
            | gdk::Key::KP_Space => Turn::Next,
            gdk::Key::Left | gdk::Key::KP_Left | gdk::Key::Page_Up | gdk::Key::KP_Page_Up => {
                Turn::Previous
            }
            gdk::Key::Home | gdk::Key::KP_Home => Turn::First,
            gdk::Key::End | gdk::Key::KP_End => Turn::Last,
            gdk::Key::Escape => {
                let hooks: Vec<_> = self.inner.on_leave.borrow().clone();
                for hook in hooks {
                    hook();
                }
                return true;
            }
            _ => return false,
        };
        self.inner.canvas.turn(turn);
        true
    }

    /// A click or tap at `x` turns back in the left zone and forward elsewhere.
    fn clicked(&self, x: f64) {
        let root = &self.inner.root;
        root.grab_focus();
        let width = f64::from(root.width());
        let turn = if width > 0.0 && x < width * PREVIOUS_ZONE_FRACTION {
            Turn::Previous
        } else {
            Turn::Next
        };
        self.inner.canvas.turn(turn);
    }
}

impl Default for FullscreenScore {
    fn default() -> Self {
        Self::new()
    }
}
