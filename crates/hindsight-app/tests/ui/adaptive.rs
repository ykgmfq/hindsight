//! The narrowest supported width: the split view is collapsed, the bottom bar holds the view
//! switcher, every function can be reached and only the score canvas scrolls sideways.

use std::fs;
use std::time::Duration;

use gtk::graphene;
use gtk4 as gtk;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::Test;
use crate::i18n::tr;
use crate::import::{Fixture, click, descendants, wait_for_dialog, wait_for_no_dialog};
use crate::support::{self, TempDir};
use crate::ui::score_canvas::ScoreCanvas;
use crate::ui::score_page::{ScorePage, views};
use crate::ui::take_page::TakePage;
use crate::ui::window::{MIN_WIDTH, Window};

/// Analyses run on a worker thread, so waits for them are long.
const ANALYSIS: Duration = Duration::from_secs(180);

/// Longer than one line at 360 px even in the narrowest font.
const LONG: &str = "A long sentence that has to wrap onto several lines to stay inside a narrow \
                    window instead of making the whole page wider than the window itself";

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new("adaptive::the_empty_state_fits", empty_state),
        Test::new("adaptive::the_score_page_fits_and_is_reachable", score_page),
        Test::new("adaptive::the_take_page_fits_in_every_view", take_page),
        Test::new("adaptive::dialogs_and_the_menu_fit", dialogs),
    ]
}

/// Narrows the window to the minimum width.
fn narrow(window: &Window) {
    // The compositor sometimes drops the first resize.
    let mut tries = 0;
    let narrowed = support::wait_for(|| {
        tries += 1;
        if tries % 20 == 1 {
            window.window().set_default_size(MIN_WIDTH, 700);
        }
        window.window().width() <= MIN_WIDTH
    });
    assert!(
        narrowed,
        "the window did not narrow to {MIN_WIDTH}, it is {} wide",
        window.window().width()
    );
    support::settle();
}

/// Whether the widget is the scrolled window around the score canvas.
fn is_canvas_scroller(widget: &gtk::Widget) -> bool {
    widget
        .downcast_ref::<gtk::ScrolledWindow>()
        .is_some_and(|s| s.child().is_some_and(|c| c.is::<ScoreCanvas>()))
}

/// Whether the widget sits inside the scrolled window around the score canvas.
fn in_canvas_scroller(widget: &gtk::Widget) -> bool {
    widget
        .ancestor(gtk::ScrolledWindow::static_type())
        .is_some_and(|mut a| {
            loop {
                if is_canvas_scroller(&a) {
                    return true;
                }
                match a
                    .parent()
                    .and_then(|p| p.ancestor(gtk::ScrolledWindow::static_type()))
                {
                    Some(next) => a = next,
                    None => return false,
                }
            }
        })
}

/// The widget's name and its first few ancestors, for failure messages.
fn describe(widget: &gtk::Widget) -> String {
    let mut parts = Vec::new();
    let mut current = Some(widget.clone());
    while let Some(w) = current {
        let name = w.widget_name();
        parts.push(if name.as_str() == w.type_().name() {
            name.to_string()
        } else {
            format!("{}#{name}", w.type_().name())
        });
        if parts.len() > 6 {
            break;
        }
        current = w.parent();
    }
    parts.join(" < ")
}

/// Fails when something shown reaches outside the window, is allocated less than it needs or
/// can scroll sideways outside the score canvas's scroller. The window cannot be narrower than
/// its widest page, so its width is checked as well.
fn assert_fits(window: &Window, root: &impl IsA<gtk::Widget>, what: &str) {
    // Pages slide in and dialogs rise; measure when they have stopped.
    support::run_until(Duration::from_millis(600), || false);
    let win = window.window();
    assert!(
        win.width() <= MIN_WIDTH,
        "{what}: the window is {} wide, the content asks for more",
        win.width()
    );
    let limit = f64::from(MIN_WIDTH) + 1.5;
    let mut problems = Vec::new();
    for widget in descendants(root.upcast_ref()) {
        // Gizmos include the navigation view's shadow, which lies off-screen on purpose.
        if !widget.is_mapped()
            || widget.width() == 0
            || widget.type_().name() == "AdwGizmo"
            || widget.ancestor(gtk::Scrollbar::static_type()).is_some()
            || in_canvas_scroller(&widget)
        {
            continue;
        }
        if let Some(scroller) = widget.downcast_ref::<gtk::ScrolledWindow>() {
            let h = scroller.hadjustment();
            if h.upper() > h.page_size() + 1.0 {
                problems.push(format!("scrolls sideways: {}", describe(&widget)));
            }
        }
        // A header bar squeezes its buttons without growing the window; titles ellipsize.
        let (least, _, _, _) = widget.measure(gtk::Orientation::Horizontal, -1);
        if least > widget.width() + 12
            && widget.is::<gtk::Button>()
            && widget.ancestor(adw::HeaderBar::static_type()).is_some()
        {
            problems.push(format!(
                "needs {least} but has {}: {}",
                widget.width(),
                describe(&widget)
            ));
        }
        if let Some(rect) = widget.compute_bounds(win) {
            let rect: graphene::Rect = rect;
            if rect.x() < -1.5 || f64::from(rect.x() + rect.width()) > limit {
                problems.push(format!(
                    "reaches outside the window ({:.0}..{:.0}): {}",
                    rect.x(),
                    rect.x() + rect.width(),
                    describe(&widget)
                ));
            }
        }
    }
    assert!(problems.is_empty(), "{what}:\n  {}", problems.join("\n  "));
}

