//! A recording is never thrown away without asking, and never lost while it is saved.

use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use hindsight_app::session::SaveReply;
use hindsight_io::RecordingState;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::import::{Fixture, click, wait_for_dialog, wait_for_no_dialog};
use crate::recording::{enabled, open_fixture, record, rows, run, save_to, state, use_tone};
use crate::support::{self, TempDir};
use crate::ui::window::actions;
use crate::{Test, test_app};

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "recording_safety::cancelling_the_chooser_asks_and_keep_returns_to_it",
            cancel_then_keep,
        ),
        Test::new(
            "recording_safety::cancelling_the_chooser_and_discarding_drops_the_recording",
            cancel_then_discard,
        ),
        Test::new(
            "recording_safety::the_discard_button_asks_first",
            discard_button_asks,
        ),
        Test::new(
            "recording_safety::quit_names_a_running_recording_and_cancel_keeps_it",
            quit_while_recording,
        ),
        Test::new(
            "recording_safety::quit_names_a_stopped_recording",
            quit_while_stopped,
        ),
        Test::new(
            "recording_safety::opening_a_score_is_unavailable_while_a_recording_exists",
            open_score_unavailable,
        ),
        Test::new(
            "recording_safety::saving_shows_it_and_offers_nothing_that_loses_the_recording",
            saving_is_protected,
        ),
        Test::new(
            "recording_safety::closing_waits_for_the_save_to_end",
            closing_waits_for_the_save,
        ),
    ]
}

/// The dialog that asks whether to discard, checked for its defaults.
fn discard_question(fx: &Fixture) -> adw::AlertDialog {
    let dialog = wait_for_dialog(&fx.window);
    assert_eq!(dialog.heading().unwrap(), tr("Discard this recording?"));
    assert_eq!(dialog.default_response().as_deref(), Some("keep"));
    assert_eq!(dialog.close_response(), "keep");
    dialog
}

/// Answers the chooser with `None` for the first `cancels` times, then with `path`.
fn cancel_then_save(fx: &Fixture, cancels: usize, path: PathBuf) -> Rc<Cell<usize>> {
    let asked = Rc::new(Cell::new(0));
    let count = asked.clone();
    fx.window.set_save_chooser(move |_| {
        count.set(count.get() + 1);
        (count.get() > cancels).then(|| path.clone())
    });
    asked
}

/// Stop, cancel the chooser, and Keep: the chooser opens again and nothing is lost.
fn cancel_then_keep() {
    let fx = open_fixture();
    let played = use_tone(&fx, 2.0);
    let dir = TempDir::new("keep");
    let target = dir.path().join("kept.opus");
    let asked = cancel_then_save(&fx, 1, target.clone());

    record(&fx);
    played.wait();
    fx.window
        .score_page()
        .recording_bar()
        .stop_button()
        .emit_clicked();
    let question = discard_question(&fx);
    assert_eq!(asked.get(), 1);
    assert!(
        matches!(state(&fx), Some(RecordingState::Stopped(_))),
        "{:?}",
        state(&fx)
    );
    assert!(!target.exists());

    click(&question, &tr("Keep"));
    assert!(
        support::wait_for(|| state(&fx).is_none()),
        "Keep did not return to the chooser"
    );
    assert_eq!(asked.get(), 2);
    assert!(target.exists());
    assert!(support::wait_for(|| rows(&fx).len() == 1));
}

/// Cancelling the chooser and then Discard drops the recording and everything is available again.
fn cancel_then_discard() {
    let fx = open_fixture();
    let played = use_tone(&fx, 2.0);
    let dir = TempDir::new("discard");
    let target = dir.path().join("never.opus");
    let asked = cancel_then_save(&fx, usize::MAX, target.clone());

    record(&fx);
    played.wait();
    run(&fx, actions::STOP_RECORDING);
    let question = discard_question(&fx);
    assert_eq!(question.body(), tr("The recording will be lost."));
    click(&question, &tr("Discard"));
    assert!(support::wait_for(|| state(&fx).is_none()));
    wait_for_no_dialog(&fx.window);

    assert_eq!(asked.get(), 1);
    assert!(!target.exists());
    assert!(rows(&fx).is_empty());
    assert!(!fx.window.score_page().recording_shown());
    assert!(enabled(&fx, actions::OPEN_SCORE));
    assert!(enabled(&fx, actions::RECORD));
}

