//! The main window: the loaded score's page, or the empty state while none is loaded. It owns
//! the flows that start with a file chooser: opening scores and adding takes.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk4 as gtk;
use hindsight_core::TakeId;
use hindsight_io::{RecordingState, StopReason};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::ui::dialogs::{self, OriginAnswer};
use crate::ui::fullscreen_score::FullscreenScore;
use crate::ui::preferences;
use crate::ui::score_page::{ScorePage, views};
use crate::ui::take_page::TakePage;
use hindsight_app::present::import::{ImportState, PendingImport};
use hindsight_app::present::loss::{LossSummary, loss_summary};
use hindsight_app::present::recording::{RecordingPhase, suggested_file_name};
use hindsight_app::session::{ImportReply, SaveReply, Session, recording_end_sentence};

/// Narrowest supported window width.
pub const MIN_WIDTH: i32 = 360;
/// Least window height: the take page's header, facts, banner, notation and bottom bar fit it.
pub const MIN_HEIGHT: i32 = 400;

/// Widget names, so tests and later code can find widgets by name.
pub mod names {
    pub const WINDOW: &str = "main-window";
    pub const ROOT_STACK: &str = "root-stack";
    pub const EMPTY_STATE: &str = "empty-state";
    pub const EMPTY_OPEN_BUTTON: &str = "empty-open-score";
    pub const MENU_BUTTON: &str = "main-menu";
    pub const NAV_VIEW: &str = "content-navigation";
}

/// Page names of the root stack.
pub mod pages {
    pub const EMPTY: &str = "empty";
    pub const SCORES: &str = "scores";
    pub const FULLSCREEN: &str = "fullscreen";
}

/// Actions in the `win` group; the main menu and the buttons refer to them by name.
pub mod actions {
    pub const OPEN_SCORE: &str = "open-score";
    pub const ADD_TAKES: &str = "add-takes";
    pub const PREFERENCES: &str = "preferences";
    pub const SHORTCUTS: &str = "shortcuts";
    pub const ABOUT: &str = "about";
    pub const CLOSE: &str = "close";
    pub const MAIN_MENU: &str = "main-menu";
    pub const FULLSCREEN_SCORE: &str = "fullscreen-score";
    pub const RECORD: &str = "record";
    pub const STOP_RECORDING: &str = "stop-recording";
    pub const DISCARD_RECORDING: &str = "discard-recording";
    /// `view-1` to `view-3`.
    pub const VIEW: [&str; 3] = ["view-1", "view-2", "view-3"];
}

/// A callback of [`Window::connect_take_activated`].
type TakeHook = Rc<dyn Fn(&Window, TakeId)>;

/// Answers the save chooser with a path, or `None` when it is cancelled; see
/// [`Window::set_save_chooser`].
type SaveChooser = Rc<dyn Fn(&str) -> Option<PathBuf>>;

/// The window's widgets and state, shared by every clone of [`Window`].
struct Inner {
    window: adw::ApplicationWindow,
    app: adw::Application,
    session: Rc<Session>,
    toasts: adw::ToastOverlay,
    root_stack: gtk::Stack,
    nav_view: adw::NavigationView,
    score_page: ScorePage,
    fullscreen: FullscreenScore,
    empty_state: adw::StatusPage,
    empty_open_button: gtk::Button,
    menu_buttons: [gtk::MenuButton; 2],

    /// The session's generation the pages were built for.
    shown_generation: Cell<u64>,
    last_toast: RefCell<Option<String>>,
    imports_running: Cell<usize>,
    quit_confirmed: Cell<bool>,
    quit_asking: Cell<bool>,
    on_take: RefCell<Vec<TakeHook>>,
    take_page: RefCell<Option<TakePage>>,

    /// The full-screen score is shown.
    fullscreen_active: Cell<bool>,
    /// Whether the window was fullscreen before the mode started.
    was_fullscreen: Cell<bool>,
    /// The window has become fullscreen since the mode started.
    seen_fullscreen: Cell<bool>,
    /// What the window asked the compositor for and has no answer to yet. The compositor answers
    /// a moment later, and the answer to an earlier request must not pass for a later change.
    fullscreen_request: Cell<Option<bool>>,
    /// The cookie of the idle hold that keeps the screen on while reading.
    idle_cookie: Cell<Option<u32>>,

    /// A recording has stopped and its notices, save chooser and questions are being walked
    /// through.
    recording_flow: Cell<bool>,
    /// "Discard this recording?" is open.
    discard_asking: Cell<bool>,
    /// Whether the last state shown was a running recording, for the announcements.
    was_recording: Cell<bool>,
    save_chooser: RefCell<Option<SaveChooser>>,
}

/// The main window and handles to the widgets later code and tests reach into. Clones share the
/// window.
#[derive(Clone)]
pub struct Window {
    inner: Rc<Inner>,
}

/// What signal handlers hold, so they do not keep the window alive.
struct WeakWindow(Weak<Inner>);

impl WeakWindow {
    /// The window, unless it has been dropped.
    fn upgrade(&self) -> Option<Window> {
        self.0.upgrade().map(|inner| Window { inner })
    }
}

