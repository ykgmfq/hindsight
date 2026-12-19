//! The full-screen score: when the action is allowed, entering and leaving, the status line, the
//! page turns, the actions that stop, the place kept both ways, the idle hold. The window tests
//! drive the `win.fullscreen-score` action, key events and clicks in each zone. They assert the
//! window's own fullscreen request, which the headless compositor may or may not confirm.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk4 as gtk;
use gtk4::{gdk, gio};
use hindsight_core::ReviewStatus;
use libadwaita as adw;
use libadwaita::prelude::*;

use hindsight_app::present::pages::{SystemSpan, page_of_measure, paginate};

use crate::i18n::tr;
use crate::import::{Fixture, click, wait_for_dialog, wait_for_no_dialog};
use crate::support;
use crate::ui::fullscreen_score::{FullscreenScore, PREVIOUS_ZONE_FRACTION};
use crate::ui::score_canvas::ScoreCanvas;
use crate::ui::score_page::views;
use crate::ui::score_words::review_status_words;
use crate::ui::window::{actions, pages};
use crate::{Test, test_app};

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "fullscreen::the_action_is_enabled_only_on_the_score_view_of_a_loaded_score",
            action_states,
        ),
        Test::new(
            "fullscreen::f11_button_and_escape_enter_and_leave",
            enter_and_leave,
        ),
        Test::new(
            "fullscreen::the_window_manager_ending_fullscreen_ends_the_mode",
            window_manager_exit,
        ),
        Test::new(
            "fullscreen::the_status_line_shows_the_title_and_each_review_status",
            status_line,
        ),
        Test::new("fullscreen::each_page_key_turns_the_page", page_keys),
        Test::new("fullscreen::each_click_zone_turns_the_page", click_zones),
        Test::new(
            "fullscreen::other_actions_stop_and_come_back",
            actions_in_the_mode,
        ),
        Test::new(
            "fullscreen::the_place_goes_in_and_comes_back_out",
            place_in_and_out,
        ),
        Test::new(
            "fullscreen::a_new_text_scale_keeps_the_anchors_page",
            recut_keeps_the_place,
        ),
        Test::new(
            "fullscreen::score_view_input_does_nothing_in_the_mode",
            score_view_is_inert,
        ),
        Test::new(
            "fullscreen::the_screen_is_held_awake_and_pages_are_announced",
            idle_hold_and_announcements,
        ),
        Test::new(
            "fullscreen::the_mode_survives_refreshes_and_ends_with_the_score",
            refresh_and_replace,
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

/// A window over the multi-system score fixture, the Score view shown and laid out.
fn open() -> Fixture {
    let fx = Fixture::new();
    fx.open_with_defaults(&support::score("suite_prelude.musicxml"));
    let canvas = fx.window.score_page().canvas().clone();
    assert!(
        support::wait_for(|| canvas.is_mapped() && canvas.layout().is_some()),
        "the Score view did not lay out"
    );
    support::settle();
    fx
}

/// A `win` action.
fn action(fx: &Fixture, name: &str) -> gio::Action {
    fx.window
        .window()
        .lookup_action(name)
        .unwrap_or_else(|| panic!("no action {name}"))
}

/// Whether the `win` action `name` is enabled.
fn enabled(fx: &Fixture, name: &str) -> bool {
    action(fx, name).is_enabled()
}

/// Activates `win.fullscreen-score` as F11 or the button do.
fn toggle(fx: &Fixture) {
    gtk::prelude::WidgetExt::activate_action(fx.window.window(), "win.fullscreen-score", None)
        .expect("the action exists");
}

/// Enters the mode through the action and waits until the page has its pages.
fn enter(fx: &Fixture) -> FullscreenScore {
    toggle(fx);
    assert!(fx.window.is_fullscreen_score(), "the mode did not start");
    let fs = fx.window.fullscreen_score().clone();
    let canvas = fs.canvas().clone();
    assert!(
        support::wait_for(|| fs.widget().is_mapped()
            && canvas.height() > 0
            && canvas.page_count() > 0),
        "the full-screen page did not lay out"
    );
    support::settle();
    fs
}

/// The page's own controller of type `T`.
fn controller<T: IsA<gtk::EventController> + IsA<gtk::glib::Object>>(fs: &FullscreenScore) -> T {
    fs.widget()
        .observe_controllers()
        .iter::<gtk::glib::Object>()
        .filter_map(Result::ok)
        .find_map(|o| o.downcast::<T>().ok())
        .expect("controller installed")
}

/// Sends a key press with modifiers to the page; true when it was handled.
fn key_with(fs: &FullscreenScore, key: gdk::Key, state: gdk::ModifierType) -> bool {
    let keys: gtk::EventControllerKey = controller(fs);
    keys.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &state])
}

