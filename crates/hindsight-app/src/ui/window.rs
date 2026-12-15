//! The main window: a split view (sidebar of scores, content) and the empty state.

use std::rc::Rc;

use gtk4 as gtk;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::session::Session;

/// Narrower than this the split view shows one page at a time.
const COLLAPSE_BELOW: &str = "max-width: 600sp";
/// Narrowest supported window (SC-012).
pub const MIN_WIDTH: i32 = 360;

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
}

/// Page names of the root stack.
pub mod pages {
    pub const EMPTY: &str = "empty";
    pub const SCORES: &str = "scores";
}

/// Actions in the `win` group; the main menu and the buttons refer to them by name.
pub mod actions {
    pub const OPEN_SCORE: &str = "open-score";
    pub const PREFERENCES: &str = "preferences";
    pub const SHORTCUTS: &str = "shortcuts";
    pub const ABOUT: &str = "about";
}

/// The main window and handles to the widgets later code and tests reach into. Clones share the widgets.
#[derive(Clone)]
pub struct Window {
    window: adw::ApplicationWindow,
    session: Rc<Session>,
    root_stack: gtk::Stack,
    split_view: adw::NavigationSplitView,
    score_list: gtk::ListBox,
    empty_state: adw::StatusPage,
    empty_open_button: gtk::Button,
    sidebar_open_button: gtk::Button,
    menu_buttons: [gtk::MenuButton; 2],
}

impl Window {
    pub fn new(app: &adw::Application, session: Rc<Session>) -> Window {
        let menu = main_menu();
        let menu_buttons = [menu_button(&menu), menu_button(&menu)];

        let (empty_page, empty_state, empty_open_button) = empty_page(&menu_buttons[0]);
        let (split_view, score_list, sidebar_open_button) = split_view(&menu_buttons[1]);

        let root_stack = gtk::Stack::builder().name(names::ROOT_STACK).build();
        root_stack.add_named(&empty_page, Some(pages::EMPTY));
        root_stack.add_named(&split_view, Some(pages::SCORES));
        root_stack.set_visible_child_name(pages::EMPTY);

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .name(names::WINDOW)
            .title(tr("Hindsight"))
            .default_width(1000)
            .default_height(700)
            .width_request(MIN_WIDTH)
            .content(&root_stack)
            .build();

        let breakpoint = adw::Breakpoint::new(
            adw::BreakpointCondition::parse(COLLAPSE_BELOW).expect("valid breakpoint condition"),
        );
        breakpoint.add_setter(&split_view, "collapsed", Some(&true.to_value()));
        window.add_breakpoint(breakpoint);

        add_actions(&window);
        app.set_accels_for_action("win.open-score", &["<Control>o"]);
        app.set_accels_for_action("win.preferences", &["<Control>comma"]);
        app.set_accels_for_action("win.shortcuts", &["<Control>question"]);

        Window {
            window,
            session,
            root_stack,
            split_view,
            score_list,
            empty_state,
            empty_open_button,
            sidebar_open_button,
            menu_buttons,
        }
    }

    pub fn present(&self) {
        self.window.present();
    }

    pub fn window(&self) -> &adw::ApplicationWindow {
        &self.window
    }

    pub fn session(&self) -> &Rc<Session> {
        &self.session
    }

    pub fn root_stack(&self) -> &gtk::Stack {
        &self.root_stack
    }

    pub fn split_view(&self) -> &adw::NavigationSplitView {
        &self.split_view
    }

    pub fn score_list(&self) -> &gtk::ListBox {
        &self.score_list
    }

    pub fn empty_state(&self) -> &adw::StatusPage {
        &self.empty_state
    }

    /// The **Open Score…** button of the empty state.
    pub fn empty_open_button(&self) -> &gtk::Button {
        &self.empty_open_button
    }

    /// The **Open Score…** button in the sidebar header.
    pub fn sidebar_open_button(&self) -> &gtk::Button {
        &self.sidebar_open_button
    }

    /// The main menu buttons: the empty state's header first, the sidebar's second.
    pub fn menu_buttons(&self) -> &[gtk::MenuButton; 2] {
        &self.menu_buttons
    }

    /// Whether the empty state is what the window shows.
    pub fn shows_empty_state(&self) -> bool {
        self.root_stack.visible_child_name().as_deref() == Some(pages::EMPTY)
    }
}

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

fn menu_button(menu: &gio::Menu) -> gtk::MenuButton {
    gtk::MenuButton::builder()
        .name(names::MENU_BUTTON)
        .icon_name("open-menu-symbolic")
        .tooltip_text(tr("Main Menu"))
        .primary(true)
        .menu_model(menu)
        .build()
}

fn open_button(name: &str) -> gtk::Button {
    gtk::Button::builder()
        .name(name)
        .label(tr("Open Score…"))
        .action_name("win.open-score")
        .build()
}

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

fn split_view(
    menu_button: &gtk::MenuButton,
) -> (adw::NavigationSplitView, gtk::ListBox, gtk::Button) {
    let open = open_button(names::SIDEBAR_OPEN_BUTTON);
    let header = adw::HeaderBar::new();
    header.pack_start(&open);
    header.pack_end(menu_button);

    let list = gtk::ListBox::builder()
        .name(names::SCORE_LIST)
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["navigation-sidebar"])
        .build();
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&list)
        .build();
    let sidebar_view = adw::ToolbarView::new();
    sidebar_view.add_top_bar(&header);
    sidebar_view.set_content(Some(&scroller));
    let sidebar = adw::NavigationPage::builder()
        .title(tr("Scores"))
        .child(&sidebar_view)
        .build();

    let content_view = adw::ToolbarView::new();
    content_view.add_top_bar(&adw::HeaderBar::new());
    let content = adw::NavigationPage::builder()
        .title(tr("Hindsight"))
        .child(&content_view)
        .build();

    let split = adw::NavigationSplitView::builder()
        .name(names::SPLIT_VIEW)
        .sidebar(&sidebar)
        .content(&content)
        .build();
    (split, list, open)
}

/// The actions exist so the menu and buttons have targets. Their handlers come with their features.
fn add_actions(window: &adw::ApplicationWindow) {
    for name in [
        actions::OPEN_SCORE,
        actions::PREFERENCES,
        actions::SHORTCUTS,
        actions::ABOUT,
    ] {
        window.add_action(&gio::SimpleAction::new(name, None));
    }
}