impl Window {
    /// Builds the window for `app` over `session`; it stays alive until it is destroyed.
    pub fn new(app: &adw::Application, session: Rc<Session>) -> Window {
        let menu = main_menu();
        let menu_buttons = [menu_button(&menu), menu_button(&menu)];

        let (empty_page, empty_state, empty_open_button) = empty_page(&menu_buttons[0]);
        let score_page = ScorePage::new(session.clone(), &menu_buttons[1]);
        let nav_view = adw::NavigationView::builder().name(names::NAV_VIEW).build();
        nav_view.push(score_page.page());
        let fullscreen = FullscreenScore::new();

        // Not homogeneous: the full-screen page, hidden most of the time, must not set the
        // window's least size.
        let root_stack = gtk::Stack::builder()
            .name(names::ROOT_STACK)
            .hhomogeneous(false)
            .vhomogeneous(false)
            .build();
        root_stack.add_named(&empty_page, Some(pages::EMPTY));
        root_stack.add_named(&nav_view, Some(pages::SCORES));
        root_stack.add_named(fullscreen.widget(), Some(pages::FULLSCREEN));
        root_stack.set_visible_child_name(pages::EMPTY);
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&root_stack));

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .name(names::WINDOW)
            .title(tr("Hindsight"))
            .default_width(1000)
            .default_height(700)
            .width_request(MIN_WIDTH)
            .height_request(MIN_HEIGHT)
            .content(&toasts)
            .build();

        let this = Window {
            inner: Rc::new(Inner {
                window,
                app: app.clone(),
                session,
                toasts,
                root_stack,
                nav_view,
                score_page,
                fullscreen,
                empty_state,
                empty_open_button,
                menu_buttons,
                shown_generation: Cell::new(0),
                last_toast: RefCell::new(None),
                imports_running: Cell::new(0),
                quit_confirmed: Cell::new(false),
                quit_asking: Cell::new(false),
                on_take: RefCell::new(Vec::new()),
                take_page: RefCell::new(None),
                fullscreen_active: Cell::new(false),
                was_fullscreen: Cell::new(false),
                seen_fullscreen: Cell::new(false),
                fullscreen_request: Cell::new(None),
                idle_cookie: Cell::new(None),
                recording_flow: Cell::new(false),
                discard_asking: Cell::new(false),
                was_recording: Cell::new(false),
                save_chooser: RefCell::new(None),
            }),
        };
        this.add_actions();
        this.connect_signals();
        // Every handler holds the window weakly, so a caller that drops its handle after
        // `present` would leave a window whose actions and shortcuts do nothing. The window
        // keeps itself alive until it is destroyed.
        let keep = Rc::new(RefCell::new(Some(this.clone())));
        this.inner.window.connect_destroy(move |_| {
            if let Some(window) = keep.borrow_mut().take() {
                window.release_idle_hold();
            }
        });
        this
    }

    /// A handle for signal handlers.
    fn weak(&self) -> WeakWindow {
        WeakWindow(Rc::downgrade(&self.inner))
    }

    /// Shows the window.
    pub fn present(&self) {
        self.inner.window.present();
    }

    /// The application window itself.
    pub fn window(&self) -> &adw::ApplicationWindow {
        &self.inner.window
    }

    /// The engine session the window shows.
    pub fn session(&self) -> &Rc<Session> {
        &self.inner.session
    }

    /// The stack that switches between the empty state and the scores.
    pub fn root_stack(&self) -> &gtk::Stack {
        &self.inner.root_stack
    }

    /// The page of the loaded score.
    pub fn score_page(&self) -> &ScorePage {
        &self.inner.score_page
    }

    /// The navigation view of the content: the score page, with a take page pushed over it.
    pub fn nav_view(&self) -> &adw::NavigationView {
        &self.inner.nav_view
    }

    /// The page of the full-screen score.
    pub fn fullscreen_score(&self) -> &FullscreenScore {
        &self.inner.fullscreen
    }

    /// Whether the full-screen score is on.
    pub fn is_fullscreen_score(&self) -> bool {
        self.inner.fullscreen_active.get()
    }

    /// Whether the window asked the compositor for fullscreen (the request, not the answer).
    pub fn is_fullscreen_requested(&self) -> bool {
        let inner = &self.inner;
        inner
            .fullscreen_request
            .get()
            .unwrap_or_else(|| inner.window.is_fullscreen())
    }

    /// Whether the idle hold is on.
    pub fn idle_hold(&self) -> bool {
        self.inner.idle_cookie.get().is_some()
    }

    /// The take page that is pushed now.
    pub fn take_page(&self) -> Option<TakePage> {
        self.inner.take_page.borrow().clone()
    }

    /// The status page shown while no score is open.
    pub fn empty_state(&self) -> &adw::StatusPage {
        &self.inner.empty_state
    }

    /// The **Open Score…** button of the empty state.
    pub fn empty_open_button(&self) -> &gtk::Button {
        &self.inner.empty_open_button
    }

    /// The **Open Score…** button of the score page's header.
    pub fn score_open_button(&self) -> &gtk::Button {
        self.inner.score_page.open_button()
    }

    /// The main menu buttons: the empty state's header first, the score page's second.
    pub fn menu_buttons(&self) -> &[gtk::MenuButton; 2] {
        &self.inner.menu_buttons
    }

    /// Whether the empty state is what the window shows.
    pub fn shows_empty_state(&self) -> bool {
        self.inner.root_stack.visible_child_name().as_deref() == Some(pages::EMPTY)
    }

    /// The text of the last toast shown.
    pub fn last_toast(&self) -> Option<String> {
        self.inner.last_toast.borrow().clone()
    }

    /// Whether an import is still waiting for a dialog or the engine.
    pub fn import_running(&self) -> bool {
        self.inner.imports_running.get() > 0
    }

    /// `callback` runs when a take row on the score page is activated. The take page is pushed
    /// onto [`nav_view`](Window::nav_view) by whoever connects here.
    pub fn connect_take_activated(&self, callback: impl Fn(&Window, TakeId) + 'static) {
        self.inner.on_take.borrow_mut().push(Rc::new(callback));
    }

    /// Replaces the system's save chooser by `chooser`, which gets the suggested file name and
    /// returns the path to save to, or `None` for a cancelled chooser. The real chooser cannot be
    /// driven headless, so tests answer it here.
    pub fn set_save_chooser(&self, chooser: impl Fn(&str) -> Option<PathBuf> + 'static) {
        *self.inner.save_chooser.borrow_mut() = Some(Rc::new(chooser));
    }

    /// Shows a toast and remembers its text for [`last_toast`](Window::last_toast).
    fn toast(&self, text: String) {
        self.inner.toasts.add_toast(adw::Toast::new(&text));
        *self.inner.last_toast.borrow_mut() = Some(text);
    }

    /// Adds a `win` action whose handler holds the window weakly.
    fn add_action(&self, name: &str, run: impl Fn(&Window) + 'static) {
        let action = gio::SimpleAction::new(name, None);
        let weak = self.weak();
        action.connect_activate(move |_, _| {
            if let Some(window) = weak.upgrade() {
                run(&window);
            }
        });
        self.inner.window.add_action(&action);
    }

    /// Registers the window and application actions and their keyboard accelerators.
    fn add_actions(&self) {
        let app = &self.inner.app;
        self.add_action(actions::OPEN_SCORE, |w| w.choose_score());
        self.add_action(actions::ADD_TAKES, |w| w.choose_takes());
        self.add_action(actions::PREFERENCES, |w| {
            let session = w.inner.session.clone();
            preferences::present_with(&w.inner.window, &w.inner.session.clone(), move || {
                session.refresh();
            });
        });
        self.add_action(actions::SHORTCUTS, |w| {
            dialogs::shortcuts_window(&w.inner.window).present();
        });
        self.add_action(actions::ABOUT, |w| w.show_about());
        self.add_action(actions::CLOSE, |w| w.inner.window.close());
        self.add_action(actions::MAIN_MENU, |w| w.open_main_menu());
        self.add_action(actions::FULLSCREEN_SCORE, |w| w.toggle_fullscreen());
        self.add_action(actions::RECORD, |w| w.start_recording());
        self.add_action(actions::STOP_RECORDING, |w| w.stop_recording());
        self.add_action(actions::DISCARD_RECORDING, |w| w.ask_discard_recording());
        for (index, name) in actions::VIEW.iter().enumerate() {
            self.add_action(name, move |w| w.show_view(index));
        }
        if let Some(action) = self.add_takes_action() {
            action.set_enabled(false);
        }
        self.update_fullscreen_action();
        self.sync_recording();

        let quit = gio::SimpleAction::new("quit", None);
        let weak = self.weak();
        quit.connect_activate(move |_, _| {
            if let Some(window) = weak.upgrade() {
                window.request_quit(Quit::Application);
            }
        });
        app.add_action(&quit);

        app.set_accels_for_action("win.open-score", &["<Control>o"]);
        app.set_accels_for_action("win.add-takes", &["<Control><Shift>o"]);
        app.set_accels_for_action("win.preferences", &["<Control>comma"]);
        app.set_accels_for_action("win.shortcuts", &["<Control>question"]);
        app.set_accels_for_action("win.close", &["<Control>w"]);
        app.set_accels_for_action("win.main-menu", &["F10"]);
        app.set_accels_for_action("win.fullscreen-score", &["F11"]);
        app.set_accels_for_action("win.record", &["<Control><Shift>r"]);
        app.set_accels_for_action("win.stop-recording", &["<Control><Shift>s"]);
        app.set_accels_for_action("win.discard-recording", &["<Control><Shift>d"]);
        app.set_accels_for_action("app.quit", &["<Control>q"]);
        for (name, keys) in actions::VIEW.iter().zip(["<Alt>1", "<Alt>2", "<Alt>3"]) {
            app.set_accels_for_action(&format!("win.{name}"), &[keys]);
        }
    }

    /// The **Add Takes** action, which is enabled only while the loaded score accepts takes.
    fn add_takes_action(&self) -> Option<gio::SimpleAction> {
        self.inner
            .window
            .lookup_action(actions::ADD_TAKES)
            .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
    }

    /// Wires the session, the pages and the close request to the window.
    fn connect_signals(&self) {
        let inner = &self.inner;
        let weak = self.weak();
        inner.session.connect_changed(move || {
            if let Some(window) = weak.upgrade() {
                window.refresh();
            }
        });

        let weak = self.weak();
        inner.score_page.connect_recording_stop(move || {
            if let Some(window) = weak.upgrade() {
                window.stop_recording();
            }
        });
        let weak = self.weak();
        inner.score_page.connect_recording_discard(move || {
            if let Some(window) = weak.upgrade() {
                window.ask_discard_recording();
            }
        });

        let weak = self.weak();
        inner.score_page.connect_take_activated(move |take| {
            let Some(window) = weak.upgrade() else { return };
            window.open_take(&take);
            let hooks: Vec<_> = window.inner.on_take.borrow().clone();
            for hook in hooks {
                hook(&window, take.clone());
            }
        });

        let weak = self.weak();
        inner.nav_view.connect_popped(move |_, page| {
            let Some(window) = weak.upgrade() else { return };
            let mut open = window.inner.take_page.borrow_mut();
            if open.as_ref().is_some_and(|t| t.page() == page) {
                open.take();
            }
        });

        let weak = self.weak();
        inner.nav_view.connect_visible_page_notify(move |_| {
            if let Some(window) = weak.upgrade() {
                window.update_fullscreen_action();
            }
        });

        let weak = self.weak();
        inner
            .score_page
            .view_stack()
            .connect_visible_child_name_notify(move |_| {
                if let Some(window) = weak.upgrade() {
                    window.update_fullscreen_action();
                }
            });

        let weak = self.weak();
        inner.fullscreen.connect_leave(move || {
            if let Some(window) = weak.upgrade() {
                window.leave_fullscreen(true);
            }
        });

        let weak = self.weak();
        inner.window.connect_fullscreened_notify(move |w| {
            let Some(window) = weak.upgrade() else { return };
            let inner = &window.inner;
            match inner.fullscreen_request.get() {
                // The answer to the request, which is now settled.
                Some(asked) if asked == w.is_fullscreen() => inner.fullscreen_request.set(None),
                // The answer to an earlier request.
                Some(_) => return,
                None => {}
            }
            if !inner.fullscreen_active.get() {
                return;
            }
            if w.is_fullscreen() {
                inner.seen_fullscreen.set(true);
            } else if inner.seen_fullscreen.get() {
                // The window manager ended fullscreen: the mode ends with it.
                window.leave_fullscreen(false);
            }
        });

        let weak = self.weak();
        inner.score_page.connect_choose_another(move |take| {
            if let Some(window) = weak.upgrade() {
                window.choose_another_file(take);
            }
        });

        let weak = self.weak();
        inner.window.connect_close_request(move |_| {
            let Some(window) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if window.request_quit(Quit::Window) {
                glib::Propagation::Proceed
            } else {
                glib::Propagation::Stop
            }
        });
    }

    /// Brings the page and the actions up to date with the session.
    fn refresh(&self) {
        let inner = &self.inner;
        let loaded = inner.session.loaded();
        let generation = inner.session.generation();
        if inner.fullscreen_active.get()
            && (loaded.is_none() || inner.shown_generation.get() != generation)
        {
            self.leave_fullscreen(true);
        }
        // The full-screen score stays on screen while it is on, however often the session
        // changes (the analysis progress alone refreshes the window).
        if !inner.fullscreen_active.get() {
            inner
                .root_stack
                .set_visible_child_name(if loaded.is_some() {
                    pages::SCORES
                } else {
                    pages::EMPTY
                });
        }
        if inner.shown_generation.replace(generation) != generation {
            // Another score: nothing of the old pages may stay.
            inner.nav_view.pop_to_page(inner.score_page.page());
            inner.score_page.set_score(None);
        }
        inner.score_page.set_score(loaded.map(|s| s.id));
        // Cloned out first: a refresh may rate the take and start another one.
        let open = inner.take_page.borrow().clone();
        if let Some(page) = open {
            page.refresh();
        }
        self.update_add_takes();
        self.update_fullscreen_action();
        self.sync_recording();
    }

    /// Pushes the page of `take` over the score page, and keeps it up to date until it is popped.
    fn open_take(&self, take: &TakeId) {
        let inner = &self.inner;
        let Some(score) = inner.score_page.score() else {
            return;
        };
        inner.nav_view.pop_to_page(inner.score_page.page());
        let page = TakePage::new(inner.session.clone(), score, take.clone());
        inner.nav_view.push(page.page());
        *inner.take_page.borrow_mut() = Some(page);
    }

    /// Enables **Add Takes** only while the loaded score accepts takes.
    fn update_add_takes(&self) {
        if let Some(action) = self.add_takes_action() {
            action.set_enabled(
                self.inner.score_page.accepts_takes() && !self.inner.session.recording_busy(),
            );
        }
    }

    /// Switches the score page to its `index`th view; the take page has one view only.
    fn show_view(&self, index: usize) {
        let inner = &self.inner;
        if inner.fullscreen_active.get() {
            return;
        }
        if inner.nav_view.visible_page().as_ref() != Some(inner.score_page.page()) {
            return;
        }
        let stack = inner.score_page.view_stack();
        let target = stack
            .pages()
            .item(index as u32)
            .and_then(|p| p.downcast::<adw::ViewStackPage>().ok());
        if let Some(target) = target {
            stack.set_visible_child(&target.child());
        }
    }

    /// The `win.fullscreen-score` action.
    fn fullscreen_action(&self) -> Option<gio::SimpleAction> {
        self.inner
            .window
            .lookup_action(actions::FULLSCREEN_SCORE)
            .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
    }

    /// Enables the full-screen action by the conditions of FR-037: a score is loaded, the
    /// Score view is shown on the Score page, and no import is running. Inside the mode it is
    /// always enabled, since it is the way out.
    fn update_fullscreen_action(&self) {
        let inner = &self.inner;
        let Some(action) = self.fullscreen_action() else {
            return;
        };
        let on_score_view = inner.nav_view.visible_page().as_ref() == Some(inner.score_page.page())
            && inner.score_page.visible_view().as_deref() == Some(views::SCORE);
        let free = inner.imports_running.get() == 0 && !inner.session.recording_busy();
        action.set_enabled(
            inner.fullscreen_active.get()
                || (inner.session.loaded().is_some() && on_score_view && free),
        );
        let record = inner.score_page.accepts_takes() && on_score_view && free;
        if let Some(action) = self.simple_action(actions::RECORD) {
            action.set_enabled(record && !inner.fullscreen_active.get());
        }
    }

    /// A `win` action by name.
    fn simple_action(&self, name: &str) -> Option<gio::SimpleAction> {
        self.inner
            .window
            .lookup_action(name)
            .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
    }

    /// Enters the full-screen score, or leaves it.
    fn toggle_fullscreen(&self) {
        if self.inner.fullscreen_active.get() {
            self.leave_fullscreen(true);
        } else {
            self.enter_fullscreen();
        }
    }

    /// The actions that do nothing while the full-screen score is on.
    fn disabled_in_fullscreen() -> impl Iterator<Item = &'static str> {
        [
            actions::OPEN_SCORE,
            actions::ADD_TAKES,
            actions::PREFERENCES,
            actions::SHORTCUTS,
            actions::ABOUT,
            actions::MAIN_MENU,
        ]
        .into_iter()
        .chain(actions::VIEW)
    }

    /// Switches to the full-screen score at the page that holds the Score view's first visible
    /// measure.
    fn enter_fullscreen(&self) {
        let inner = &self.inner;
        let enabled = self.fullscreen_action().is_some_and(|a| a.is_enabled());
        if inner.fullscreen_active.get() || !enabled {
            return;
        }
        let Some(summary) = inner.session.loaded() else {
            return;
        };
        let Ok(notation) = inner.session.notation(&summary.id) else {
            return;
        };
        let anchor = inner.score_page.first_visible_measure();
        inner.fullscreen_active.set(true);
        let was = self.is_fullscreen_requested();
        inner.was_fullscreen.set(was);
        inner
            .seen_fullscreen
            .set(was && inner.window.is_fullscreen());
        for name in Self::disabled_in_fullscreen() {
            if let Some(action) = inner
                .window
                .lookup_action(name)
                .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
            {
                action.set_enabled(false);
            }
        }
        inner.fullscreen.show(&summary, (*notation).clone(), anchor);
        inner.root_stack.set_visible_child_name(pages::FULLSCREEN);
        if !was {
            inner.fullscreen_request.set(Some(true));
            inner.window.set_fullscreened(true);
        }
        self.hold_idle();
        inner.fullscreen.grab_focus();
    }

    /// Returns to the Score view, scrolled to the system of the page last read. `restore` asks
    /// the window to leave fullscreen unless it was fullscreen before; the window manager
    /// ending fullscreen has done that already.
    fn leave_fullscreen(&self, restore: bool) {
        let inner = &self.inner;
        if !inner.fullscreen_active.replace(false) {
            return;
        }
        let anchor = inner.fullscreen.anchor_measure();
        self.release_idle_hold();
        if inner.session.loaded().is_some() {
            inner.root_stack.set_visible_child_name(pages::SCORES);
        } else {
            inner.root_stack.set_visible_child_name(pages::EMPTY);
        }
        if restore && !inner.was_fullscreen.get() {
            inner.fullscreen_request.set(Some(false));
            inner.window.set_fullscreened(false);
        }
        for name in Self::disabled_in_fullscreen() {
            if name == actions::ADD_TAKES {
                continue;
            }
            if let Some(action) = inner
                .window
                .lookup_action(name)
                .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
            {
                action.set_enabled(true);
            }
        }
        self.update_add_takes();
        self.update_fullscreen_action();
        self.sync_recording();
        // Once the Score view has its allocation again, which a hidden page lacks.
        let weak = self.weak();
        glib::idle_add_local_once(move || {
            if let Some(window) = weak.upgrade() {
                window.inner.score_page.scroll_to_measure(anchor);
            }
        });
        inner.score_page.scroll_to_measure(anchor);
    }

    /// Brings the bar, the page, the locks and the announcements up to date with the recording,
    /// and walks a recording that has stopped through its notices and the save chooser.
    fn sync_recording(&self) {
        let inner = &self.inner;
        let session = &inner.session;
        let state = session.recording_state();
        let busy = session.recording_busy();
        let page = &inner.score_page;
        page.show_recording(state.is_some());
        if let Some(state) = &state {
            page.set_recording_limit(session.recording_limit_seconds());
            page.set_recording_phase(match state {
                RecordingState::Saving => RecordingPhase::Saving,
                RecordingState::Stopped(StopReason::LimitReached) => RecordingPhase::LimitReached,
                RecordingState::Recording => RecordingPhase::Recording,
                _ => RecordingPhase::Stopped,
            });
            if *state == RecordingState::Recording {
                page.set_recording_elapsed(session.recording_elapsed().unwrap_or(0));
            }
        }
        let running = state == Some(RecordingState::Recording);
        match (running, inner.was_recording.replace(running)) {
            (true, false) => page.announce_recording_started(),
            (false, true) => page.announce_recording_stopped(),
            _ => {}
        }

        page.set_recording_locked(busy);
        for button in &inner.menu_buttons {
            button.set_sensitive(!busy);
        }
        let others = !busy && !inner.fullscreen_active.get();
        for name in Self::disabled_in_fullscreen().filter(|n| *n != actions::ADD_TAKES) {
            if let Some(action) = self.simple_action(name) {
                action.set_enabled(others);
            }
        }
        self.update_add_takes();
        let discardable = matches!(
            state,
            Some(
                RecordingState::Recording
                    | RecordingState::Stopped(_)
                    | RecordingState::Failed(_, true)
            )
        );
        if let Some(action) = self.simple_action(actions::STOP_RECORDING) {
            action.set_enabled(running);
        }
        if let Some(action) = self.simple_action(actions::DISCARD_RECORDING) {
            action.set_enabled(discardable && !inner.discard_asking.get());
        }
        let ended = matches!(
            state,
            Some(RecordingState::Stopped(_) | RecordingState::Failed(..))
        );
        if ended && !inner.recording_flow.replace(true) {
            let window = self.clone();
            glib::spawn_future_local(async move { window.walk_ended_recording().await });
        }
    }

    /// Starts a recording of the loaded score, or tells the player why it cannot start.
    fn start_recording(&self) {
        let enabled = self
            .simple_action(actions::RECORD)
            .is_some_and(|a| a.is_enabled());
        if !enabled {
            return;
        }
        let window = self.clone();
        glib::spawn_future_local(async move {
            if let Err(sentence) = window.inner.session.start_recording().await {
                dialogs::recording_notice(
                    &window.inner.window,
                    &tr("The recording could not start"),
                    &sentence,
                )
                .await;
            }
        });
    }

    /// Ends the running recording and offers to save it.
    fn stop_recording(&self) {
        let inner = &self.inner;
        if inner.session.recording_state() != Some(RecordingState::Recording) {
            // It ended by itself a moment ago; the walk starts from here instead of the next tick.
            self.sync_recording();
            return;
        }
        // Held before the stop, so the change it notifies does not start a second walk.
        inner.recording_flow.set(true);
        let _ = inner.session.stop_recording();
        let window = self.clone();
        glib::spawn_future_local(async move { window.walk_ended_recording().await });
    }

    /// Asks "Discard this recording?" and drops the recording when the player says so.
    fn ask_discard_recording(&self) {
        let inner = &self.inner;
        let discardable = matches!(
            inner.session.recording_state(),
            Some(
                RecordingState::Recording
                    | RecordingState::Stopped(_)
                    | RecordingState::Failed(_, true)
            )
        );
        if !discardable || inner.discard_asking.replace(true) {
            return;
        }
        self.sync_recording();
        let window = self.clone();
        glib::spawn_future_local(async move {
            let discard = dialogs::confirm_discard_recording(&window.inner.window).await;
            window.inner.discard_asking.set(false);
            if discard {
                window.inner.session.discard_recording();
            }
            window.sync_recording();
        });
    }

    /// Takes a recording that has stopped through what the player must see and decide: why it
    /// stopped, the save chooser, and the question when the chooser is cancelled. It ends when
    /// the recording is saved or discarded.
    async fn walk_ended_recording(&self) {
        let inner = &self.inner;
        let session = &inner.session;
        let mut told = false;
        while let Some(state) = session.recording_state() {
            if !matches!(
                state,
                RecordingState::Stopped(_) | RecordingState::Failed(..)
            ) {
                break;
            }
            if !told {
                told = true;
                if let Some(sentence) =
                    recording_end_sentence(&state, session.recording_limit_seconds())
                {
                    dialogs::recording_notice(
                        &inner.window,
                        &tr("The recording stopped"),
                        &sentence,
                    )
                    .await;
                    continue;
                }
            }
            if matches!(state, RecordingState::Failed(_, false)) {
                session.discard_recording();
                break;
            }
            let Some(path) = self.choose_save_path().await else {
                if dialogs::confirm_discard_recording(&inner.window).await {
                    session.discard_recording();
                    break;
                }
                continue;
            };
            match session.save_recording(path).await {
                SaveReply::Saved => {
                    inner
                        .score_page
                        .show_view(crate::ui::score_page::views::TAKES);
                    break;
                }
                SaveReply::NotAdded(sentence) => {
                    dialogs::show_error(&inner.window, &tr("Takes could not be added"), &sentence);
                    break;
                }
                SaveReply::Failed(sentence) => {
                    dialogs::recording_notice(
                        &inner.window,
                        &tr("The recording could not be saved"),
                        &sentence,
                    )
                    .await;
                }
            }
        }
        inner.recording_flow.set(false);
        self.sync_recording();
    }

    /// Asks where to save the recording: the name offered is the score's title and the time.
    async fn choose_save_path(&self) -> Option<PathBuf> {
        let inner = &self.inner;
        let title = inner.session.loaded().map(|s| s.title).unwrap_or_default();
        let stamp = glib::DateTime::now_local()
            .ok()
            .and_then(|now| now.format("%Y-%m-%d %H-%M").ok())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let name = suggested_file_name(&title, &stamp);
        let hook = inner.save_chooser.borrow().clone();
        if let Some(chooser) = hook {
            return chooser(&name);
        }
        let dialog = gtk::FileDialog::builder()
            .title(tr("Save Recording"))
            .modal(true)
            .initial_name(name)
            .filters(&filters(&tr("Opus audio"), &["opus"], &[]))
            .build();
        pick(dialog.save_future(Some(&inner.window)).await)
    }

    /// Keeps the screen from blanking while the player reads.
    fn hold_idle(&self) {
        let inner = &self.inner;
        self.release_idle_hold();
        let cookie = inner.app.inhibit(
            Some(&inner.window),
            gtk::ApplicationInhibitFlags::IDLE,
            Some(&tr("Reading the score")),
        );
        inner.idle_cookie.set((cookie != 0).then_some(cookie));
    }

    /// Lets the screen blank again.
    fn release_idle_hold(&self) {
        if let Some(cookie) = self.inner.idle_cookie.take() {
            self.inner.app.uninhibit(cookie);
        }
    }

    /// Opens the main menu of the header bar that is on screen.
    fn open_main_menu(&self) {
        if let Some(button) = self.inner.menu_buttons.iter().find(|b| b.is_mapped()) {
            button.popup();
        }
    }

    /// Shows the About dialog.
    fn show_about(&self) {
        let about = adw::AboutDialog::builder()
            .application_name(tr("Hindsight"))
            .application_icon(crate::ui::APP_ID)
            .version(env!("CARGO_PKG_VERSION"))
            .build();
        about.present(Some(&self.inner.window));
    }

    /// Asks for a score file and imports it.
    fn choose_score(&self) {
        let window = self.clone();
        glib::spawn_future_local(async move {
            let dialog = gtk::FileDialog::builder()
                .title(tr("Open Score"))
                .modal(true)
                .filters(&filters(
                    &tr("MusicXML scores"),
                    &["musicxml", "xml", "mxl"],
                    &[],
                ))
                .build();
            if let Some(path) = pick(dialog.open_future(Some(&window.inner.window)).await) {
                window.open_score_path(path);
            }
        });
    }

    /// Runs the import flow for a chosen score file. The player's files are only read.
    pub fn open_score_path(&self, path: PathBuf) {
        if self.inner.session.recording_busy() {
            return;
        }
        let window = self.clone();
        let running = &self.inner.imports_running;
        running.set(running.get() + 1);
        self.update_fullscreen_action();
        glib::spawn_future_local(async move {
            window.import_flow(path).await;
            let running = &window.inner.imports_running;
            running.set(running.get() - 1);
            window.update_fullscreen_action();
        });
    }

    /// Walks one score file through the origin and part dialogs until it is imported or stopped.
    async fn import_flow(&self, path: PathBuf) {
        let inner = &self.inner;
        let parent = &inner.window;
        let mut pending = PendingImport::new(&path, sidecar_beside(&path).is_file());
        let mut sidecar: Option<PathBuf> = None;
        if pending.start() == ImportState::Origin {
            loop {
                let answer = dialogs::score_origin(
                    parent,
                    &path,
                    pending.provenance,
                    pending.review_status,
                    sidecar_unknowable(&path),
                )
                .await;
                match answer {
                    OriginAnswer::Import {
                        provenance,
                        review_status,
                    } => {
                        pending.confirm_origin(provenance, review_status);
                        break;
                    }
                    OriginAnswer::AddSidecar => {
                        if let Some(chosen) = self.choose_sidecar().await {
                            pending = PendingImport::new(&path, true);
                            pending.start();
                            sidecar = Some(chosen);
                            break;
                        }
                    }
                    OriginAnswer::Cancel => {
                        pending.cancel();
                        return;
                    }
                }
            }
        }
        loop {
            match inner
                .session
                .import_with(&mut pending, sidecar.clone())
                .await
            {
                ImportReply::Imported(_) => return,
                ImportReply::Staged(_) => {
                    self.replace_loaded().await;
                    return;
                }
                ImportReply::AlreadyLoaded => {
                    self.toast(tr("This score is already loaded"));
                    return;
                }
                ImportReply::NeedsPart(parts) => match dialogs::choose_part(parent, &parts).await {
                    Some(id) => {
                        pending.choose_part(id);
                    }
                    None => {
                        pending.cancel();
                        return;
                    }
                },
                ImportReply::Failed(sentence) => {
                    dialogs::show_error(parent, &tr("The score could not be opened"), &sentence);
                    return;
                }
            }
        }
    }

    /// Swaps the staged score in for the loaded one, after asking when that drops takes, ratings
    /// or reports. Cancel leaves the loaded score as it is.
    async fn replace_loaded(&self) {
        let session = &self.inner.session;
        let loss = self.loss().filter(LossSummary::needs_dialog);
        if let Some(loss) = loss
            && !dialogs::confirm_replace(&self.inner.window, &loss).await
        {
            session.discard_staged();
            return;
        }
        session.commit_staged();
    }

    /// Asks for an OMR sidecar file.
    async fn choose_sidecar(&self) -> Option<PathBuf> {
        let dialog = gtk::FileDialog::builder()
            .title(tr("Add OMR Sidecar"))
            .modal(true)
            .filters(&filters(&tr("OMR sidecars"), &["json"], &[]))
            .build();
        pick(dialog.open_future(Some(&self.inner.window)).await)
    }

    /// Asks for recordings and adds a take for each.
    fn choose_takes(&self) {
        let window = self.clone();
        glib::spawn_future_local(async move {
            let dialog = gtk::FileDialog::builder()
                .title(tr("Add Takes"))
                .modal(true)
                .filters(&media_filters())
                .build();
            let chosen = dialog
                .open_multiple_future(Some(&window.inner.window))
                .await;
            let paths: Vec<PathBuf> = chosen
                .map(|files| {
                    files
                        .iter::<gio::File>()
                        .filter_map(|f| f.ok()?.path())
                        .collect()
                })
                .unwrap_or_default();
            if !paths.is_empty() {
                window.add_takes_paths(&paths);
            }
        });
    }

    /// Adds a take for each file to the loaded score, or says why that is not possible.
    pub fn add_takes_paths(&self, paths: &[PathBuf]) {
        let inner = &self.inner;
        let Some(score) = inner.session.loaded() else {
            dialogs::show_error(
                &inner.window,
                &tr("Takes could not be added"),
                &tr("Open a score first."),
            );
            return;
        };
        match inner.session.add_takes(&score.id, paths) {
            Ok(_) => inner
                .score_page
                .show_view(crate::ui::score_page::views::TAKES),
            Err(sentence) => {
                dialogs::show_error(&inner.window, &tr("Takes could not be added"), &sentence);
            }
        }
    }

    /// Asks for a replacement recording for a take whose file was rejected.
    fn choose_another_file(&self, take: TakeId) {
        let window = self.clone();
        glib::spawn_future_local(async move {
            let dialog = gtk::FileDialog::builder()
                .title(tr("Choose Another File"))
                .modal(true)
                .filters(&media_filters())
                .build();
            if let Some(path) = pick(dialog.open_future(Some(&window.inner.window)).await) {
                window.retry_media_path(&take, path);
            }
        });
    }

    /// Copies `path` into a take whose earlier file was rejected.
    pub fn retry_media_path(&self, take: &TakeId, path: PathBuf) {
        self.inner.session.retry_media(take, path);
    }

    /// True when the window may close or the app quit now. Otherwise the Quit? dialog is shown,
    /// and **Quit** repeats the request.
    fn request_quit(&self, kind: Quit) -> bool {
        let inner = &self.inner;
        let loss = if inner.quit_confirmed.get() {
            None
        } else {
            self.loss().filter(LossSummary::needs_dialog)
        };
        let Some(loss) = loss else {
            if matches!(kind, Quit::Application) {
                inner.app.quit();
            }
            return true;
        };
        if !inner.quit_asking.replace(true) {
            let window = self.clone();
            glib::spawn_future_local(async move {
                let quit = dialogs::confirm_quit(&window.inner.window, &loss).await;
                window.inner.quit_asking.set(false);
                if quit {
                    // A recording that is being written is not left half-saved.
                    while window.inner.session.recording_state() == Some(RecordingState::Saving) {
                        glib::timeout_future(Duration::from_millis(50)).await;
                    }
                    window.inner.quit_confirmed.set(true);
                    match kind {
                        Quit::Window => window.inner.window.close(),
                        Quit::Application => window.inner.app.quit(),
                    };
                }
            });
        }
        false
    }

    /// What quitting or replacing the score would lose, or `None` when the engine cannot say.
    fn loss(&self) -> Option<LossSummary> {
        let session = &self.inner.session;
        let reports = session.report_history.borrow().values().map(Vec::len).sum();
        loss_summary(session.engine().ok().as_ref(), reports)
            .ok()
            .map(|loss| loss.with_recording(session.recording_at_stake()))
    }
}