/// Reveals the banner with a long title and a button.
fn long_banner(banner: &adw::Banner) {
    banner.set_title(LONG);
    banner.set_button_label(Some(&tr("Show Latest Report")));
    banner.set_revealed(true);
}

/// Whether a mapped button with this label exists below `root`.
fn mapped_button(root: &impl IsA<gtk::Widget>, label: &str) -> bool {
    descendants(root.upcast_ref()).into_iter().any(|w| {
        w.is_mapped()
            && w.downcast_ref::<gtk::Button>()
                .is_some_and(|b| b.label().as_deref() == Some(label))
    })
}

/// The empty state fits the narrow window and keeps Open Score and the menu reachable.
fn empty_state() {
    let fx = Fixture::new();
    narrow(&fx.window);
    assert!(fx.window.shows_empty_state());
    assert!(
        support::wait_for(|| fx.window.empty_open_button().is_mapped()),
        "Open Score is hidden"
    );
    assert!(fx.window.menu_buttons()[0].is_mapped());
    assert_fits(&fx.window, fx.window.window(), "empty state");
}

/// A score with two analysed takes of the same recording, so that every page has content.
fn with_takes() -> (Fixture, TempDir) {
    let fx = Fixture::new();
    let score = fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    let dir = TempDir::new("adaptive");
    let paths: Vec<_> = ["first.m4a", "second.m4a"]
        .iter()
        .map(|name| {
            let to = dir.path().join(name);
            fs::copy(support::media("scale_g_major.m4a"), &to).unwrap();
            to
        })
        .collect();
    fx.window.add_takes_paths(&paths);
    let session = &fx.session.session;
    let done = support::run_until(ANALYSIS, || {
        let takes = session.engine().unwrap().takes(&score.id).unwrap();
        takes.len() == 2
            && !session.attaching()
            && session.polling.borrow().is_none()
            && takes.iter().all(|t| {
                session
                    .engine()
                    .unwrap()
                    .analyses(&t.id)
                    .unwrap()
                    .last()
                    .is_some_and(|a| {
                        matches!(
                            a.state,
                            hindsight_core::AnalysisState::Succeeded
                                | hindsight_core::AnalysisState::Failed
                        )
                    })
            })
    });
    assert!(done, "the analyses did not finish");
    support::settle();
    assert!(
        support::wait_for(|| fx.window.score_page().take_rows().len() == 2),
        "the take rows did not appear"
    );
    (fx, dir)
}

/// Shows the view of the score page and lets it settle.
fn show(page: &ScorePage, view: &str) {
    page.show_view(view);
    support::settle();
}

/// Every view of the score page fits and stays reachable, with Open Score… and the menu.
fn score_page() {
    let (fx, _dir) = with_takes();
    narrow(&fx.window);
    let page = fx.window.score_page();
    assert!(
        support::wait_for(|| page.page().is_mapped()),
        "the score page is not shown"
    );

    // The bottom bar replaces the header switcher; its buttons are the way to every view.
    assert!(page.switcher_bar().reveals());
    assert!(!page.view_switcher().is_visible());
    assert!(support::wait_for(|| page.switcher_bar().is_mapped()));
    let view_buttons = descendants(page.switcher_bar().upcast_ref())
        .into_iter()
        .filter(|w| w.is_mapped() && w.is::<gtk::ToggleButton>())
        .count();
    assert!(
        view_buttons >= 3,
        "the bottom bar shows {view_buttons} view buttons"
    );

    // The actions of the page are mapped and inside the window.
    assert!(page.add_takes_button().is_mapped(), "Add Takes is hidden");
    long_banner(page.consistency_banner());
    page.consistency_banner().set_revealed(true);
    page.overview().unreviewed_banner().set_revealed(true);
    long_banner(page.overview().unreviewed_banner());
    long_banner(page.overview().low_sample_banner());

    // This narrow, the score facts overlay the notation behind a header toggle.
    show(page, views::SCORE);
    assert!(page.canvas().is_mapped());
    assert!(
        support::wait_for(|| page.facts_toggle().is_mapped()),
        "the facts toggle is hidden"
    );
    assert!(!page.review_row().is_mapped());
    page.facts_toggle().set_active(true);
    assert!(
        support::wait_for(|| page.review_row().is_mapped()),
        "the review status is hidden"
    );
    assert!(page.review_row().is_activatable());
    assert!(page.canvas().is_mapped());
    assert_fits(&fx.window, fx.window.window(), "score view");

    show(page, views::TAKES);
    let rows = page.take_rows();
    assert_eq!(rows.len(), 2);
    for row in &rows {
        assert!(row.widget().is_mapped(), "a take row is hidden");
        assert!(row.widget().is_activatable());
    }
    assert_fits(&fx.window, fx.window.window(), "takes view");

    show(page, views::OVERVIEW);
    assert!(page.overview().shows_report(), "the overview has no report");
    assert_fits(&fx.window, fx.window.window(), "overview");

    // Open Score… and the menu sit in the page's own header.
    assert!(page.open_button().is_mapped(), "Open Score… is hidden");
    assert!(fx.window.menu_buttons()[1].is_mapped());
    assert_fits(&fx.window, fx.window.window(), "score page header");
}