/// Sends a key press without modifiers.
fn key(fs: &FullscreenScore, key: gdk::Key) -> bool {
    key_with(fs, key, gdk::ModifierType::empty())
}

/// Sends a primary-button click at `fraction` of the page's width.
fn click_at(fs: &FullscreenScore, fraction: f64) {
    let gesture: gtk::GestureClick = controller(fs);
    let x = f64::from(fs.widget().width()) * fraction;
    gesture.emit_by_name::<()>("pressed", &[&1i32, &x, &10.0f64]);
}

/// The spans of a canvas's layout.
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

/// The text of "Page n of m" for the zero-based page.
fn page_text(index: usize, count: usize) -> String {
    format!("Page {} of {count}", index + 1)
}

/// A page count of at least three, with the text scale up so the fixture needs the pages.
fn many_pages(fs: &FullscreenScore) -> usize {
    let count = fs.canvas().page_count();
    assert!(count >= 3, "the fixture needs three pages, has {count}");
    count
}

/// The action follows the contract's four conditions, and the header button the Score view.
fn action_states() {
    let fx = Fixture::new();
    assert!(!enabled(&fx, actions::FULLSCREEN_SCORE), "no score loaded");
    toggle(&fx);
    assert!(
        !fx.window.is_fullscreen_score(),
        "F11 does nothing without a score"
    );

    fx.open_with_defaults(&support::score("suite_prelude.musicxml"));
    assert!(support::wait_for(|| fx
        .window
        .score_page()
        .canvas()
        .is_mapped()));
    let page = fx.window.score_page();
    assert_eq!(page.visible_view().as_deref(), Some(views::SCORE));
    assert!(
        enabled(&fx, actions::FULLSCREEN_SCORE),
        "the Score view of a loaded score"
    );
    assert!(page.full_screen_button().is_visible());
    assert!(page.full_screen_button().is_sensitive());
    assert_eq!(
        test_app().accels_for_action("win.fullscreen-score"),
        ["F11"],
        "F11 is the shortcut"
    );

    for view in [views::TAKES, views::OVERVIEW] {
        page.show_view(view);
        support::settle();
        assert!(!enabled(&fx, actions::FULLSCREEN_SCORE), "view {view}");
        assert!(
            !page.full_screen_button().is_visible(),
            "the button is for the Score view"
        );
        toggle(&fx);
        assert!(
            !fx.window.is_fullscreen_score(),
            "F11 does nothing on {view}"
        );
    }
    page.show_view(views::SCORE);
    support::settle();
    assert!(enabled(&fx, actions::FULLSCREEN_SCORE));

    // A take page over the Score page.
    fx.window
        .add_takes_paths(&[support::media("scale_g_major.m4a")]);
    assert!(
        support::wait_for(|| page.take_rows().len() == 1),
        "no take row"
    );
    page.show_view(views::TAKES);
    support::settle();
    adw::prelude::ActionRowExt::activate(page.take_rows()[0].widget());
    let take_page = fx.window.take_page().expect("the take page is pushed");
    assert!(support::wait_for(|| take_page.page().is_mapped()));
    assert!(
        !enabled(&fx, actions::FULLSCREEN_SCORE),
        "a take page is open"
    );
    toggle(&fx);
    assert!(!fx.window.is_fullscreen_score());
    fx.window.nav_view().pop();
    support::settle();
    page.show_view(views::SCORE);
    support::settle();
    assert!(
        enabled(&fx, actions::FULLSCREEN_SCORE),
        "back on the Score view"
    );

    // An import that is still running.
    fx.window
        .open_score_path(support::score("other_piece.musicxml"));
    assert!(fx.window.import_running());
    assert!(
        !enabled(&fx, actions::FULLSCREEN_SCORE),
        "an import is running"
    );
    click(&wait_for_dialog(&fx.window), &tr("Cancel"));
    fx.finish();
    assert!(
        enabled(&fx, actions::FULLSCREEN_SCORE),
        "the import is over"
    );
}

