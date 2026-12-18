//! The main window: a split view (sidebar of scores, content) and the empty state. It owns the
//! flows that start with a file chooser: opening scores and adding takes.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use gtk4 as gtk;
use hindsight_core::{ScoreId, ScoreSummary, TakeId};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::ui::dialogs::{self, OriginAnswer};
use crate::ui::preferences;
use crate::ui::score_list::ScoreList;
use crate::ui::score_page::ScorePage;
use crate::ui::take_page::TakePage;
use hindsight_app::present::import::{ImportState, PendingImport};
use hindsight_app::present::loss::{LossSummary, loss_summary};
use hindsight_app::session::{ImportReply, Session};

/// Narrower than this the split view shows one page at a time.
const COLLAPSE_BELOW: &str = "max-width: 600sp";
/// Narrowest supported window width.
pub const MIN_WIDTH: i32 = 360;
/// Least window height: the take page's header, facts, banner, notation and bottom bar fit it.
pub const MIN_HEIGHT: i32 = 400;

/// Widget names, so tests and later code can find widgets by name.
pub mod names {
    pub const WINDOW: &str = "main-window";
    pub const ROOT_STACK: &str = "root-stack";
    pub const SPLIT_VIEW: &str = "split-view";
    pub const SCORE_LIST: &str = "score-list";
    pub const EMPTY_STATE: &str = "empty-state";
    pub const EMPTY_OPEN_BUTTON: &str = "empty-open-score";
    pub const SIDEBAR_OPEN_BUTTON: &str = "sidebar-open-score";
    pub const MENU_BUTTON: &str = "main-menu";
    pub const CONTENT_STACK: &str = "content-stack";
    pub const NAV_VIEW: &str = "content-navigation";
}

/// Page names of the root stack.
pub mod pages {
    pub const EMPTY: &str = "empty";
    pub const SCORES: &str = "scores";
}

/// Page names of the content stack.
mod content {
    pub const NONE: &str = "none";
    pub const SCORE: &str = "score";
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
    /// `view-1` to `view-3`.
    pub const VIEW: [&str; 3] = ["view-1", "view-2", "view-3"];
}

/// A callback of [`Window::connect_take_activated`].
type TakeHook = Rc<dyn Fn(&Window, TakeId)>;

/// The window's widgets and state, shared by every clone of [`Window`].
struct Inner {
    window: adw::ApplicationWindow,
    app: adw::Application,
    session: Rc<Session>,
    toasts: adw::ToastOverlay,
    root_stack: gtk::Stack,
    split_view: adw::NavigationSplitView,
    score_list: ScoreList,
    content_stack: gtk::Stack,
    nav_view: adw::NavigationView,
    score_page: ScorePage,
    empty_state: adw::StatusPage,
    empty_open_button: gtk::Button,
    sidebar_open_button: gtk::Button,
    menu_buttons: [gtk::MenuButton; 2],

    listed: RefCell<Option<Rc<Vec<ScoreSummary>>>>,
    last_toast: RefCell<Option<String>>,
    imports_running: Cell<usize>,
    quit_confirmed: Cell<bool>,
    quit_asking: Cell<bool>,
    on_take: RefCell<Vec<TakeHook>>,
    take_page: RefCell<Option<TakePage>>,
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
        let score_list = ScoreList::new();
        let score_page = ScorePage::new(session.clone());
        let nav_view = adw::NavigationView::builder().name(names::NAV_VIEW).build();
        nav_view.push(score_page.page());
        let content_stack = gtk::Stack::builder().name(names::CONTENT_STACK).build();
        content_stack.add_named(&nothing_selected(), Some(content::NONE));
        content_stack.add_named(&nav_view, Some(content::SCORE));
        content_stack.set_visible_child_name(content::NONE);
        let (split_view, sidebar_open_button) =
            split_view(&menu_buttons[1], &score_list, &content_stack);

        let root_stack = gtk::Stack::builder().name(names::ROOT_STACK).build();
        root_stack.add_named(&empty_page, Some(pages::EMPTY));
        root_stack.add_named(&split_view, Some(pages::SCORES));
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

        let breakpoint = adw::Breakpoint::new(
            adw::BreakpointCondition::parse(COLLAPSE_BELOW).expect("valid breakpoint condition"),
        );
        breakpoint.add_setter(&split_view, "collapsed", Some(&true.to_value()));
        window.add_breakpoint(breakpoint);

