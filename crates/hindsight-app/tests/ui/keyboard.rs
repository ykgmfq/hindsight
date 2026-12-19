//! Keys alone and assistive technology: every shortcut of the keyboard table is bound to its
//! action and the action does its job, Tab and Shift+Tab reach every control of every screen,
//! every dialog has a default and a cancel response, and controls expose names and roles.
//! Real key events are not synthesised: the compositor is headless, so a shortcut is checked
//! through the application's accelerator table and the action behind it.

use std::time::Duration;

use gtk::prelude::GtkWindowExt;
use gtk4 as gtk;
use hindsight_core::TakeId;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::import::{
    Fixture, check_buttons, click, descendants, wait_for_dialog, wait_for_no_dialog,
};
use crate::report;
use crate::support::{self, TestSession};
use crate::ui::dialogs::{self, PartDialog, QuitDialog, ReviewDialog};
use crate::ui::glance_panel::names as panel_names;
use crate::ui::score_canvas::ScoreCanvas;
use crate::ui::score_page::views as score_views;
use crate::ui::take_page::TakePage;
use crate::{Test, test_app};

/// Analyses run on a worker thread, so waits for them are long.
const ANALYSIS: Duration = Duration::from_secs(180);

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "keyboard::every_shortcut_is_bound_to_its_action",
            shortcuts_bound,
        ),
        Test::new(
            "keyboard::the_actions_behind_the_shortcuts_do_their_job",
            actions_work,
        ),
        Test::new(
            "keyboard::alt_digits_switch_the_views_of_the_current_page",
            alt_digits,
        ),
        Test::new(
            "keyboard::tab_and_shift_tab_reach_every_control",
            tab_reaches_controls,
        ),
        Test::new(
            "keyboard::the_empty_state_is_reachable_with_tab",
            empty_state_reachable,
        ),
        Test::new(
            "keyboard::every_dialog_has_a_default_and_a_cancel_response",
            dialog_responses,
        ),
        Test::new(
            "keyboard::controls_and_states_have_names_and_roles",
            names_and_roles,
        ),
        Test::new(
            "keyboard::the_rating_prompt_is_named_and_reachable",
            rating_prompt,
        ),
    ]
}

/// A window with a score, one analysed take and one rejected recording.
struct Scenario {
    fx: Fixture,
    take: TakeId,
}

/// Builds the window of a [`Scenario`] and waits until both takes are shown.
fn scenario() -> Scenario {
    let fx = Fixture::new();
    let score = fx
        .open_with_defaults(&support::score("scale_g_major.musicxml"))
        .id;
    fx.window.add_takes_paths(&[
        support::media("scale_g_major.m4a"),
        support::media("corrupt.m4a"),
    ]);
    let session = fx.session.session.clone();
    assert!(
        support::wait_for(|| fx.window.score_page().take_rows().len() == 2),
        "two takes were not created"
    );
    let take = session
        .engine()
        .unwrap()
        .takes(&score)
        .unwrap()
        .remove(0)
        .id;
    report::finish(&session, &take);
    let rejected = tr("Recording not usable");
    assert!(
        support::run_until(ANALYSIS, || {
            fx.window
                .score_page()
                .take_rows()
                .get(1)
                .is_some_and(|r| r.text().contains(&rejected))
        }),
        "the rejected recording was not shown"
    );
    Scenario { fx, take }
}

/// The main window as a plain GTK window.
fn toplevel(fx: &Fixture) -> gtk::Window {
    fx.window.window().clone().upcast()
}

/// Shows the named page of the stack and waits until only it is mapped.
fn show_in(stack: &adw::ViewStack, name: &str) {
    stack.set_visible_child_name(name);
    let shown = support::wait_for(|| {
        // The page that was shown stays mapped while the transition runs.
        let visible = stack.visible_child();
        visible
            .as_ref()
            .is_some_and(|c| c.is_mapped() && c.width() > 0)
            && descendants(stack.upcast_ref())
                .iter()
                .filter(|w| w.parent().as_ref() == Some(stack.upcast_ref()))
                .all(|w| Some(w) == visible.as_ref() || !w.is_mapped())
    });
    assert!(shown, "view {name:?} did not show");
    support::settle();
}