/// Discard on the bar asks the same question; Keep leaves the recording running.
fn discard_button_asks() {
    let fx = open_fixture();
    use_tone(&fx, 2.0);
    let page = fx.window.score_page();
    record(&fx);

    page.recording_bar().discard_button().emit_clicked();
    let question = discard_question(&fx);
    assert!(
        !enabled(&fx, actions::DISCARD_RECORDING),
        "a second question is not stacked"
    );
    click(&question, &tr("Keep"));
    wait_for_no_dialog(&fx.window);
    assert_eq!(state(&fx), Some(RecordingState::Recording));
    assert!(enabled(&fx, actions::DISCARD_RECORDING));

    run(&fx, actions::DISCARD_RECORDING);
    let question = discard_question(&fx);
    click(&question, &tr("Discard"));
    assert!(support::wait_for(|| state(&fx).is_none()));
    wait_for_no_dialog(&fx.window);
    assert!(!page.recording_shown());
    assert!(
        !page.recording_bar().widget().is_visible(),
        "the bar goes with the recording"
    );
}

/// Quit? names the running recording, has Cancel as the default, and Cancel leaves it running.
fn quit_while_recording() {
    let fx = open_fixture();
    use_tone(&fx, 5.0);
    record(&fx);
    let win = fx.window.window();

    win.close();
    let dialog = wait_for_dialog(&fx.window);
    assert_eq!(dialog.heading().unwrap(), tr("Quit?"));
    assert_eq!(dialog.body(), tr("The recording will be lost."));
    assert_eq!(dialog.default_response().as_deref(), Some("cancel"));
    assert_eq!(dialog.close_response(), "cancel");
    assert!(win.is_visible());

    // Ctrl+Q while it is open does not stack another one.
    test_app().activate_action("quit", None);
    support::settle();
    click(&dialog, &tr("Cancel"));
    wait_for_no_dialog(&fx.window);
    assert!(win.is_visible());
    assert_eq!(state(&fx), Some(RecordingState::Recording));
    assert!(fx.window.score_page().recording_shown());

    win.close();
    click(&wait_for_dialog(&fx.window), &tr("Quit"));
    assert!(support::wait_for(|| !win.is_visible()));
}

/// A stopped recording that waits for the player's answer is named by Quit? as well.
fn quit_while_stopped() {
    let fx = open_fixture();
    let played = use_tone(&fx, 2.0);
    let dir = TempDir::new("stopped");
    cancel_then_save(&fx, usize::MAX, dir.path().join("never.opus"));
    record(&fx);
    played.wait();
    run(&fx, actions::STOP_RECORDING);
    let question = discard_question(&fx);
    let win = fx.window.window();

    // Ctrl+Q: closing the window is held back by the open question itself.
    test_app().activate_action("quit", None);
    let quit = support::wait_for(|| {
        win.visible_dialog()
            .and_then(|d| d.downcast::<adw::AlertDialog>().ok())
            .is_some_and(|d| d.heading().is_some_and(|h| h == tr("Quit?")))
    });
    assert!(quit, "Quit? did not appear over the question");
    let dialog = win
        .visible_dialog()
        .and_then(|d| d.downcast::<adw::AlertDialog>().ok())
        .unwrap();
    assert_eq!(dialog.body(), tr("The recording will be lost."));
    assert_eq!(dialog.default_response().as_deref(), Some("cancel"));
    click(&dialog, &tr("Cancel"));
    support::settle();
    assert!(win.is_visible());
    assert!(matches!(state(&fx), Some(RecordingState::Stopped(_))));
    click(&question, &tr("Keep"));
    support::settle();
}

