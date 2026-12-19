//! Recording and saving a take through the window, with a stand-in input and the save chooser
//! answered by a test hook (the real chooser cannot be driven headless).

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gtk4 as gtk;
use hindsight_io::{Recording, RecordingState, ToneBackend};
use libadwaita::prelude::*;

use crate::adaptive::narrow;
use crate::i18n::tr;
use crate::import::{Fixture, descendants};
use crate::support::{self, TempDir};
use crate::ui::score_page::{TakeRow, names as page_names, views};
use crate::ui::window::actions;
use crate::{Test, test_app};

/// Analyses run on a worker thread, so waits for them are long.
const ANALYSIS: Duration = Duration::from_secs(180);

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "recording::record_shows_the_bar_and_disables_the_other_functions",
            bar_and_locks,
        ),
        Test::new(
            "recording::stop_saves_the_file_and_it_becomes_an_analysed_take",
            stop_saves_and_adds_the_take,
        ),
        Test::new(
            "recording::a_narrow_window_shows_the_recording_page",
            narrow_page,
        ),
        Test::new(
            "recording::record_is_unavailable_without_a_consistent_score",
            record_unavailable,
        ),
        Test::new(
            "recording::the_keyboard_table_binds_record_stop_and_discard",
            shortcuts_bound,
        ),
    ]
}

/// Whether the recording's tone was handed out whole, readable after the factory ran.
#[derive(Clone, Default)]
pub struct Played(Rc<RefCell<Option<Arc<AtomicBool>>>>);

impl Played {
    /// Waits until the whole tone reached the recorder, so a Stop keeps all of it.
    pub fn wait(&self) {
        assert!(
            support::wait_for(|| self
                .0
                .borrow()
                .as_ref()
                .is_some_and(|f| f.load(Ordering::SeqCst))),
            "the tone was not played to its end"
        );
    }
}

/// Makes every recording of the window's session listen to a tone of `seconds`.
pub fn use_tone(fx: &Fixture, seconds: f64) -> Played {
    let played = Played::default();
    let slot = played.0.clone();
    fx.session.session.set_recording_factory(move |limit| {
        let tone = ToneBackend::new(440.0, seconds);
        *slot.borrow_mut() = Some(tone.finished());
        Ok(Recording::with_backend(Box::new(tone), limit))
    });
    played
}

/// A window over a loaded, consistent score.
pub fn open_fixture() -> Fixture {
    let fx = Fixture::new();
    fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    fx
}

/// Whether the `win` action is enabled.
pub fn enabled(fx: &Fixture, name: &str) -> bool {
    fx.window
        .window()
        .lookup_action(name)
        .unwrap_or_else(|| panic!("no action {name}"))
        .is_enabled()
}

/// Runs a `win` action as a shortcut or a button would.
pub fn run(fx: &Fixture, name: &str) {
    gtk::prelude::WidgetExt::activate_action(fx.window.window(), &format!("win.{name}"), None)
        .unwrap();
}

/// The state of the window's recording.
pub fn state(fx: &Fixture) -> Option<RecordingState> {
    fx.session.session.recording_state()
}

/// Presses **Record** and waits until the input streams.
pub fn record(fx: &Fixture) {
    run(fx, actions::RECORD);
    assert!(
        support::wait_for(|| state(fx) == Some(RecordingState::Recording)),
        "the recording did not start: {:?}",
        state(fx)
    );
    support::settle();
}

/// Answers the save chooser with `path` and remembers the names it was offered.
pub fn save_to(fx: &Fixture, path: PathBuf) -> Rc<RefCell<Vec<String>>> {
    let offered: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = offered.clone();
    fx.window.set_save_chooser(move |name| {
        log.borrow_mut().push(name.to_string());
        Some(path.clone())
    });
    offered
}

/// The take rows of the score page.
pub fn rows(fx: &Fixture) -> Vec<TakeRow> {
    fx.window.score_page().take_rows()
}

/// Waits until the row at `index` says how its analysis ended.
pub fn wait_analysed(fx: &Fixture, index: usize) -> TakeRow {
    let done = |r: &TakeRow| {
        let text = r.text();
        [
            "Analysed",
            "Low confidence",
            "Not analysable",
            "Analysis failed",
            "Recording not usable",
        ]
        .iter()
        .any(|s| text.contains(&tr(s)))
    };
    let found = support::run_until(ANALYSIS, || rows(fx).get(index).is_some_and(done));
    let rows = rows(fx);
    assert!(
        found,
        "take {index} never finished; rows: {:?}",
        rows.iter().map(TakeRow::text).collect::<Vec<_>>()
    );
    rows[index].clone()
}