/// Runs `check` on every screen of the window: the three score tabs, then the take page pushed
/// over them with its panel open and hidden.
fn each_screen(s: &Scenario, mut check: impl FnMut(&str, &gtk::Window, &gtk::Widget)) {
    let window = toplevel(&s.fx);
    let page = s.fx.window.score_page();
    for view in [
        score_views::SCORE,
        score_views::TAKES,
        score_views::OVERVIEW,
    ] {
        show_in(page.view_stack(), view);
        check(
            &format!("score page, {view}"),
            &window,
            page.page().upcast_ref(),
        );
    }
    show_in(page.view_stack(), score_views::TAKES);
    adw::prelude::ActionRowExt::activate(page.take_rows()[0].widget());
    let take_page = s.fx.window.take_page().expect("the take page is pushed");
    assert!(support::wait_for(|| take_page.page().is_mapped()));
    for open in [true, false] {
        take_page.split_view().set_show_sidebar(open);
        support::settle();
        check(
            &format!("take page, panel {}", if open { "open" } else { "hidden" }),
            &window,
            take_page.page().upcast_ref(),
        );
    }
}

/// The keyboard table, as accelerator and action.
const BINDINGS: [(&str, &str); 11] = [
    ("<Control>o", "win.open-score"),
    ("<Control><Shift>o", "win.add-takes"),
    ("<Control>comma", "win.preferences"),
    ("<Control>question", "win.shortcuts"),
    ("<Control>w", "win.close"),
    ("<Control>q", "app.quit"),
    ("F10", "win.main-menu"),
    ("<Alt>1", "win.view-1"),
    ("<Alt>2", "win.view-2"),
    ("<Alt>3", "win.view-3"),
    ("<Control>r", "take.analyse-again"),
];