/// F11 (the action), the header button and Escape.
fn enter_and_leave() {
    let _scale = TextScale::set(2.0);
    let fx = open();
    let stack = fx.window.root_stack().clone();

    let fs = enter(&fx);
    assert_eq!(
        stack.visible_child_name().as_deref(),
        Some(pages::FULLSCREEN)
    );
    assert!(
        fx.window.is_fullscreen_requested(),
        "the window asked for fullscreen"
    );
    assert!(enabled(&fx, actions::FULLSCREEN_SCORE), "the way out stays");
    assert!(fs.canvas().is_paged());
    assert_eq!(
        gtk::prelude::GtkWindowExt::focus(fx.window.window()).as_ref(),
        Some(fs.widget().upcast_ref::<gtk::Widget>()),
        "the page has the focus"
    );

    toggle(&fx);
    assert!(!fx.window.is_fullscreen_score(), "the action leaves");
    assert_eq!(stack.visible_child_name().as_deref(), Some(pages::SCORES));
    assert!(
        !fx.window.is_fullscreen_requested(),
        "the window is as it was"
    );

    fx.window.score_page().full_screen_button().emit_clicked();
    assert!(fx.window.is_fullscreen_score(), "the button enters");
    let fs = enter_wait(&fx);
    assert!(key(&fs, gdk::Key::Escape), "Escape is the page's");
    assert!(!fx.window.is_fullscreen_score(), "Escape leaves");
    assert_eq!(stack.visible_child_name().as_deref(), Some(pages::SCORES));
    assert!(!fx.window.is_fullscreen_requested());

    // Again, to show a second entry starts clean.
    let fs = enter(&fx);
    assert_eq!(fs.canvas().current_page(), 0);
    toggle(&fx);
}

/// Waits for the page to lay out when the mode was started by something other than [`enter`].
fn enter_wait(fx: &Fixture) -> FullscreenScore {
    let fs = fx.window.fullscreen_score().clone();
    let canvas = fs.canvas().clone();
    assert!(
        support::wait_for(|| fs.widget().is_mapped() && canvas.page_count() > 0),
        "the full-screen page did not lay out"
    );
    support::settle();
    fs
}

/// Ending fullscreen from outside ends the mode, once the window has been fullscreen.
fn window_manager_exit() {
    let fx = open();
    let _fs = enter(&fx);
    // The headless compositor may never confirm the request; the mode is only ended by a
    // fullscreen that was seen first, so there is nothing to end without the confirmation.
    if !support::wait_for(|| fx.window.window().is_fullscreen()) {
        assert!(
            fx.window.is_fullscreen_score(),
            "an unconfirmed request leaves the mode on"
        );
        toggle(&fx);
        return;
    }
    fx.window.window().unfullscreen();
    assert!(
        support::wait_for(|| !fx.window.is_fullscreen_score()),
        "the window manager ending fullscreen did not end the mode"
    );
    assert_eq!(
        fx.window.root_stack().visible_child_name().as_deref(),
        Some(pages::SCORES)
    );
}

/// The status line reads the title, the review status in words and "Page n of m".
fn status_line() {
    let _scale = TextScale::set(2.0);
    let fx = open();
    let score = fx.session.session.loaded().unwrap();
    for status in [
        ReviewStatus::Unreviewed,
        ReviewStatus::Checked,
        ReviewStatus::Corrected,
    ] {
        fx.session
            .session
            .set_review_status(&score.id, status)
            .expect("the review status changes");
        let fs = enter(&fx);
        assert_eq!(fs.title_text(), score.title);
        assert_eq!(fs.review_text(), review_status_words(status));
        let count = fs.canvas().page_count();
        assert_eq!(fs.page_text(), page_text(0, count));
        assert!(
            fs.status_text().contains(&review_status_words(status)),
            "{}",
            fs.status_text()
        );
        toggle(&fx);
        assert!(!fx.window.is_fullscreen_score());
    }
    assert_eq!(
        review_status_words(ReviewStatus::Unreviewed),
        tr("Unreviewed")
    );
}