/// The take page fits, with long banners revealed, whether its panel is hidden or open.
fn take_page() {
    let (fx, _dir) = with_takes();
    narrow(&fx.window);
    let rows = fx.window.score_page().take_rows();
    fx.window.score_page().show_view(views::TAKES);
    support::settle();
    ActionRowExt::activate(rows[0].widget());
    let page: TakePage = fx.window.take_page().expect("the take page is pushed");
    assert!(support::wait_for(|| page.page().is_mapped()));
    assert_eq!(
        page.content(),
        crate::ui::take_page::Content::Report,
        "the take is not analysed"
    );
    assert!(
        page.analyse_again_button().is_mapped(),
        "Analyse Again is hidden"
    );

    for banner in [
        page.unreviewed_banner(),
        page.outcome_banner(),
        page.failure_banner(),
        page.earlier_banner(),
    ] {
        long_banner(banner);
    }

    // This narrow, the panel starts hidden, the header carries the concert pitch and the panel
    // opens over the notation.
    support::settle();
    assert!(page.split_view().is_collapsed());
    assert!(!page.split_view().shows_sidebar());
    let pitch = page.glance().pitch.expect("a pitch tile").headline;
    assert_eq!(page.header_title().subtitle(), pitch);
    assert!(page.canvas().is_mapped(), "the notation is not shown");
    assert!(
        page.panel_toggle().is_mapped(),
        "the panel toggle is hidden"
    );
    assert_fits(&fx.window, fx.window.window(), "take page, panel hidden");

    page.panel_toggle().set_active(true);
    support::settle();
    assert!(page.split_view().shows_sidebar());
    assert!(page.panel().widget().is_mapped(), "the panel is not shown");
    assert!(page.header_title().subtitle().is_empty());
    assert_fits(&fx.window, fx.window.window(), "take page, panel open");
}

/// The dialogs and the main menu fit the narrow window.
fn dialogs() {
    let fx = Fixture::new();
    narrow(&fx.window);
    let win = fx.window.window();

    fx.window
        .open_score_path(support::score("scale_g_major.musicxml"));
    let dialog = wait_for_dialog(&fx.window);
    support::settle();
    assert_fits(&fx.window, &dialog, "score origin dialog");
    assert!(mapped_button(&dialog, &tr("Import")));
    click(&dialog, &tr("Import"));
    fx.finish();

    support::settle();
    ActionRowExt::activate(fx.window.score_page().review_row());
    let dialog = wait_for_dialog(&fx.window);
    support::settle();
    assert_fits(&fx.window, &dialog, "review status dialog");
    dialog.close();
    wait_for_no_dialog(&fx.window);

    crate::ui::dialogs::show_error(win, &tr("The review status could not be changed"), LONG);
    let dialog = wait_for_dialog(&fx.window);
    support::settle();
    assert_fits(&fx.window, &dialog, "error dialog");
    dialog.close();
    wait_for_no_dialog(&fx.window);

    gtk::prelude::WidgetExt::activate_action(win, "win.preferences", None).unwrap();
    assert!(support::wait_for(|| {
        win.visible_dialog()
            .is_some_and(|d| d.is::<adw::PreferencesDialog>())
    }));
    support::settle();
    assert_fits(&fx.window, &win.visible_dialog().unwrap(), "preferences");
    win.visible_dialog().unwrap().close();
    wait_for_no_dialog(&fx.window);

    // The menu is a popover: it must fit as well.
    support::settle();
    let button = &fx.window.menu_buttons()[1];
    button.popup();
    let popover = button.popover().expect("the menu popover");
    assert!(support::wait_for(|| popover.is_mapped()));
    support::settle();
    assert!(
        popover.width() <= MIN_WIDTH,
        "the menu is {} wide",
        popover.width()
    );
    button.popdown();
}
