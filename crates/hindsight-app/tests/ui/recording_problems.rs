//! Recording copes with problems: no input, no encoder, a lost input, the limit and a failing
//! write each end in plain words and keep what can be kept.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::Ordering;

use hindsight_core::EngineConfig;
use hindsight_io::{Recording, RecordingState, SourceError, ToneBackend};
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::import::{Fixture, click, wait_for_dialog, wait_for_no_dialog};
use crate::recording::{open_fixture, record, rows, run, save_to, state, use_tone};
use crate::support::{self, TempDir, TestSession};
use crate::ui::window::{Window, actions};
use crate::{Test, test_app};

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "recording_problems::a_missing_server_or_input_says_so_and_starts_nothing",
            nothing_to_record_with,
        ),
        Test::new(
            "recording_problems::an_ffmpeg_that_cannot_write_opus_is_told_before_any_input_opens",
            no_encoder,
        ),
        Test::new(
            "recording_problems::a_blocked_input_says_why",
            blocked_input,
        ),
        Test::new(
            "recording_problems::a_lost_input_offers_what_was_captured",
            lost_input_with_audio,
        ),
        Test::new(
            "recording_problems::stopping_a_lost_input_offers_what_was_captured",
            stop_after_loss,
        ),
        Test::new(
            "recording_problems::a_lost_input_with_nothing_captured_ends_the_recording",
            lost_input_without_audio,
        ),
        Test::new(
            "recording_problems::the_limit_stops_the_recording_and_offers_the_chooser",
            limit_reached,
        ),
        Test::new(
            "recording_problems::a_failed_write_says_why_and_opens_the_chooser_again",
            write_failure,
        ),
    ]
}

/// A window whose engine limits recordings to `seconds`.
fn fixture_with_limit(seconds: u32) -> Fixture {
    let session = TestSession::with_config(EngineConfig {
        max_media_seconds: seconds,
        ..EngineConfig::default()
    });
    let window = Window::new(&test_app(), session.session.clone());
    window.window().set_default_size(1000, 700);
    window.present();
    assert!(
        support::wait_for(|| window.window().is_mapped() && window.empty_state().width() > 0),
        "the window did not map"
    );
    let fx = Fixture { window, session };
    fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    fx
}

/// The dialog with `heading`, once it shows.
fn notice(fx: &Fixture, heading: &str) -> libadwaita::AlertDialog {
    let dialog = wait_for_dialog(&fx.window);
    assert_eq!(dialog.heading().unwrap(), heading);
    assert_eq!(dialog.default_response().as_deref(), Some("ok"));
    dialog
}

/// Presses Record with a factory that fails and returns the dialog that says why.
fn refused_with(fx: &Fixture, error: SourceError) -> libadwaita::AlertDialog {
    fx.session
        .session
        .set_recording_factory(move |_| Err(error.clone()));
    run(fx, actions::RECORD);
    notice(fx, &tr("The recording could not start"))
}

/// Without a server or an input Record says which is missing, and nothing starts.
fn nothing_to_record_with() {
    let fx = open_fixture();
    for (message, sentence) in [
        (
            "PipeWire is not running",
            "PipeWire is not running, so the app cannot record.",
        ),
        (
            "no audio input found",
            "No audio input was found, so the app cannot record.",
        ),
        (
            "audio capture is not available on this build",
            "Audio capture is not available in this build of the app, so it cannot record.",
        ),
    ] {
        let dialog = refused_with(&fx, SourceError::unavailable(message));
        assert_eq!(dialog.body(), tr(sentence));
        click(&dialog, &tr("OK"));
        wait_for_no_dialog(&fx.window);
        assert_eq!(state(&fx), None);
        assert!(!fx.window.score_page().recording_shown());
        assert!(
            fx.window.score_page().record_button().is_sensitive(),
            "the app keeps working"
        );
    }
    let other = refused_with(&fx, SourceError::internal("something odd"));
    assert_eq!(other.body(), "something odd");
    click(&other, &tr("OK"));
    wait_for_no_dialog(&fx.window);
}