/// → Page Down Space, ← Page Up, Home and End, and no turn past either end.
fn page_keys() {
    let _scale = TextScale::set(2.0);
    let fx = open();
    let fs = enter(&fx);
    let count = many_pages(&fs);
    let at = |page: usize| {
        assert_eq!(fs.canvas().current_page(), page);
        // The count is read now: a late change of the system text scale cuts the pages again.
        assert_eq!(fs.page_text(), page_text(page, fs.canvas().page_count()));
    };
    at(0);

    assert!(
        key(&fs, gdk::Key::Left),
        "the key is the page's even at the first page"
    );
    at(0);
    assert!(key(&fs, gdk::Key::Page_Up));
    at(0);

    assert!(key(&fs, gdk::Key::Right));
    at(1);
    assert!(key(&fs, gdk::Key::Page_Down));
    at(2);
    assert!(key(&fs, gdk::Key::space));
    let third = 3.min(count - 1);
    at(third);
    assert!(key(&fs, gdk::Key::Left));
    at(third - 1);
    assert!(key(&fs, gdk::Key::Page_Up));
    at(third - 2);

    assert!(key(&fs, gdk::Key::End));
    at(count - 1);
    assert!(key(&fs, gdk::Key::Right));
    assert!(key(&fs, gdk::Key::Page_Down));
    assert!(key(&fs, gdk::Key::space));
    at(count - 1);
    assert!(key(&fs, gdk::Key::Home));
    at(0);

    // The keypad twins and the keys with a command modifier.
    assert!(key(&fs, gdk::Key::KP_Right));
    at(1);
    assert!(key(&fs, gdk::Key::KP_Left));
    at(0);
    for modifier in [
        gdk::ModifierType::CONTROL_MASK,
        gdk::ModifierType::ALT_MASK,
        gdk::ModifierType::SUPER_MASK,
    ] {
        assert!(
            !key_with(&fs, gdk::Key::Right, modifier),
            "{modifier:?} is the window's"
        );
        at(0);
    }
    assert!(!key(&fs, gdk::Key::a), "other keys are not handled");

    // Nothing else turns a page.
    support::run_until(Duration::from_millis(600), || false);
    at(0);
}

/// A click or tap in the left 30 % turns back, anywhere else forward.
fn click_zones() {
    let _scale = TextScale::set(2.0);
    let fx = open();
    let fs = enter(&fx);
    let count = many_pages(&fs);
    assert_eq!(PREVIOUS_ZONE_FRACTION, 0.3);

    click_at(&fs, 0.1);
    assert_eq!(
        fs.canvas().current_page(),
        0,
        "back at the first page does nothing"
    );
    click_at(&fs, 0.5);
    assert_eq!(fs.canvas().current_page(), 1);
    click_at(&fs, 0.95);
    assert_eq!(fs.canvas().current_page(), 2);
    click_at(&fs, 0.31);
    let third = 3.min(count - 1);
    assert_eq!(
        fs.canvas().current_page(),
        third,
        "just outside the zone is forward"
    );
    click_at(&fs, 0.29);
    assert_eq!(
        fs.canvas().current_page(),
        third - 1,
        "just inside the zone is back"
    );
    click_at(&fs, 0.0);
    assert_eq!(fs.canvas().current_page(), third - 2);

    fs.canvas().turn(crate::ui::score_canvas::Turn::Last);
    click_at(&fs, 0.7);
    assert_eq!(
        fs.canvas().current_page(),
        count - 1,
        "forward at the last page does nothing"
    );
}