        let this = Window {
            inner: Rc::new(Inner {
                window,
                app: app.clone(),
                session,
                toasts,
                root_stack,
                split_view,
                score_list,
                content_stack,
                nav_view,
                score_page,
                empty_state,
                empty_open_button,
                sidebar_open_button,
                menu_buttons,
                listed: RefCell::new(None),
                last_toast: RefCell::new(None),
                imports_running: Cell::new(0),
                quit_confirmed: Cell::new(false),
                quit_asking: Cell::new(false),
                on_take: RefCell::new(Vec::new()),
                take_page: RefCell::new(None),
            }),
        };
        this.add_actions();
        this.connect_signals();
        // Every handler holds the window weakly, so a caller that drops its handle after
        // `present` would leave a window whose actions and shortcuts do nothing. The window
        // keeps itself alive until it is destroyed.
        let keep = Rc::new(RefCell::new(Some(this.clone())));
        this.inner.window.connect_destroy(move |_| {
            keep.borrow_mut().take();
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

    /// The split view of the score sidebar and the content.
    pub fn split_view(&self) -> &adw::NavigationSplitView {
        &self.inner.split_view
    }

    /// The sidebar list of scores.
    pub fn score_list(&self) -> &ScoreList {
        &self.inner.score_list
    }

    /// The page of the selected score.
    pub fn score_page(&self) -> &ScorePage {
        &self.inner.score_page
    }

    /// The navigation view of the content: the score page, with a take page pushed over it.
    pub fn nav_view(&self) -> &adw::NavigationView {
        &self.inner.nav_view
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

    /// The **Open Score…** button in the sidebar header.
    pub fn sidebar_open_button(&self) -> &gtk::Button {
        &self.inner.sidebar_open_button
    }

    /// The main menu buttons: the empty state's header first, the sidebar's second.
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
            preferences::present_with(&w.inner.window, &w.inner.session.engine, move || {
                session.refresh();
            });
        });
        self.add_action(actions::SHORTCUTS, |w| {
            dialogs::shortcuts_window(&w.inner.window).present();
        });
        self.add_action(actions::ABOUT, |w| w.show_about());
        self.add_action(actions::CLOSE, |w| w.inner.window.close());
        self.add_action(actions::MAIN_MENU, |w| w.open_main_menu());
        for (index, name) in actions::VIEW.iter().enumerate() {
            self.add_action(name, move |w| w.show_view(index));
        }
        if let Some(action) = self.add_takes_action() {
            action.set_enabled(false);
        }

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
        app.set_accels_for_action("app.quit", &["<Control>q"]);
        for (name, keys) in actions::VIEW.iter().zip(["<Alt>1", "<Alt>2", "<Alt>3"]) {
            app.set_accels_for_action(&format!("win.{name}"), &[keys]);
        }
    }

    /// The **Add Takes** action, which is enabled only while the selected score accepts takes.
    fn add_takes_action(&self) -> Option<gio::SimpleAction> {
        self.inner
            .window
            .lookup_action(actions::ADD_TAKES)
            .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
    }