/// A system that cannot write Opus refuses at Record, before any input is opened.
fn no_encoder() {
    let fx = open_fixture();
    let tone = ToneBackend::new(440.0, 1.0);
    let opened = tone.started();
    let slot = Rc::new(RefCell::new(Some(tone)));
    fx.session.session.set_recording_factory(move |limit| {
        let tone = slot.borrow_mut().take().expect("one recording");
        Ok(Recording::with_backend(Box::new(tone), limit).without_opus_encoder())
    });
    run(&fx, actions::RECORD);
    let dialog = notice(&fx, &tr("The recording could not start"));
    assert_eq!(
        dialog.body(),
        tr("This system\u{2019}s FFmpeg cannot write Opus, so the app cannot record.")
    );
    click(&dialog, &tr("OK"));
    wait_for_no_dialog(&fx.window);
    assert_eq!(opened.load(Ordering::SeqCst), 0, "an input was opened");
    assert_eq!(state(&fx), None);
}

/// An input that is blocked says why, in the IO module's words.
fn blocked_input() {
    let fx = open_fixture();
    fx.session.session.set_recording_factory(|limit| {
        Ok(Recording::with_backend(
            Box::new(ToneBackend::new(440.0, 1.0).failing_to_start()),
            limit,
        ))
    });
    run(&fx, actions::RECORD);
    let dialog = notice(&fx, &tr("The recording could not start"));
    assert_eq!(
        dialog.body(),
        tr("The audio input could not be opened: {reason}.")
            .replace("{reason}", "the microphone is blocked by the system")
    );
    click(&dialog, &tr("OK"));
    wait_for_no_dialog(&fx.window);
    assert_eq!(state(&fx), None);
}

/// A recording whose input disappears after `seconds` of tone played at the pace of the clock.
fn failing_after(fx: &Fixture, seconds: f64) {
    fx.session.session.set_recording_factory(move |limit| {
        Ok(Recording::with_backend(
            Box::new(
                ToneBackend::new(440.0, 3.0)
                    .real_time()
                    .failing_after(seconds),
            ),
            limit,
        ))
    });
}

/// Waits until the recording has failed, which the window learns of with the next tick.
fn wait_failed(fx: &Fixture) {
    assert!(
        support::wait_for(|| matches!(state(fx), Some(RecordingState::Failed(..)))),
        "the input was not lost: {:?}",
        state(fx)
    );
}

/// The input disappears: the app says so with the reason, then offers the captured part.
fn lost_input_with_audio() {
    let fx = open_fixture();
    failing_after(&fx, 1.0);
    let dir = TempDir::new("lost");
    let target = dir.path().join("partial.opus");
    let offered = save_to(&fx, target.clone());
    record(&fx);

    let dialog = notice(&fx, &tr("The recording stopped"));
    assert_eq!(
        dialog.body(),
        tr("The recording stopped because the audio input was lost: {reason}. What was captured can still be saved.")
            .replace("{reason}", "the microphone was unplugged")
    );
    assert!(
        offered.borrow().is_empty(),
        "the chooser waits for the player to read the notice"
    );
    assert_eq!(
        fx.window.score_page().recording_bar().word_label().text(),
        tr("Stopped")
    );
    click(&dialog, &tr("OK"));
    assert!(support::wait_for(|| state(&fx).is_none()));
    assert_eq!(offered.borrow().len(), 1);
    assert!(target.exists());
    assert!(support::wait_for(|| rows(&fx).len() == 1));
}

/// Stop pressed before the loss was noticed ends the same way.
fn stop_after_loss() {
    let fx = open_fixture();
    failing_after(&fx, 0.5);
    let dir = TempDir::new("lost-stop");
    let target = dir.path().join("partial.opus");
    let offered = save_to(&fx, target.clone());
    run(&fx, actions::RECORD);
    wait_failed(&fx);
    fx.window
        .score_page()
        .recording_bar()
        .stop_button()
        .emit_clicked();

    let dialog = notice(&fx, &tr("The recording stopped"));
    assert!(dialog.body().contains("the microphone was unplugged"));
    click(&dialog, &tr("OK"));
    assert!(support::wait_for(|| state(&fx).is_none()));
    assert_eq!(offered.borrow().len(), 1);
    assert!(target.exists());
}