/// The trigger and action name of every shortcut controlled by the widget's controllers.
fn shortcut_triggers(widget: &impl IsA<gtk::Widget>) -> Vec<(String, String)> {
    widget
        .observe_controllers()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|o| o.downcast::<gtk::ShortcutController>().ok())
        .flat_map(|c| {
            c.iter::<glib::Object>()
                .filter_map(Result::ok)
                .filter_map(|s| s.downcast::<gtk::Shortcut>().ok())
                .filter_map(|s| {
                    let trigger = s.trigger()?.to_str().to_string();
                    let action = s.action()?.downcast::<gtk::NamedAction>().ok()?;
                    Some((trigger, action.action_name().to_string()))
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Every accelerator of the keyboard table is bound to its action and to that action alone.
fn shortcuts_bound() {
    let s = scenario();
    let app = test_app();
    let win = s.fx.window.window();
    for (accel, action) in BINDINGS.iter().filter(|(_, a)| !a.starts_with("take.")) {
        assert_eq!(
            app.actions_for_accel(accel),
            [*action],
            "{accel} is not bound to {action} alone"
        );
        let name = action.split_once('.').unwrap().1;
        let found = if action.starts_with("app.") {
            app.lookup_action(name).is_some()
        } else {
            win.lookup_action(name).is_some()
        };
        assert!(found, "{action} does not exist");
    }
    // The buttons that carry the same functions run the same actions.
    assert_eq!(
        s.fx.window.score_open_button().action_name().as_deref(),
        Some("win.open-score")
    );
    assert_eq!(
        s.fx.window
            .score_page()
            .add_takes_button()
            .action_name()
            .as_deref(),
        Some("win.add-takes")
    );

    // Ctrl+R runs the take page's action wherever focus sits.
    let page = open_take(&s);
    let triggers = shortcut_triggers(page.page());
    assert!(
        triggers
            .iter()
            .any(|(t, a)| t.eq_ignore_ascii_case("<Control>r") && a == "take.analyse-again"),
        "{triggers:?}"
    );
    assert_eq!(
        page.analyse_again_button().action_name().as_deref(),
        Some("take.analyse-again")
    );
}

/// The take page of the scenario's analysed take, pushed when it is not open yet.
fn open_take(s: &Scenario) -> TakePage {
    if let Some(open) = s.fx.window.take_page() {
        return open;
    }
    let page = s.fx.window.score_page();
    show_in(page.view_stack(), score_views::TAKES);
    adw::prelude::ActionRowExt::activate(page.take_rows()[0].widget());
    let take_page = s.fx.window.take_page().expect("the take page is pushed");
    assert!(support::wait_for(|| take_page.page().is_mapped()));
    take_page
}

/// Activates a window action by its full name, such as `win.preferences`.
fn win_action(fx: &Fixture, name: &str) {
    gtk::prelude::WidgetExt::activate_action(fx.window.window(), name, None)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    support::settle();
}

/// The accelerators the shortcuts window lists.
fn accelerators_listed(window: &gtk::Window) -> Vec<String> {
    descendants(window.upcast_ref())
        .iter()
        .filter_map(|w| w.downcast_ref::<gtk::ShortcutsShortcut>())
        .filter_map(|s| s.accelerator().map(String::from))
        .collect()
}

/// The action behind each shortcut does its job.
fn actions_work() {
    let s = scenario();
    let fx = &s.fx;
    let win = fx.window.window();

    // Ctrl+O and Ctrl+Shift+O open file choosers, which cannot be driven here: the actions are
    // there and Add Takes… follows the loaded score.
    let open = win.lookup_action("open-score").unwrap();
    assert!(open.is_enabled());
    let add = win.lookup_action("add-takes").unwrap();
    assert!(add.is_enabled());

    // Ctrl+, shows Preferences.
    win_action(fx, "win.preferences");
    let dialog = win.visible_dialog().expect("Preferences opens");
    assert!(dialog.is::<adw::PreferencesDialog>());
    dialog.close();
    wait_for_no_dialog(&fx.window);

    // Ctrl+? shows every row of the keyboard table.
    win_action(fx, "win.shortcuts");
    let window = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::ShortcutsWindow>().ok())
        .next()
        .expect("the Keyboard Shortcuts window opens");
    let listed: Vec<String> = accelerators_listed(window.upcast_ref());
    for accel in BINDINGS.iter().map(|(a, _)| a).chain(&[
        "Left",
        "Right",
        "Up",
        "Down",
        "Home",
        "End",
        "Page_Up",
        "Page_Down",
        "Return",
        "Escape",
    ]) {
        assert!(
            listed.iter().any(|l| l == accel),
            "{accel} is not listed in {listed:?}"
        );
    }
    window.destroy();

    // F10 opens the main menu.
    win_action(fx, "win.main-menu");
    let opened = fx
        .window
        .menu_buttons()
        .iter()
        .any(|b| b.popover().is_some_and(|p| p.is_visible()));
    assert!(opened, "F10 opens the main menu");
    for button in fx.window.menu_buttons() {
        button.popdown();
    }
    support::settle();

    // Ctrl+W asks first when takes would be lost, Ctrl+Q likewise.
    win_action(fx, "win.close");
    let quit = wait_for_dialog(&fx.window);
    assert_eq!(quit.heading().unwrap(), tr("Quit?"));
    click(&quit, &tr("Cancel"));
    wait_for_no_dialog(&fx.window);
    test_app().activate_action("quit", None);
    let quit = wait_for_dialog(&fx.window);
    click(&quit, &tr("Cancel"));
    wait_for_no_dialog(&fx.window);
    assert!(win.is_visible());

    // Without takes Ctrl+W closes at once.
    let plain = Fixture::new();
    win_action(&plain, "win.close");
    assert!(!plain.window.window().is_visible());

    // Add Takes… follows the loaded score: an inconsistent one refuses takes.
    fx.open_replacing(&support::score("bad_measure.musicxml"));
    support::settle();
    assert!(!add.is_enabled(), "no takes for an inconsistent score");
    fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    support::settle();
    assert!(add.is_enabled());
}

/// The arrow, Home, End and Escape keys move and clear the canvas selection.
fn canvas_keys(canvas: &ScoreCanvas) {
    use gtk::gdk;
    let keys = canvas
        .observe_controllers()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .find_map(|o| o.downcast::<gtk::EventControllerKey>().ok())
        .expect("the canvas has a key controller");
    let press = |key: gdk::Key| {
        keys.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &gdk::ModifierType::empty()])
    };
    assert!(support::wait_for(|| canvas.layout().is_some()));
    assert!(press(gdk::Key::Home), "Home selects the first note");
    let first = canvas.selected_order();
    assert!(press(gdk::Key::Right));
    assert_ne!(
        canvas.selected_order(),
        first,
        "Right moves to the next note"
    );
    assert!(press(gdk::Key::Left));
    assert_eq!(canvas.selected_order(), first, "Left moves back");
    assert!(press(gdk::Key::End));
    assert!(press(gdk::Key::Escape));
    assert!(
        canvas.selected_note_id().is_none(),
        "Escape clears the selection"
    );
}

/// Alt+1 to Alt+3 switch the views of the current page, and the canvas takes keys.
fn alt_digits() {
    let s = scenario();
    let fx = &s.fx;

    let page = fx.window.score_page();
    for (action, view) in ["view-1", "view-2", "view-3", "view-1"].into_iter().zip([
        score_views::SCORE,
        score_views::TAKES,
        score_views::OVERVIEW,
        score_views::SCORE,
    ]) {
        win_action(fx, &format!("win.{action}"));
        assert_eq!(page.visible_view().as_deref(), Some(view));
    }

    // The take page is one view: the keys leave it, and the score page below, alone.
    let take_page = open_take(&s);
    let below = page.visible_view();
    for action in ["view-2", "view-3", "view-1"] {
        win_action(fx, &format!("win.{action}"));
        assert_eq!(page.visible_view(), below);
    }

    // F9 and the header toggle show and hide the side panel.
    let shown = take_page.split_view().shows_sidebar();
    take_page
        .page()
        .activate_action("take.toggle-panel", None)
        .unwrap();
    assert_eq!(take_page.split_view().shows_sidebar(), !shown);
    assert_eq!(take_page.panel_toggle().is_active(), !shown);
    take_page.panel_toggle().set_active(shown);
    assert_eq!(take_page.split_view().shows_sidebar(), shown);
    take_page.select_note(
        &fx.session
            .session
            .engine()
            .unwrap()
            .take_report(&s.take)
            .unwrap()
            .notes[0]
            .note_id,
    );
    canvas_keys(take_page.canvas());
}

/// The widgets keyboard focus visits when Tab (or Shift+Tab) is pressed repeatedly inside
/// `container`, until the chain ends or comes round. Under the test compositor the window is
/// never the active one, and a list then keeps focus on its row. The walk lets the list go, by
/// taking its rows out of the focus chain for the rest of the walk, which is where Tab leads in a
/// focused window; the rows are put back at the end.
fn focus_chain(
    container: &gtk::Widget,
    window: &gtk::Window,
    direction: gtk::DirectionType,
) -> Vec<gtk::Widget> {
    GtkWindowExt::set_focus(window, gtk::Widget::NONE);
    let mut seen: Vec<gtk::Widget> = Vec::new();
    let mut released: Vec<gtk::Widget> = Vec::new();
    for _ in 0..400 {
        if !container.child_focus(direction) {
            break;
        }
        let Some(focus) = GtkWindowExt::focus(window) else {
            break;
        };
        if !seen.contains(&focus) {
            seen.push(focus);
            continue;
        }
        let Some(list) = focus.ancestor(gtk::ListBox::static_type()) else {
            break;
        };
        let mut row = list.first_child();
        while let Some(r) = row {
            if r.can_focus() {
                r.set_can_focus(false);
                released.push(r.clone());
            }
            row = r.next_sibling();
        }
    }
    for row in released {
        row.set_can_focus(true);
    }
    seen
}

/// Widgets whose insides belong to the toolkit: they are checked as a whole.
fn composite(widget: &gtk::Widget) -> bool {
    widget.is::<adw::ViewSwitcher>()
        || widget.is::<adw::ViewSwitcherBar>()
        || widget.is::<gtk::DropDown>()
        || widget.is::<gtk::MenuButton>()
        || widget.is::<gtk::ColumnView>()
        || widget.is::<adw::SwitchRow>()
        || widget.is::<gtk::WindowControls>()
        || widget.is::<gtk::Popover>()
        || widget.is::<gtk::Scrollbar>()
}

/// Collects the widget and everything below it, except inside composite widgets.
fn walk(widget: &gtk::Widget, found: &mut Vec<gtk::Widget>) {
    found.push(widget.clone());
    if composite(widget) {
        return;
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        walk(&c, found);
        child = c.next_sibling();
    }
}

/// The widget and everything below it, except inside composite widgets.
fn tree(root: &impl IsA<gtk::Widget>) -> Vec<gtk::Widget> {
    let mut found = Vec::new();
    walk(root.upcast_ref(), &mut found);
    found
}

/// Whether the widget is a shown, sensitive control that Tab should reach.
fn is_control(widget: &gtk::Widget) -> bool {
    if !widget.is_mapped() || !widget.is_sensitive() || widget.width() == 0 || widget.height() == 0
    {
        return false;
    }
    if let Some(row) = widget.downcast_ref::<gtk::ListBoxRow>() {
        let selecting = row
            .parent()
            .and_downcast::<gtk::ListBox>()
            .is_some_and(|list| list.selection_mode() != gtk::SelectionMode::None);
        return row.is_activatable() || (row.is_selectable() && selecting);
    }
    if let Some(bar) = widget.downcast_ref::<adw::ViewSwitcherBar>() {
        return bar.reveals();
    }
    widget.is::<gtk::Button>()
        || widget.is::<gtk::CheckButton>()
        || widget.is::<gtk::Entry>()
        || widget.is::<ScoreCanvas>()
        || is_composite_control(widget)
}

/// Controls whose focusable part is a child the toolkit made.
fn is_composite_control(widget: &gtk::Widget) -> bool {
    widget.is::<gtk::MenuButton>()
        || widget.is::<gtk::DropDown>()
        || widget.is::<gtk::ColumnView>()
        || widget.is::<adw::ViewSwitcher>()
        || widget.is::<adw::ViewSwitcherBar>()
}

/// The widget's type, name and first label text, for failure messages.
fn describe(widget: &gtk::Widget) -> String {
    let text = descendants(widget)
        .iter()
        .find_map(|w| w.downcast_ref::<gtk::Label>().map(|l| l.text().to_string()))
        .unwrap_or_default();
    format!(
        "{} {:?} {:?}",
        widget.type_().name(),
        widget.widget_name(),
        text
    )
}

/// The controls below `root` that no Tab press reaches.
fn unreached(root: &gtk::Widget, visited: &[gtk::Widget]) -> Vec<String> {
    tree(root)
        .into_iter()
        .filter(is_control)
        .filter(|w| {
            let list = w.ancestor(gtk::ListBox::static_type());
            let hit = visited.contains(w)
                || (is_composite_control(w) && visited.iter().any(|v| v.is_ancestor(w)))
                // Inside a list, arrow keys move between rows once Tab has entered it.
                || list.is_some_and(|l| visited.iter().any(|v| v.is_ancestor(&l)));
            !hit
        })
        .map(|w| describe(&w))
        .collect()
}

/// Asserts that Tab and Shift+Tab inside `container` reach every control below `root`.
fn assert_reachable(
    screen: &str,
    root: &gtk::Widget,
    container: &gtk::Widget,
    window: &gtk::Window,
) {
    for direction in [
        gtk::DirectionType::TabForward,
        gtk::DirectionType::TabBackward,
    ] {
        let visited = focus_chain(container, window, direction);
        assert!(
            !visited.is_empty(),
            "{screen}: {direction:?} reaches nothing"
        );
        let missed = unreached(root, &visited);
        assert!(
            missed.is_empty(),
            "{screen}: {direction:?} does not reach {missed:?}; it visits {:?}",
            visited.iter().map(describe).collect::<Vec<_>>()
        );
    }
    GtkWindowExt::set_focus(window, gtk::Widget::NONE);
}

/// Tab and Shift+Tab reach every control of every screen.
fn tab_reaches_controls() {
    let s = scenario();
    // Focus moves inside a page; each page is walked on its own.
    each_screen(&s, |screen, window, page| {
        assert_reachable(screen, page, page, window);
    });
}

/// Tab reaches the Open Score button of the empty state.
fn empty_state_reachable() {
    let fx = Fixture::new();
    assert!(fx.window.shows_empty_state());
    let window = toplevel(&fx);
    assert_reachable(
        "empty state",
        window.upcast_ref(),
        window.upcast_ref(),
        &window,
    );
    let visited = focus_chain(window.upcast_ref(), &window, gtk::DirectionType::TabForward);
    assert!(visited.contains(fx.window.empty_open_button().upcast_ref()));
}

/// The rating prompt is reachable with Tab and every control in it has a name.
fn rating_prompt() {
    let ts = TestSession::new();
    ts.session.set_ear_training(true).unwrap();
    let score = report::import(&ts.session, "scale_g_major.musicxml");
    let take = report::add_take(&ts.session, &score, support::media("scale_g_major.m4a"));
    report::finish(&ts.session, &take);
    let (page, window) = report::open(&ts, &score, &take);
    support::settle();
    page.refresh();
    assert_eq!(page.content(), crate::ui::take_page::Content::Prompt);
    assert!(support::wait_for(|| page.page().is_mapped()));
    assert_reachable(
        "rating prompt",
        window.upcast_ref(),
        window.upcast_ref(),
        &window,
    );
    let missing = nameless(window.upcast_ref());
    assert!(missing.is_empty(), "rating prompt: {missing:?}");
}

/// Asserts the dialog's default and cancel responses, and that neither is destructive.
fn assert_responses(dialog: &adw::AlertDialog, default: &str, cancel: &str) {
    assert_eq!(dialog.default_response().as_deref(), Some(default));
    assert_eq!(dialog.close_response(), cancel);
    for id in [default, cancel] {
        assert!(dialog.has_response(id), "no response {id:?}");
        assert!(dialog.is_response_enabled(id));
    }
    assert_ne!(
        dialog.response_appearance(cancel),
        adw::ResponseAppearance::Destructive
    );
    assert_ne!(
        dialog.response_appearance(default),
        adw::ResponseAppearance::Destructive
    );
}

/// Escape closes a dialog with its cancel response; `dialog.close()` is what Escape runs.
fn escape(fx: &Fixture, dialog: &adw::AlertDialog) {
    dialog.close();
    wait_for_no_dialog(&fx.window);
}

/// Asserts that Tab and Shift+Tab reach every response button of the dialog.
fn dialog_reachable(fx: &Fixture, dialog: &adw::AlertDialog, buttons: usize) {
    let window = toplevel(fx);
    let shown = || -> Vec<gtk::Widget> {
        descendants(dialog.upcast_ref())
            .into_iter()
            .filter(|w| w.is::<gtk::Button>() && w.is_mapped())
            .collect()
    };
    assert!(
        support::wait_for(|| shown().len() >= buttons),
        "the response buttons are shown"
    );
    for direction in [
        gtk::DirectionType::TabForward,
        gtk::DirectionType::TabBackward,
    ] {
        let chain = focus_chain(dialog.upcast_ref(), &window, direction);
        for button in shown() {
            assert!(
                chain.contains(&button),
                "{direction:?} does not reach {} in the dialog; it visits {:?}",
                describe(&button),
                chain.iter().map(describe).collect::<Vec<_>>()
            );
        }
    }
    GtkWindowExt::set_focus(&window, gtk::Widget::NONE);
}

/// Every dialog has a default and a cancel response, and Escape cancels it.
fn dialog_responses() {
    let s = scenario();
    let fx = &s.fx;
    let before = fx.scores().len();

    // Score Origin.
    fx.window
        .open_score_path(support::score("other_piece.musicxml"));
    let origin = wait_for_dialog(&fx.window);
    assert_responses(&origin, "import", "cancel");
    dialog_reachable(fx, &origin, 2);
    assert!(
        check_buttons(&origin.extra_child().unwrap())
            .iter()
            .all(|b| b.label().is_some_and(|l| !l.is_empty()))
    );
    escape(fx, &origin);
    fx.finish();
    assert_eq!(fx.scores().len(), before, "Escape adds nothing");

    // Choose Part.
    fx.window
        .open_score_path(support::score("ambiguous_parts.musicxml"));
    click(&wait_for_dialog(&fx.window), &tr("Import"));
    let part = wait_for_dialog(&fx.window);
    assert_eq!(part.heading().unwrap(), tr("Which part should be used?"));
    assert_responses(&part, "import", "cancel");
    dialog_reachable(fx, &part, 2);
    escape(fx, &part);
    fx.finish();
    assert_eq!(fx.scores().len(), before, "Escape adds nothing");
    let built = PartDialog::new(&[]);
    assert_responses(&built.dialog, "import", "cancel");

    // Change Review Status.
    adw::prelude::ActionRowExt::activate(fx.window.score_page().review_row());
    let review = wait_for_dialog(&fx.window);
    assert_eq!(review.heading().unwrap(), tr("Change Review Status"));
    assert_responses(&review, "apply", "cancel");
    dialog_reachable(fx, &review, 2);
    escape(fx, &review);
    let built = ReviewDialog::new(hindsight_core::ReviewStatus::Unreviewed);
    assert_responses(&built.dialog, "apply", "cancel");

    // Quit?
    fx.window.window().close();
    let quit = wait_for_dialog(&fx.window);
    assert_eq!(quit.heading().unwrap(), tr("Quit?"));
    assert_responses(&quit, "cancel", "cancel");
    dialog_reachable(fx, &quit, 2);
    escape(fx, &quit);
    assert!(fx.window.window().is_visible(), "Escape keeps the window");
    let loss =
        hindsight_app::present::loss::loss_summary(Some(&fx.session.session.engine().unwrap()), 0)
            .unwrap();
    assert_responses(&QuitDialog::new(&loss).dialog, "cancel", "cancel");

    // Errors.
    dialogs::show_error(
        fx.window.window(),
        &tr("Error"),
        &tr("Something went wrong."),
    );
    let error = wait_for_dialog(&fx.window);
    assert_responses(&error, "close", "close");
    dialog_reachable(fx, &error, 1);
    escape(fx, &error);

    // Preferences: Escape closes it, and Tab reaches the switch.
    win_action(fx, "win.preferences");
    let preferences = fx.window.window().visible_dialog().expect("Preferences");
    assert!(preferences.is::<adw::PreferencesDialog>());
    assert!(preferences.can_close());
    // The dialog keeps its own focus under the test compositor: the switch must be a focus target.
    let switch = crate::report::find_named(
        preferences.upcast_ref(),
        crate::ui::preferences::names::EAR_TRAINING,
    )
    .expect("the ear training switch");
    assert!(
        support::wait_for(|| switch.is_mapped()),
        "Preferences shows"
    );
    let inner = descendants(&switch)
        .into_iter()
        .find(|w| w.is::<gtk::Switch>())
        .expect("a switch in the row");
    assert!(inner.is_mapped() && inner.is_sensitive() && inner.is_focusable());
    let missing = nameless(preferences.upcast_ref());
    assert!(missing.is_empty(), "Preferences: {missing:?}");
    preferences.close();
    wait_for_no_dialog(&fx.window);
}

/// Whether the widget has an accessible label set by property.
fn has_label_property(widget: &impl IsA<gtk::Accessible>) -> bool {
    gtk::test_accessible_has_property(widget, gtk::AccessibleProperty::Label)
}

/// Some label below `widget` that shows text, which is what names a button or row.
fn shows_text(widget: &gtk::Widget) -> bool {
    descendants(widget).iter().any(|w| {
        w.downcast_ref::<gtk::Label>()
            .is_some_and(|l| !l.text().is_empty())
    })
}

/// Whether every page of the stack, if there is one, has a title.
fn page_titles_ok(stack: Option<adw::ViewStack>) -> bool {
    stack.is_none_or(|stack| {
        stack
            .pages()
            .iter::<glib::Object>()
            .filter_map(Result::ok)
            .filter_map(|p| p.downcast::<adw::ViewStackPage>().ok())
            .all(|p| p.title().is_some_and(|t| !t.is_empty()))
    })
}

/// Why the widget has no name for a screen reader, or `None` when it has one.
fn lacks_name(widget: &gtk::Widget) -> Option<&'static str> {
    // Static properties of state widgets must hold while the widget is hidden too.
    if let Some(bar) = widget.downcast_ref::<gtk::ProgressBar>() {
        let named = has_label_property(bar) || bar.text().is_some_and(|t| !t.is_empty());
        return (!named).then_some("progress bar without a label");
    }
    if let Some(spinner) = widget.downcast_ref::<gtk::Spinner>() {
        return (!has_label_property(spinner)).then_some("spinner without a label");
    }
    if !widget.is_mapped() {
        return None;
    }
    if let Some(banner) = widget.downcast_ref::<adw::Banner>() {
        return (banner.is_revealed() && banner.title().is_empty())
            .then_some("banner without a title");
    }
    if let Some(canvas) = widget.downcast_ref::<ScoreCanvas>() {
        if !has_label_property(canvas) {
            return Some("canvas without a label");
        }
        return matches!(
            canvas.accessible_role(),
            gtk::AccessibleRole::Generic | gtk::AccessibleRole::None | gtk::AccessibleRole::Widget
        )
        .then_some("canvas without a role");
    }
    if let Some(switcher) = widget.downcast_ref::<adw::ViewSwitcher>() {
        return (!page_titles_ok(switcher.stack())).then_some("view switcher page without a title");
    }
    if let Some(bar) = widget.downcast_ref::<adw::ViewSwitcherBar>() {
        return (bar.reveals() && !page_titles_ok(bar.stack()))
            .then_some("view switcher page without a title");
    }
    if let Some(table) = widget.downcast_ref::<gtk::ColumnView>() {
        if !has_label_property(table) {
            return Some("table without a label");
        }
        let titled = table
            .columns()
            .iter::<glib::Object>()
            .filter_map(Result::ok)
            .filter_map(|c| c.downcast::<gtk::ColumnViewColumn>().ok())
            .all(|c| c.title().is_some_and(|t| !t.is_empty()));
        return (!titled).then_some("table column without a title");
    }
    if let Some(row) = widget.downcast_ref::<adw::PreferencesRow>() {
        return row.title().is_empty().then_some("row without a title");
    }
    if let Some(row) = widget.downcast_ref::<gtk::ListBoxRow>() {
        let named = has_label_property(row) || shows_text(widget);
        return (!named).then_some("list row without text");
    }
    if let Some(drop_down) = widget.downcast_ref::<gtk::DropDown>() {
        return (!has_label_property(drop_down)).then_some("drop-down without a label");
    }
    if let Some(menu) = widget.downcast_ref::<gtk::MenuButton>() {
        let named = has_label_property(menu)
            || menu.label().is_some_and(|l| !l.is_empty())
            || shows_text(widget);
        return (!named).then_some("menu button without a label");
    }
    if let Some(button) = widget.downcast_ref::<gtk::Button>() {
        let named = has_label_property(button)
            || button.label().is_some_and(|l| !l.is_empty())
            || shows_text(widget);
        return (!named).then_some("button without a label");
    }
    if let Some(check) = widget.downcast_ref::<gtk::CheckButton>() {
        let named = has_label_property(check)
            || check.label().is_some_and(|l| !l.is_empty())
            || shows_text(widget);
        return (!named).then_some("check button without a label");
    }
    if widget.is::<gtk::Switch>() || widget.is::<gtk::Entry>() {
        return (!has_label_property(widget)).then_some("input without a label");
    }
    None
}