/// The window's other actions stop while the mode is on and come back after it.
fn actions_in_the_mode() {
    let fx = open();
    let stopped = [
        actions::OPEN_SCORE,
        actions::ADD_TAKES,
        actions::PREFERENCES,
        actions::SHORTCUTS,
        actions::ABOUT,
        actions::MAIN_MENU,
        actions::VIEW[0],
        actions::VIEW[1],
        actions::VIEW[2],
    ];
    for name in &stopped {
        if *name != actions::ADD_TAKES {
            assert!(enabled(&fx, name), "{name} works before the mode");
        }
    }
    let adds_takes = fx.window.score_page().accepts_takes();
    assert_eq!(enabled(&fx, actions::ADD_TAKES), adds_takes);

    let _fs = enter(&fx);
    for name in stopped {
        assert!(!enabled(&fx, name), "{name} stops in the mode");
    }
    for name in [actions::CLOSE, actions::FULLSCREEN_SCORE] {
        assert!(enabled(&fx, name), "{name} stays");
    }
    let quit = test_app().lookup_action("quit").expect("the quit action");
    assert!(quit.is_enabled(), "Quit stays");

    gtk::prelude::WidgetExt::activate_action(fx.window.window(), "win.open-score", None)
        .expect("the action exists");
    gtk::prelude::WidgetExt::activate_action(fx.window.window(), "win.shortcuts", None)
        .expect("the action exists");
    support::settle();
    assert!(
        fx.window.window().visible_dialog().is_none(),
        "nothing opens"
    );
    assert!(!fx.window.import_running());

    toggle(&fx);
    for name in stopped {
        if name == actions::ADD_TAKES {
            assert_eq!(
                enabled(&fx, name),
                adds_takes,
                "Add Takes follows the score again"
            );
        } else {
            assert!(enabled(&fx, name), "{name} comes back");
        }
    }
    assert!(enabled(&fx, actions::FULLSCREEN_SCORE));
}

/// The page that holds the Score view's first visible measure opens, and leaving scrolls the
/// Score view to the system that holds the anchor.
fn place_in_and_out() {
    let fx = open();
    let page = fx.window.score_page().clone();
    let score = page.canvas().layout().unwrap();
    assert!(
        score.systems.len() >= 5,
        "the fixture needs several systems"
    );
    // The notation scrolls in its card or the page scrolls past it, once both have settled.
    let card = page.canvas().vadjustment().unwrap();
    let outer = page.score_scroller().vadjustment();
    assert!(
        support::wait_for(
            || card.upper() - card.page_size() > 1.0 || outer.upper() - outer.page_size() > 1.0
        ),
        "nothing of the Score view can scroll"
    );
    support::settle();

    // From the top.
    let fs = enter(&fx);
    assert_eq!(fs.anchor_measure(), 0);
    assert_eq!(fs.canvas().current_page(), 0);
    toggle(&fx);
    support::settle();
    assert_eq!(page.first_visible_measure(), 0);

    // From a later system.
    let start = score.systems[3].measures.start;
    // The Score view may still be taking its final size, which moves what it can scroll to.
    assert!(
        support::wait_for(|| {
            page.scroll_to_measure(start);
            page.first_visible_measure() == start
        }),
        "scrolling and reading do not agree: {} for {start}",
        page.first_visible_measure()
    );
    support::settle();
    assert_eq!(
        page.first_visible_measure(),
        start,
        "scrolling and reading agree"
    );
    let fs = enter(&fx);
    assert_eq!(
        fs.anchor_measure(),
        start,
        "the page opens on the measure at the top"
    );
    let cut = spans(fs.canvas());
    let pages_now = paginate(&cut, fs.canvas().height() as f32);
    assert_eq!(
        fs.canvas().current_page(),
        page_of_measure(&pages_now, &cut, start),
        "the page that holds the measure"
    );

    // Read on, and leave: the Score view is where the player stopped.
    assert!(key(&fs, gdk::Key::Right));
    let anchor = fs.anchor_measure();
    assert_ne!(anchor, start, "a turn moves the anchor");
    toggle(&fx);
    assert!(support::wait_for(|| fx
        .window
        .root_stack()
        .visible_child_name()
        .as_deref()
        == Some(pages::SCORES)));
    support::settle();
    let systems = &page.canvas().layout().unwrap().systems;
    let system = systems
        .iter()
        .rposition(|s| s.measures.start <= anchor)
        .unwrap();
    let card = page.canvas().vadjustment().expect("the canvas scrolls");
    let at_end = card.value() >= card.upper() - card.page_size() - 1.0;
    let shown = page.first_visible_measure();
    if at_end {
        assert!(
            shown <= systems[system].measures.start,
            "the end of the range shows it"
        );
    } else {
        assert_eq!(
            shown, systems[system].measures.start,
            "the system of measure {anchor}"
        );
    }
}