/// With nothing captured there is nothing to save: the notice says so and the recording ends.
fn lost_input_without_audio() {
    let fx = open_fixture();
    failing_after(&fx, 0.0);
    let dir = TempDir::new("nothing");
    let offered = save_to(&fx, dir.path().join("none.opus"));
    run(&fx, actions::RECORD);
    wait_failed(&fx);

    let dialog = notice(&fx, &tr("The recording stopped"));
    assert!(
        dialog
            .body()
            .ends_with(&tr("Nothing was captured.").to_string())
            || dialog.body().contains("Nothing was captured"),
        "{}",
        dialog.body()
    );
    click(&dialog, &tr("OK"));
    assert!(support::wait_for(|| state(&fx).is_none()));
    wait_for_no_dialog(&fx.window);
    assert!(offered.borrow().is_empty(), "no chooser for no audio");
    assert!(rows(&fx).is_empty());
    assert!(fx.window.score_page().record_button().is_sensitive());
}

/// A recording that reaches the limit stops by itself, says why, and offers the chooser.
fn limit_reached() {
    let fx = fixture_with_limit(2);
    fx.session.session.set_recording_factory(move |limit| {
        Ok(Recording::with_backend(
            Box::new(ToneBackend::new(440.0, 10.0).real_time()),
            limit,
        ))
    });
    let dir = TempDir::new("limit");
    let target = dir.path().join("limit.opus");
    let offered = save_to(&fx, target.clone());
    let bar = fx.window.score_page().recording_bar();

    record(&fx);
    assert_eq!(
        bar.limit_label().text(),
        tr("up to {limit}").replace("{limit}", "2 s")
    );
    let dialog = notice(&fx, &tr("The recording stopped"));
    assert_eq!(
        dialog.body(),
        tr("The recording stopped by itself at the limit of {limit}.").replace("{limit}", "2 s")
    );
    assert!(offered.borrow().is_empty());
    assert!(matches!(
        state(&fx),
        Some(RecordingState::Stopped(
            hindsight_io::StopReason::LimitReached
        ))
    ));
    click(&dialog, &tr("OK"));
    assert!(support::wait_for(|| state(&fx).is_none()));
    assert_eq!(offered.borrow().len(), 1);
    assert!(target.exists());
    assert!(support::wait_for(|| rows(&fx).len() == 1));
}

/// A write that fails says why, keeps the recording, and asks for another place after OK.
fn write_failure() {
    let fx = open_fixture();
    let played = use_tone(&fx, 2.0);
    let dir = TempDir::new("write");
    let good = dir.path().join("good.opus");
    let bad = dir.path().join("missing-folder").join("bad.opus");
    let asked = Rc::new(Cell::new(0));
    let (count, first, second) = (asked.clone(), bad.clone(), good.clone());
    fx.window.set_save_chooser(move |_| {
        count.set(count.get() + 1);
        Some(if count.get() == 1 {
            first.clone()
        } else {
            second.clone()
        })
    });

    record(&fx);
    played.wait();
    run(&fx, actions::STOP_RECORDING);
    let dialog = notice(&fx, &tr("The recording could not be saved"));
    assert!(
        dialog
            .body()
            .ends_with(&tr("It is kept, so you can choose another place.")),
        "{}",
        dialog.body()
    );
    assert_eq!(asked.get(), 1);
    assert!(matches!(state(&fx), Some(RecordingState::Stopped(_))));
    assert!(!bad.exists());

    click(&dialog, &tr("OK"));
    assert!(support::wait_for(|| state(&fx).is_none()));
    assert_eq!(asked.get(), 2);
    assert!(good.exists());
    assert!(support::wait_for(|| rows(&fx).len() == 1));
}