/// What a quit request closes.
#[derive(Clone, Copy)]
enum Quit {
    Window,
    Application,
}

/// Where the OMR sidecar of a score would sit.
fn sidecar_beside(score: &Path) -> PathBuf {
    let stem = score
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    score.with_file_name(format!("{stem}.omr.json"))
}

/// A portal path hides the folder's other files, so a missing sidecar proves nothing there.
fn sidecar_unknowable(score: &Path) -> bool {
    score.starts_with("/run/user") && score.components().any(|c| c.as_os_str() == "doc")
}

/// The local path of a chosen file; `None` when the dialog was dismissed or the file is remote.
fn pick(chosen: Result<gio::File, glib::Error>) -> Option<PathBuf> {
    chosen.ok().and_then(|file| file.path())
}

/// A file dialog's filter list holding one filter by suffix and MIME type.
fn filters(name: &str, suffixes: &[&str], mime_types: &[&str]) -> gio::ListStore {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(name));
    for suffix in suffixes {
        filter.add_suffix(suffix);
    }
    for mime in mime_types {
        filter.add_mime_type(mime);
    }
    let store = gio::ListStore::new::<gtk::FileFilter>();
    store.append(&filter);
    store
}

/// The file filter for recordings.
fn media_filters() -> gio::ListStore {
    filters(&tr("Audio and video"), &[], &["audio/*", "video/*"])
}