/// A new text scale cuts the pages again and the page that holds the anchor stays shown.
fn recut_keeps_the_place() {
    let scale = TextScale::set(1.5);
    let fx = open();
    let fs = enter(&fx);
    assert!(fs.canvas().page_count() >= 2);
    assert!(key(&fs, gdk::Key::Right));
    let anchor = fs.anchor_measure();
    let layouts = fs.canvas().layout_count();

    scale.change(2.5);
    assert!(
        support::wait_for(|| fs.canvas().layout_count() > layouts),
        "the text scale did not lay out again"
    );
    support::settle();
    let cut = spans(fs.canvas());
    let pages_now = paginate(&cut, fs.canvas().height() as f32);
    assert_eq!(
        fs.anchor_measure(),
        anchor,
        "a re-cut never moves the anchor"
    );
    assert_eq!(
        fs.canvas().current_page(),
        page_of_measure(&pages_now, &cut, anchor),
        "the page that holds the anchor"
    );
    assert_eq!(fs.canvas().page_count(), pages_now.len());
    assert_eq!(
        fs.page_text(),
        page_text(fs.canvas().current_page(), pages_now.len())
    );
    toggle(&fx);
}

/// A note, a mark or a key of the Score view does nothing in the mode.
fn score_view_is_inert() {
    let _scale = TextScale::set(2.0);
    let fx = open();
    let fs = enter(&fx);
    let score = fx.window.score_page().canvas().clone();
    let count = many_pages(&fs);

    assert!(!fs.canvas().is_focusable());
    assert_eq!(
        gtk::prelude::GtkWindowExt::focus(fx.window.window()).as_ref(),
        Some(fs.widget().upcast_ref::<gtk::Widget>()),
        "the page has the focus"
    );
    for k in [gdk::Key::Down, gdk::Key::Up, gdk::Key::Return] {
        assert!(!key(&fs, k), "{k:?} is not a page key");
    }
    assert!(key(&fs, gdk::Key::Right));
    assert_eq!(
        score.selected_order(),
        None,
        "the Score view selected nothing"
    );
    assert_eq!(fs.canvas().selected_order(), None);
    assert!(fs.canvas().current_page() < count);
    assert!(fx.window.take_page().is_none());
    toggle(&fx);
}

/// The screen is kept awake while reading, and each page is announced.
fn idle_hold_and_announcements() {
    let _scale = TextScale::set(2.0);
    let fx = open();
    assert!(!fx.window.idle_hold());
    let fs = enter(&fx);
    assert!(fx.window.idle_hold(), "reading holds the screen");
    let count = many_pages(&fs);
    assert!(
        support::wait_for(|| fs.announcements().last().is_some()),
        "the entry was not announced"
    );
    assert_eq!(fs.announcements().last().unwrap(), &page_text(0, count));

    assert!(key(&fs, gdk::Key::Right));
    assert_eq!(fs.announcements().last().unwrap(), &page_text(1, count));
    let heard = fs.announcements().len();
    assert!(key(&fs, gdk::Key::Home));
    assert_eq!(fs.announcements().len(), heard + 1);
    assert!(key(&fs, gdk::Key::Home));
    assert_eq!(
        fs.announcements().len(),
        heard + 1,
        "no turn, no announcement"
    );

    toggle(&fx);
    assert!(
        !fx.window.idle_hold(),
        "leaving lets the screen blank again"
    );
}

/// Refreshes leave the page alone; a replaced score ends the mode.
fn refresh_and_replace() {
    let fx = open();
    let _fs = enter(&fx);
    let log = Rc::new(RefCell::new(0));
    {
        let log = log.clone();
        fx.session
            .session
            .connect_changed(move || *log.borrow_mut() += 1);
    }
    fx.session.session.refresh();
    support::settle();
    assert!(*log.borrow() >= 1, "the session did notify");
    assert!(fx.window.is_fullscreen_score());
    assert_eq!(
        fx.window.root_stack().visible_child_name().as_deref(),
        Some(pages::FULLSCREEN),
        "a refresh does not switch the page"
    );

    fx.open_with_defaults(&support::score("other_piece.musicxml"));
    wait_for_no_dialog(&fx.window);
    assert!(
        !fx.window.is_fullscreen_score(),
        "another score ends the mode"
    );
    assert_eq!(
        fx.window.root_stack().visible_child_name().as_deref(),
        Some(pages::SCORES)
    );
    assert!(!fx.window.idle_hold());
    assert!(enabled(&fx, actions::OPEN_SCORE));
}