/// Every widget below `root` that lacks a name, as a description.
fn nameless(root: &gtk::Widget) -> Vec<String> {
    tree(root)
        .into_iter()
        .filter_map(|w| lacks_name(&w).map(|why| format!("{why}: {}", describe(&w))))
        .collect()
}

/// Controls and states expose names and roles to assistive technology on every screen.
fn names_and_roles() {
    let s = scenario();
    let fx = &s.fx;
    each_screen(&s, |screen, window, _| {
        let missing = nameless(window.upcast_ref());
        assert!(missing.is_empty(), "{screen}: {missing:?}");
    });

    // The canvas is one labelled image, and each tile of the panel is a labelled group.
    let take_page = open_take(&s);
    let canvas = take_page.canvas();
    assert!(has_label_property(canvas));
    assert!(gtk::test_accessible_has_role(
        canvas,
        gtk::AccessibleRole::Img
    ));
    for tile in [
        panel_names::TILE_PITCH,
        panel_names::TILE_TEMPO,
        panel_names::TILE_ACCURACY,
    ] {
        let widget = report::find_named(take_page.panel().widget().upcast_ref(), tile)
            .unwrap_or_else(|| panic!("{tile}"));
        assert!(has_label_property(&widget), "{tile} has no label");
    }

    // Banners and issue rows of an inconsistent score.
    fx.open_replacing(&support::score("bad_measure.musicxml"));
    assert!(support::wait_for(|| fx
        .window
        .score_page()
        .consistency_banner()
        .is_revealed()));
    let window = toplevel(fx);
    let missing = nameless(window.upcast_ref());
    assert!(missing.is_empty(), "inconsistent score: {missing:?}");
}