/// The widget of the window with this name.
fn named(fx: &Fixture, name: &str) -> gtk::Widget {
    descendants(fx.window.window().upcast_ref())
        .into_iter()
        .find(|w| w.widget_name() == name)
        .unwrap_or_else(|| panic!("no widget named {name}"))
}

/// Widgets of a kind that would show something of the audio.
fn is_meter(widget: &gtk::Widget) -> bool {
    widget.is::<gtk::DrawingArea>()
        || widget.is::<gtk::LevelBar>()
        || widget.is::<gtk::ProgressBar>()
        || widget.is::<gtk::Scale>()
        || widget.is::<gtk::Picture>()
        || widget.is::<gtk::Image>()
        || widget.is::<gtk::Spinner>()
}

/// Record shows the bar with the word, the time, the limit and two buttons; every other
/// function is insensitive, not hidden; and nothing on it is a meter.
fn bar_and_locks() {
    let fx = open_fixture();
    use_tone(&fx, 3.0);
    let page = fx.window.score_page();
    assert!(support::wait_for(|| page.record_button().is_mapped()));
    assert!(page.record_button().is_sensitive());
    assert!(!page.recording_shown());
    assert!(enabled(&fx, actions::OPEN_SCORE));
    assert!(enabled(&fx, actions::ADD_TAKES));

    record(&fx);
    let bar = page.recording_bar();
    assert!(page.recording_shown());
    assert!(support::wait_for(|| bar.widget().is_mapped()));
    assert!(!page.recording_page().widget().is_mapped());
    assert_eq!(bar.word_label().text(), tr("Recording"));
    assert_eq!(bar.elapsed_label().text(), "0:00");
    assert_eq!(bar.limit_label().text(), tr("up to 30 minutes"));
    assert!(bar.stop_button().is_sensitive());
    assert!(bar.discard_button().is_sensitive());
    let shown: Vec<_> = descendants(bar.widget().upcast_ref())
        .into_iter()
        .filter(|w| w.is::<gtk::Label>())
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    assert_eq!(
        shown[..3],
        [tr("Recording"), "0:00".into(), tr("up to 30 minutes")]
    );
    assert!(
        descendants(bar.widget().upcast_ref())
            .iter()
            .all(|w| !is_meter(w)),
        "the bar shows something of the audio"
    );

    for name in [
        actions::OPEN_SCORE,
        actions::ADD_TAKES,
        actions::PREFERENCES,
        actions::SHORTCUTS,
        actions::ABOUT,
        actions::MAIN_MENU,
        actions::FULLSCREEN_SCORE,
    ] {
        assert!(!enabled(&fx, name), "{name} stays enabled while recording");
    }
    for name in actions::VIEW {
        assert!(!enabled(&fx, name), "{name} stays enabled while recording");
    }
    assert!(enabled(&fx, actions::STOP_RECORDING));
    assert!(enabled(&fx, actions::DISCARD_RECORDING));
    assert!(!page.record_button().is_sensitive());
    assert!(page.record_button().is_visible(), "insensitive, not hidden");
    assert!(!fx.window.score_open_button().is_sensitive());
    assert!(!page.add_takes_button().is_sensitive());
    assert!(!named(&fx, page_names::VIEW_SWITCHER).is_sensitive());
    assert!(!named(&fx, page_names::SWITCHER_BAR).is_sensitive());
    assert!(!named(&fx, page_names::REVIEW_ROW).is_sensitive());
    assert!(fx.window.menu_buttons().iter().all(|b| !b.is_sensitive()));
    assert_eq!(page.visible_view().as_deref(), Some(views::SCORE));

    // The score can still be scrolled by hand.
    assert!(named(&fx, page_names::CANVAS).is_sensitive());

    // A second Record does nothing.
    run(&fx, actions::RECORD);
    support::settle();
    assert_eq!(state(&fx), Some(RecordingState::Recording));
    assert_eq!(page.announcements(), [tr("Recording started")]);
}

