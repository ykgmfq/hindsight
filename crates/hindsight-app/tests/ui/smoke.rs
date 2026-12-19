//! The window comes up empty, adaptive and with its menu targets.

use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::support::{self, TestSession};
use crate::ui::window::{MIN_WIDTH, Window, actions};
use crate::{Test, test_app};

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new("smoke::empty_window_shows_empty_state", empty_window),
        Test::new(
            "smoke::narrow_window_keeps_the_empty_state_usable",
            narrow_window,
        ),
    ]
}

/// A mapped window of the given size over a fresh session.
fn open(width: i32, height: i32) -> (Window, TestSession) {
    let session = TestSession::new();
    let window = Window::new(&test_app(), session.session.clone());
    window.window().set_default_size(width, height);
    window.present();
    assert!(
        support::wait_for(|| window.window().is_mapped() && window.empty_state().width() > 0),
        "the window did not map"
    );
    (window, session)
}

/// A wide window with no score shows the empty state and registers the menu actions.
fn empty_window() {
    let (window, _session) = open(1000, 700);

    assert!(window.shows_empty_state());
    let state = window.empty_state();
    assert_eq!(state.title(), tr("Open a MusicXML score to begin"));
    assert!(state.width() > 0 && state.height() > 0);
    assert_eq!(
        window.empty_open_button().label().unwrap(),
        tr("Open Score…")
    );
    assert!(window.empty_open_button().is_mapped());

    for name in [
        actions::OPEN_SCORE,
        actions::PREFERENCES,
        actions::SHORTCUTS,
        actions::ABOUT,
    ] {
        assert!(
            window.window().lookup_action(name).is_some(),
            "action {name} missing"
        );
    }
}

/// A window of the minimum width still shows the empty state and its button.
fn narrow_window() {
    let (window, _session) = open(MIN_WIDTH, 700);
    assert_eq!(window.window().width_request(), MIN_WIDTH);
    assert!(window.window().width() <= 400);
    assert!(support::wait_for(|| window.empty_open_button().is_mapped()));
    assert!(window.shows_empty_state());
}