/// The primary menu: preferences, shortcuts and About.
fn main_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let settings = gio::Menu::new();
    settings.append(Some(&tr("Preferences")), Some("win.preferences"));
    settings.append(Some(&tr("Keyboard Shortcuts")), Some("win.shortcuts"));
    menu.append_section(None, &settings);
    let about = gio::Menu::new();
    about.append(Some(&tr("About Hindsight")), Some("win.about"));
    menu.append_section(None, &about);
    menu
}

/// A header bar button that opens `menu`.
fn menu_button(menu: &gio::Menu) -> gtk::MenuButton {
    gtk::MenuButton::builder()
        .name(names::MENU_BUTTON)
        .icon_name("open-menu-symbolic")
        .tooltip_text(tr("Main Menu"))
        .menu_model(menu)
        .build()
}

/// An **Open Score…** button that triggers the `open-score` action.
pub fn open_button(name: &str) -> gtk::Button {
    gtk::Button::builder()
        .name(name)
        .label(tr("Open Score…"))
        .tooltip_text(tr("Open Score…"))
        .can_shrink(true)
        .action_name("win.open-score")
        .build()
}

/// The page shown while no score is open, with its status page and open button.
fn empty_page(menu_button: &gtk::MenuButton) -> (adw::ToolbarView, adw::StatusPage, gtk::Button) {
    let button = open_button(names::EMPTY_OPEN_BUTTON);
    button.add_css_class("suggested-action");
    button.add_css_class("pill");
    button.set_halign(gtk::Align::Center);

    let status = adw::StatusPage::builder()
        .name(names::EMPTY_STATE)
        .icon_name("document-open-symbolic")
        .title(tr("Open a MusicXML score to begin"))
        .child(&button)
        .vexpand(true)
        .build();

    let header = adw::HeaderBar::new();
    header.pack_end(menu_button);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&status));
    (view, status, button)
}