/// Another score cannot be opened while a recording exists; afterwards it can.
fn open_score_unavailable() {
    let fx = open_fixture();
    use_tone(&fx, 2.0);
    let before = fx.session.session.loaded().unwrap().id;
    record(&fx);

    assert!(!enabled(&fx, actions::OPEN_SCORE));
    assert!(!fx.window.score_open_button().is_sensitive());
    fx.window
        .open_score_path(support::score("scale_g_major_edited.musicxml"));
    support::settle();
    assert!(!fx.window.import_running());
    assert!(fx.window.window().visible_dialog().is_none());
    assert_eq!(fx.session.session.loaded().unwrap().id, before);

    run(&fx, actions::DISCARD_RECORDING);
    click(&discard_question(&fx), &tr("Discard"));
    assert!(support::wait_for(|| state(&fx).is_none()));
    assert!(enabled(&fx, actions::OPEN_SCORE));
    assert!(fx.window.score_open_button().is_sensitive());
}

/// A recording long enough that saving it takes a moment.
const LONG: f64 = 300.0;

/// Starts a long recording, stops it with a chooser that answers `path`, and waits until it saves.
fn start_saving(fx: &Fixture, path: PathBuf) {
    let played = use_tone(fx, LONG);
    save_to(fx, path);
    record(fx);
    played.wait();
    run(fx, actions::STOP_RECORDING);
    assert!(
        support::run_until(Duration::from_secs(30), || state(fx)
            == Some(RecordingState::Saving)),
        "the recording never showed as saving: {:?}",
        state(fx)
    );
}

/// While saving the bar says so, Discard and a second save are unavailable, and the window
/// still answers.
fn saving_is_protected() {
    let fx = open_fixture();
    let dir = TempDir::new("saving");
    let target = dir.path().join("long.opus");
    start_saving(&fx, target.clone());
    let page = fx.window.score_page();
    let bar = page.recording_bar();

    assert_eq!(bar.word_label().text(), tr("Saving"));
    assert!(!bar.stop_button().is_sensitive());
    assert!(!bar.discard_button().is_sensitive());
    assert!(!enabled(&fx, actions::STOP_RECORDING));
    assert!(!enabled(&fx, actions::DISCARD_RECORDING));
    assert!(!enabled(&fx, actions::OPEN_SCORE));

    fx.session.session.discard_recording();
    assert_eq!(state(&fx), Some(RecordingState::Saving));
    let again = glib::MainContext::default().block_on(
        fx.session
            .session
            .save_recording(dir.path().join("second.opus")),
    );
    assert!(matches!(again, SaveReply::Failed(_)), "{again:?}");
    assert!(!dir.path().join("second.opus").exists());

    // The main loop keeps running while the file is written.
    let ticks = Rc::new(Cell::new(0));
    let seen = ticks.clone();
    let _tick = glib::timeout_add_local(Duration::from_millis(10), move || {
        seen.set(seen.get() + 1);
        glib::ControlFlow::Continue
    });
    assert!(support::run_until(Duration::from_secs(120), || state(&fx).is_none()));
    assert!(ticks.get() > 0, "the window did not respond while saving");
    assert!(target.exists());
    assert!(support::wait_for(|| rows(&fx).len() == 1));
}

/// Closing while the file is written shows the warning and waits for the save to end.
fn closing_waits_for_the_save() {
    let fx = open_fixture();
    let dir = TempDir::new("closing");
    let target = dir.path().join("long.opus");
    start_saving(&fx, target.clone());
    let win = fx.window.window();

    win.close();
    let dialog = wait_for_dialog(&fx.window);
    assert_eq!(dialog.heading().unwrap(), tr("Quit?"));
    assert_eq!(dialog.body(), tr("The recording will be lost."));
    click(&dialog, &tr("Quit"));
    assert!(
        win.is_visible() || state(&fx).is_none(),
        "the window closed before the save ended"
    );
    assert!(support::run_until(Duration::from_secs(120), || !win.is_visible()));
    assert!(target.exists(), "the window closed and the file is missing");
    let bytes = fs::read(&target).unwrap();
    assert!(bytes.starts_with(b"OggS"));
}