/// Stop gives the chooser the score's title and the time, the file is written there once, and
/// the Takes view shows it as a take that is analysed like any file.
fn stop_saves_and_adds_the_take() {
    let fx = open_fixture();
    let played = use_tone(&fx, 3.0);
    let dir = TempDir::new("recorded");
    let target = dir.path().join("take.opus");
    let offered = save_to(&fx, target.clone());
    let title = fx.session.session.loaded().unwrap().title;
    let page = fx.window.score_page();

    record(&fx);
    played.wait();
    page.recording_bar().stop_button().emit_clicked();
    assert!(
        support::wait_for(|| state(&fx).is_none()),
        "the recording was not saved: {:?}",
        state(&fx)
    );

    let names = offered.borrow().clone();
    assert_eq!(names.len(), 1, "the chooser opens once");
    assert!(names[0].starts_with(&format!("{title} ")), "{}", names[0]);
    assert!(names[0].ends_with(".opus"), "{}", names[0]);

    let bytes = fs::read(&target).expect("the file was written");
    assert!(bytes.starts_with(b"OggS"));
    assert!(bytes.windows(8).any(|w| w == b"OpusHead"));

    assert!(support::wait_for(|| rows(&fx).len() == 1));
    assert_eq!(page.visible_view().as_deref(), Some(views::TAKES));
    assert_eq!(rows(&fx)[0].label(), "take.opus");
    let row = wait_analysed(&fx, 0);
    assert!(
        !row.text().contains(&tr("Recording not usable")),
        "the saved file was rejected: {}",
        row.text()
    );

    assert!(!page.recording_shown());
    assert!(support::wait_for(|| enabled(&fx, actions::OPEN_SCORE)));
    assert!(enabled(&fx, actions::ADD_TAKES));
    assert!(
        !enabled(&fx, actions::RECORD),
        "Record belongs to the Score view"
    );
    page.show_view(views::SCORE);
    assert!(support::wait_for(|| page.record_button().is_sensitive()));
    assert_eq!(
        page.announcements(),
        [tr("Recording started"), tr("Recording stopped")]
    );
}

/// In a narrow window the page replaces the score, shows only the time and the controls, and
/// Stop works from the keyboard.
fn narrow_page() {
    let fx = open_fixture();
    let played = use_tone(&fx, 2.0);
    let dir = TempDir::new("narrow");
    save_to(&fx, dir.path().join("narrow.opus"));
    narrow(&fx.window);
    let page = fx.window.score_page();

    record(&fx);
    let recording_page = page.recording_page();
    assert!(support::wait_for(|| recording_page.widget().is_mapped()));
    assert!(!page.recording_bar().widget().is_mapped());
    assert!(!named(&fx, page_names::CANVAS).is_mapped());
    assert_eq!(recording_page.word_label().text(), tr("Recording"));
    assert_eq!(recording_page.elapsed_label().text(), "0:00");
    assert!(recording_page.stop_button().is_sensitive());
    assert!(
        descendants(recording_page.widget().upcast_ref())
            .iter()
            .all(|w| !is_meter(w))
    );

    played.wait();
    run(&fx, actions::STOP_RECORDING);
    assert!(support::wait_for(|| state(&fx).is_none()));
    assert!(support::wait_for(|| rows(&fx).len() == 1));
    assert!(support::wait_for(|| !recording_page.widget().is_mapped()));
}

/// Record is unavailable without a score, and on an inconsistent one it says why.
fn record_unavailable() {
    let fx = Fixture::new();
    use_tone(&fx, 1.0);
    assert!(!enabled(&fx, actions::RECORD));
    run_and_settle(&fx);
    assert_eq!(state(&fx), None);

    let score = fx.open_with_defaults(&support::score("bad_measure.musicxml"));
    let page = fx.window.score_page();
    assert!(support::wait_for(|| page.record_button().is_mapped()));
    assert!(!page.record_button().is_sensitive());
    assert!(!enabled(&fx, actions::RECORD));
    assert_eq!(
        page.record_button().tooltip_text().unwrap(),
        hindsight_app::session::takes_refusal(&score).unwrap()
    );
    run_and_settle(&fx);
    assert_eq!(state(&fx), None);
    assert!(!page.recording_shown());
}

/// Tries Record and lets the main loop run.
fn run_and_settle(fx: &Fixture) {
    let _ = gtk::prelude::WidgetExt::activate_action(fx.window.window(), "win.record", None);
    support::settle();
}

/// The accelerators of the keyboard table are bound to the recording actions.
fn shortcuts_bound() {
    let fx = open_fixture();
    let app = test_app();
    for (accel, action) in [
        ("<Control><Shift>r", "win.record"),
        ("<Control><Shift>s", "win.stop-recording"),
        ("<Control><Shift>d", "win.discard-recording"),
    ] {
        assert_eq!(app.actions_for_accel(accel), [action], "{accel}");
    }
    assert_eq!(
        fx.window
            .score_page()
            .record_button()
            .action_name()
            .as_deref(),
        Some("win.record")
    );
    assert!(!enabled(&fx, actions::STOP_RECORDING));
    assert!(!enabled(&fx, actions::DISCARD_RECORDING));
}