    /// Wires the session, the sidebar, the pages and the close request to the window.
    fn connect_signals(&self) {
        let inner = &self.inner;
        let weak = self.weak();
        inner.session.connect_changed(move || {
            if let Some(window) = weak.upgrade() {
                window.refresh();
            }
        });

        let weak = self.weak();
        inner.score_list.connect_selected(move |id| {
            if let Some(window) = weak.upgrade() {
                window.show_score(id);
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

    /// Brings the sidebar, the page and the actions up to date with the session.
    fn refresh(&self) {
        let inner = &self.inner;
        if let Ok(scores) = inner.session.scores() {
            let unchanged = inner
                .listed
                .borrow()
                .as_ref()
                .is_some_and(|last| Rc::ptr_eq(last, &scores));
            if !unchanged {
                inner.score_list.set_scores(&scores);
                *inner.listed.borrow_mut() = Some(scores.clone());
            }
            inner
                .root_stack
                .set_visible_child_name(if scores.is_empty() {
                    pages::EMPTY
                } else {
                    pages::SCORES
                });
        }
        inner.score_page.refresh();
        // Cloned out first: a refresh may rate the take and start another one.
        let open = inner.take_page.borrow().clone();
        if let Some(page) = open {
            page.refresh();
        }
        self.update_add_takes();
    }

    /// Pushes the page of `take` over the score page, and keeps it up to date until it is popped.
    fn open_take(&self, take: &TakeId) {
        let inner = &self.inner;
        let Some(score) = inner.score_list.selected() else {
            return;
        };
        inner.nav_view.pop_to_page(inner.score_page.page());
        let page = TakePage::new(inner.session.clone(), score, take.clone());
        inner.nav_view.push(page.page());
        *inner.take_page.borrow_mut() = Some(page);
    }

    /// Enables **Add Takes** only while the selected score accepts takes.
    fn update_add_takes(&self) {
        if let Some(action) = self.add_takes_action() {
            action.set_enabled(self.inner.score_page.accepts_takes());
        }
    }

    /// Shows the selected score, or the "Select a score" page for `None`.
    fn show_score(&self, id: Option<ScoreId>) {
        let inner = &self.inner;
        let shown = id.is_some();
        inner.score_page.set_score(id);
        inner.content_stack.set_visible_child_name(if shown {
            content::SCORE
        } else {
            content::NONE
        });
        inner.nav_view.pop_to_page(inner.score_page.page());
        if shown {
            inner.split_view.set_show_content(true);
        }
        self.update_add_takes();
    }

    /// Switches the visible page's view stack to its `index`th view.
    fn show_view(&self, index: usize) {
        let Some(page) = self.inner.nav_view.visible_page() else {
            return;
        };
        let Some(stack) = find_view_stack(page.upcast_ref()) else {
            return;
        };
        let target = stack
            .pages()
            .item(index as u32)
            .and_then(|p| p.downcast::<adw::ViewStackPage>().ok());
        if let Some(target) = target {
            stack.set_visible_child(&target.child());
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
        let window = self.clone();
        let running = &self.inner.imports_running;
        running.set(running.get() + 1);
        glib::spawn_future_local(async move {
            window.import_flow(path).await;
            let running = &window.inner.imports_running;
            running.set(running.get() - 1);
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
                ImportReply::Imported(summary) | ImportReply::NameClash(summary) => {
                    inner.score_list.select(&summary.id);
                    return;
                }
                ImportReply::Duplicate { existing } => {
                    let text = match &existing {
                        Some(score) => tr("This score is already open as “{title}”")
                            .replace("{title}", &score.title),
                        None => tr("This score is already open"),
                    };
                    self.toast(text);
                    if let Some(score) = existing {
                        inner.score_list.select(&score.id);
                    }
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

    /// Adds a take for each file to the selected score, or says why that is not possible.
    pub fn add_takes_paths(&self, paths: &[PathBuf]) {
        let inner = &self.inner;
        let Some(score) = inner.score_list.selected() else {
            dialogs::show_error(
                &inner.window,
                &tr("Takes could not be added"),
                &tr("Select a score first."),
            );
            return;
        };
        match inner.session.add_takes(&score, paths) {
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

    /// What quitting would lose, or `None` when the engine cannot say.
    fn loss(&self) -> Option<LossSummary> {
        let session = &self.inner.session;
        let reports = session.report_history.borrow().values().map(Vec::len).sum();
        loss_summary(&session.engine, reports).ok()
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

/// The first view stack below `widget`: the pages of the visible navigation page.
fn find_view_stack(widget: &gtk::Widget) -> Option<adw::ViewStack> {
    let mut queue = std::collections::VecDeque::from([widget.clone()]);
    while let Some(current) = queue.pop_front() {
        if let Ok(stack) = current.clone().downcast::<adw::ViewStack>() {
            return Some(stack);
        }
        let mut child = current.first_child();
        while let Some(c) = child {
            queue.push_back(c.clone());
            child = c.next_sibling();
        }
    }
    None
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
fn open_button(name: &str) -> gtk::Button {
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

/// What the content shows while no score is selected.
fn nothing_selected() -> adw::ToolbarView {
    let status = adw::StatusPage::builder()
        .icon_name("view-list-symbolic")
        .title(tr("Select a score"))
        .vexpand(true)
        .build();
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&status));
    view
}

/// The sidebar of scores beside `content`, with the sidebar's open button.
fn split_view(
    menu_button: &gtk::MenuButton,
    list: &ScoreList,
    content: &gtk::Stack,
) -> (adw::NavigationSplitView, gtk::Button) {
    // The sidebar is too narrow for the label, which would shrink to an ellipsis.
    let open = open_button(names::SIDEBAR_OPEN_BUTTON);
    open.set_icon_name("document-open-symbolic");
    open.update_property(&[gtk::accessible::Property::Label(&tr("Open Score…"))]);
    let header = adw::HeaderBar::new();
    header.pack_start(&open);
    header.pack_end(menu_button);

    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(list.widget())
        .build();
    let sidebar_view = adw::ToolbarView::new();
    sidebar_view.add_top_bar(&header);
    sidebar_view.set_content(Some(&scroller));
    let sidebar = adw::NavigationPage::builder()
        .title(tr("Scores"))
        .child(&sidebar_view)
        .build();

    let content = adw::NavigationPage::builder()
        .title(tr("Hindsight"))
        .child(content)
        .build();

    let split = adw::NavigationSplitView::builder()
        .name(names::SPLIT_VIEW)
        .sidebar(&sidebar)
        .content(&content)
        .min_sidebar_width(240.0)
        .sidebar_width_fraction(0.3)
        .build();
    (split, open)
}
