//! Adding takes from files through the window, and the Quit? dialog that guards them.
//! The file chooser cannot be driven headless, so tests start the flow after it, with the paths.

use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gtk4 as gtk;
use hindsight_app::present::loss::LossSummary;
use hindsight_app::session::takes_refusal;
use hindsight_core::{ScoreId, SelectionReason, TakeId, TakeState};
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::import::{Fixture, click, wait_for_dialog, wait_for_no_dialog};
use crate::support::{self, TempDir};
use crate::ui::score_page::{ScorePage, TakeRow, views};
use crate::{Test, test_app};

/// Analyses run on a worker thread, so waits for them are long.
const ANALYSIS: Duration = Duration::from_secs(180);

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "takes::two_files_become_two_takes_and_the_second_is_queued",
            two_files,
        ),
        Test::new(
            "takes::the_track_used_and_its_reason_are_shown",
            track_and_reason,
        ),
        Test::new(
            "takes::rejected_files_say_why_and_can_be_replaced",
            rejected_files,
        ),
        Test::new(
            "takes::an_incomplete_take_shows_only_its_state",
            incomplete_take,
        ),
        Test::new(
            "takes::an_inconsistent_score_adds_nothing",
            inconsistent_score,
        ),
        Test::new(
            "takes::a_short_silent_recording_is_kept_as_not_analysable",
            short_recording,
        ),
        Test::new("takes::the_users_file_is_only_read", user_file_untouched),
        Test::new(
            "takes::activating_a_row_calls_the_take_hook",
            row_activation,
        ),
        Test::new("takes::quit_asks_when_takes_exist", quit_dialog),
        Test::new(
            "takes::a_row_opens_the_take_page_over_the_score",
            row_opens_take_page,
        ),
        Test::new(
            "takes::an_incomplete_take_page_shows_only_its_state",
            incomplete_take_page,
        ),
        Test::new(
            "takes::replacing_the_score_leaves_no_stale_attach_or_analysis",
            replace_while_attaching,
        ),
    ]
}

/// Opens the scale fixture through the window.
fn good_score(fx: &Fixture) -> ScoreId {
    fx.open_with_defaults(&support::score("scale_g_major.musicxml"))
        .id
}

/// The take rows of the score page.
fn rows(fx: &Fixture) -> Vec<TakeRow> {
    fx.window.score_page().take_rows()
}

/// Waits until the row at `index` exists and `done` holds for it.
fn wait_row(fx: &Fixture, index: usize, what: &str, done: impl Fn(&TakeRow) -> bool) -> TakeRow {
    let found = support::run_until(ANALYSIS, || rows(fx).get(index).is_some_and(&done));
    let rows = rows(fx);
    assert!(
        found,
        "take {index} never reached {what}; rows: {:?}",
        rows.iter().map(TakeRow::text).collect::<Vec<_>>()
    );
    rows[index].clone()
}

/// Waits until the row at `index` says how its analysis ended.
fn wait_analysed(fx: &Fixture, index: usize) -> TakeRow {
    wait_row(fx, index, "an analysis result", |r| {
        let text = r.text();
        text.contains(&tr("Analysed"))
            || text.contains(&tr("Low confidence"))
            || text.contains(&tr("Not analysable"))
            || text.contains(&tr("Analysis failed"))
    })
}

/// Writes a mono 16-bit WAV file of silence that lasts `seconds`.
fn silent_wav(path: &Path, seconds: f64) {
    let rate = 44_100u32;
    let samples = (f64::from(rate) * seconds) as u32;
    let data_len = samples * 2;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + data_len).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * 2).to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(data_len.to_le_bytes());
    bytes.extend(std::iter::repeat_n(0u8, data_len as usize));
    fs::write(path, bytes).unwrap();
}

/// Two files become two takes, and the second waits in the queue while the first is analysed.
fn two_files() {
    let fx = Fixture::new();
    let score = good_score(&fx);
    fx.window.add_takes_paths(&[
        support::media("scale_g_major.m4a"),
        support::media("video_audio.mp4"),
    ]);

    let page = fx.window.score_page();
    assert_eq!(page.visible_view().as_deref(), Some(views::TAKES));
    let found = support::wait_for(|| rows(&fx).len() == 2);
    assert!(found, "two takes were not created");
    let takes = fx.session.session.engine().unwrap().takes(&score).unwrap();
    assert_eq!(
        takes
            .iter()
            .map(|t| t.label.clone().unwrap())
            .collect::<Vec<_>>(),
        ["scale_g_major.m4a", "video_audio.mp4"]
    );
    let labels: Vec<_> = rows(&fx).iter().map(TakeRow::label).collect();
    assert_eq!(labels, ["scale_g_major.m4a", "video_audio.mp4"]);

    let second = wait_row(&fx, 1, "Queued", |r| r.text().contains(&tr("Queued")));
    let first = &rows(&fx)[0];
    assert!(
        first.text().contains(&tr("Analysing")) || first.text().contains(&tr("Queued")),
        "{}",
        first.text()
    );
    assert!(
        !second.progress_visible(),
        "only an analysing take shows progress"
    );

    let running = wait_row(&fx, 0, "Analysing", |r| r.progress_visible());
    assert!(running.text().contains(&tr("Analysing")));
    assert!((0.0..=1.0).contains(&running.progress_fraction()));

    let video = wait_analysed(&fx, 1);
    wait_analysed(&fx, 0);
    let text = video.text();
    assert!(
        text.contains(&tr("Only the audio of this video was used.")),
        "{text}"
    );
    let audio = rows(&fx)[0].text();
    assert!(
        !audio.contains(&tr("Only the audio of this video was used.")),
        "{audio}"
    );
    assert!(
        rows(&fx)
            .iter()
            .all(|r| !r.progress_visible() && !r.is_copying())
    );

    assert!(
        support::wait_for(|| page.overview().shows_report()),
        "the Overview follows the analyses"
    );
}

/// The row names the audio track that was used and why it was chosen.
fn track_and_reason() {
    let fx = Fixture::new();
    let score = good_score(&fx);
    fx.window
        .add_takes_paths(&[support::media("two_audio_tracks.mkv")]);

    let row = wait_row(&fx, 0, "the track used", |r| {
        r.text().contains("Audio track used")
    });
    let take = fx
        .session
        .session
        .engine()
        .unwrap()
        .takes(&score)
        .unwrap()
        .remove(0);
    let track = take.media.unwrap().audio_track.unwrap();
    let text = row.text();
    assert!(
        text.contains(&format!("stream {}", track.stream_index)),
        "{text}"
    );
    assert!(text.contains(&track.codec), "{text}");
    let reason = match track.selection_reason {
        SelectionReason::DefaultDisposition => "it is marked as the default track",
        SelectionReason::FirstAudioStream => "it is the first audio track",
    };
    assert!(text.contains(&format!("because {reason}")), "{text}");
}

/// Rejected files say why, and a replacement file completes the same take.
fn rejected_files() {
    let fx = Fixture::new();
    let score = good_score(&fx);
    let session = fx.session.session.clone();
    fx.window.add_takes_paths(&[
        support::media("corrupt.m4a"),
        support::media("video_only.mp4"),
    ]);

    let bad = tr("Recording not usable");
    let corrupt = wait_row(&fx, 0, "Recording not usable", |r| r.text().contains(&bad));
    let silent = wait_row(&fx, 1, "Recording not usable", |r| r.text().contains(&bad));
    assert!(
        corrupt.text().contains(
            &tr("“{file}” could not be decoded as audio or video.")
                .replace("{file}", "corrupt.m4a")
        ),
        "{}",
        corrupt.text()
    );
    assert!(
        silent.text().contains(
            &tr("“{file}” contains video but no audio track.").replace("{file}", "video_only.mp4")
        ),
        "{}",
        silent.text()
    );
    for row in [&corrupt, &silent] {
        assert_eq!(
            row.choose_button().label().unwrap(),
            tr("Choose Another File…")
        );
        assert!(row.choose_button().is_visible());
    }
    let takes = session.engine().unwrap().takes(&score).unwrap();
    assert!(takes.iter().all(|t| t.state == TakeState::Receiving));

    // The button asks its listener for a file; the chooser itself is the window's.
    let asked: Rc<RefCell<Vec<TakeId>>> = Rc::default();
    let standalone = ScorePage::new(session.clone(), &gtk::MenuButton::new());
    let log = asked.clone();
    standalone.connect_choose_another(move |take| log.borrow_mut().push(take));
    standalone.set_score(Some(score.clone()));
    standalone.take_rows()[0].choose_button().emit_clicked();
    assert_eq!(*asked.borrow(), [takes[0].id.clone()]);

    fx.window
        .retry_media_path(&takes[0].id, support::media("scale_g_major.m4a"));
    wait_row(&fx, 0, "a new attempt", |r| !r.text().contains(&bad));
    assert!(
        support::run_until(ANALYSIS, || {
            session.engine().unwrap().take(&takes[0].id).unwrap().state == TakeState::Complete
        }),
        "the retry did not complete the take"
    );
    let retried = session.engine().unwrap().takes(&score).unwrap();
    assert_eq!(retried.len(), 2, "the retry reuses the take");
    assert_eq!(retried[0].id, takes[0].id);
    assert!(!rows(&fx)[0].choose_button().is_visible());
    assert!(
        rows(&fx)[1].text().contains(&bad),
        "the other take is untouched"
    );
}

/// An incomplete take's row shows its state and the reason, and no figures.
fn incomplete_take() {
    let fx = Fixture::new();
    good_score(&fx);
    fx.window.add_takes_paths(&[support::media("corrupt.m4a")]);
    let row = wait_row(&fx, 0, "Recording not usable", |r| {
        r.text().contains(&tr("Recording not usable"))
    });
    let lines: Vec<String> = row.text().lines().map(str::to_string).collect();
    assert_eq!(lines.len(), 2, "only the state and why: {lines:?}");
    assert!(!row.progress_visible() && !row.is_copying());
    assert_eq!(lines[0], tr("Recording not usable"));
    assert!(
        !lines[0].chars().any(|c| c.is_ascii_digit()),
        "no figure on an incomplete take: {lines:?}"
    );
}

/// An inconsistent score refuses takes with its reason and adds none.
fn inconsistent_score() {
    let fx = Fixture::new();
    let score = fx.open_with_defaults(&support::score("bad_measure.musicxml"));
    let reason = takes_refusal(&score).unwrap();

    assert!(!fx.window.score_page().add_takes_button().is_sensitive());
    assert_eq!(
        fx.window
            .score_page()
            .add_takes_button()
            .tooltip_text()
            .unwrap(),
        reason
    );
    fx.window
        .add_takes_paths(&[support::media("scale_g_major.m4a")]);
    let dialog = wait_for_dialog(&fx.window);
    assert_eq!(dialog.body(), reason);
    click(&dialog, &tr("Close"));
    wait_for_no_dialog(&fx.window);

    support::settle();
    assert!(
        fx.session
            .session
            .engine()
            .unwrap()
            .takes(&score.id)
            .unwrap()
            .is_empty()
    );
    assert!(rows(&fx).is_empty());
    assert!(fx.window.score_page().takes_empty_text().contains(&reason));
}

/// A short silent recording is kept as a take that is not analysable, with its reason.
fn short_recording() {
    let fx = Fixture::new();
    let score = good_score(&fx);
    let dir = TempDir::new("short");
    let wav = dir.path().join("short.wav");
    silent_wav(&wav, 0.5);
    fx.window.add_takes_paths(&[wav]);

    let row = wait_analysed(&fx, 0);
    let lines: Vec<String> = row.text().lines().map(str::to_string).collect();
    assert_eq!(lines[0], tr("Not analysable"), "{lines:?}");
    assert!(
        lines.len() >= 2 && !lines[1].is_empty(),
        "the reason is shown: {lines:?}"
    );
    assert_eq!(
        fx.session
            .session
            .engine()
            .unwrap()
            .takes(&score)
            .unwrap()
            .len(),
        1
    );
}

/// The recording is only read: same sha256, same mtime, no new files.
fn user_file_untouched() {
    let fx = Fixture::new();
    good_score(&fx);
    let dir = TempDir::new("recordings");
    let file = dir.path().join("my take.m4a");
    fs::copy(support::media("scale_g_major.m4a"), &file).unwrap();
    let watch = support::Untouched::watch(dir.path());

    fx.window.add_takes_paths(std::slice::from_ref(&file));
    wait_analysed(&fx, 0);
    assert_eq!(rows(&fx)[0].label(), "my take.m4a");
    watch.assert_unchanged("adding the recording");
}

/// Closing the window asks first when takes exist, and never when only scores do.
fn quit_dialog() {
    // Scores alone never warn.
    let plain = Fixture::new();
    plain.open_with_defaults(&support::score("scale_g_major.musicxml"));
    plain.window.window().close();
    support::settle();
    assert!(!plain.window.window().is_visible());

    let fx = Fixture::new();
    let score = good_score(&fx);
    let session = fx.session.session.clone();
    session
        .add_takes(&score, &[support::media("scale_g_major.m4a")])
        .unwrap();
    let win = fx.window.window();
    win.close();
    let dialog = wait_for_dialog(&fx.window);
    assert!(
        win.is_visible(),
        "the window stays until the player decides"
    );
    assert_eq!(dialog.heading().unwrap(), tr("Quit?"));
    assert_eq!(dialog.default_response().as_deref(), Some("cancel"));
    assert_eq!(dialog.close_response(), "cancel");
    let loss =
        hindsight_app::present::loss::loss_summary(Some(&session.engine().unwrap()), 0).unwrap();
    assert_eq!(
        loss,
        LossSummary {
            takes: 1,
            ratings: 0,
            reports: 0,
            running_or_queued: loss.running_or_queued,
            recording: false
        }
    );
    assert_eq!(dialog.body(), loss.sentence());
    assert!(dialog.body().contains(&tr("{n} take").replace("{n}", "1")));

    // Ctrl+Q while the dialog is open does not stack another one.
    test_app().activate_action("quit", None);
    support::settle();

    click(&dialog, &tr("Cancel"));
    wait_for_no_dialog(&fx.window);
    assert!(win.is_visible());
    assert_eq!(
        session.engine().unwrap().takes(&score).unwrap().len(),
        1,
        "Cancel keeps everything"
    );

    test_app().activate_action("quit", None);
    let again = wait_for_dialog(&fx.window);
    click(&again, &tr("Cancel"));
    wait_for_no_dialog(&fx.window);

    win.close();
    let dialog = wait_for_dialog(&fx.window);
    click(&dialog, &tr("Quit"));
    assert!(
        support::wait_for(|| !win.is_visible()),
        "Quit closes the window"
    );
}

/// Activating a take row calls the window's take hook with that take.
fn row_activation() {
    let fx = Fixture::new();
    let score = good_score(&fx);
    let heard: Rc<RefCell<Vec<TakeId>>> = Rc::default();
    let log = heard.clone();
    fx.window
        .connect_take_activated(move |_, take| log.borrow_mut().push(take));
    fx.window.add_takes_paths(&[support::media("corrupt.m4a")]);
    let row = wait_row(&fx, 0, "a row", |_| true);
    ActionRowExt::activate(row.widget());
    let take = fx
        .session
        .session
        .engine()
        .unwrap()
        .takes(&score)
        .unwrap()
        .remove(0);
    assert_eq!(*heard.borrow(), [take.id]);
}

/// A take row opens the take page over the score page, with its shortcuts and actions.
fn row_opens_take_page() {
    let fx = Fixture::new();
    let score = good_score(&fx);
    fx.window
        .add_takes_paths(&[support::media("scale_g_major.m4a")]);
    wait_analysed(&fx, 0);
    let take = fx
        .session
        .session
        .engine()
        .unwrap()
        .takes(&score)
        .unwrap()
        .remove(0);
    let score_page = fx.window.score_page().page().clone();
    assert!(fx.window.take_page().is_none());

    ActionRowExt::activate(rows(&fx)[0].widget());
    let page = fx.window.take_page().expect("the take page is pushed");
    assert_eq!(
        fx.window.nav_view().visible_page().as_ref(),
        Some(page.page())
    );
    assert_eq!(
        fx.window.nav_view().previous_page(page.page()),
        Some(score_page)
    );
    assert!(support::wait_for(|| page.page().is_mapped()));
    assert_eq!(page.content(), crate::ui::take_page::Content::Report);

    // Ctrl+R does not depend on where focus is: it sat on the row of the page below.
    let global = page
        .page()
        .observe_controllers()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|c| c.downcast::<gtk::ShortcutController>().ok())
        .any(|c| c.scope() == gtk::ShortcutScope::Global && c.n_items() == 2);
    assert!(global, "no window-wide Ctrl+R and F9 shortcuts");

    // Alt+1 to Alt+3 belong to the score page: the pushed take page has one view.
    let below = fx.window.score_page().visible_view();
    for action in ["view-2", "view-3", "view-1"] {
        gio::prelude::ActionGroupExt::activate_action(fx.window.window(), action, None);
        assert_eq!(fx.window.score_page().visible_view(), below);
    }

    // Analyse Again from the pushed page, and the page follows the session until it is done.
    let engine = &fx.session.session.engine().unwrap();
    assert_eq!(engine.analyses(&take.id).unwrap().len(), 1);
    page.page()
        .activate_action("take.analyse-again", None)
        .unwrap();
    assert_eq!(engine.analyses(&take.id).unwrap().len(), 2);
    assert!(support::run_until(ANALYSIS, || {
        fx.session.session.polling.borrow().is_none()
            && engine
                .analyses(&take.id)
                .unwrap()
                .last()
                .is_some_and(|a| a.state == hindsight_core::AnalysisState::Succeeded)
    }));
    support::settle();
    assert_eq!(page.content(), crate::ui::take_page::Content::Report);
    assert_eq!(fx.session.session.report_records(&take.id).len(), 2);

    // Going back drops the page, and the score page is shown again.
    fx.window.nav_view().pop();
    assert!(support::wait_for(|| fx.window.take_page().is_none()));
    assert_eq!(
        fx.window.nav_view().visible_page().as_ref(),
        Some(fx.window.score_page().page())
    );
}

/// The take page of an incomplete take shows only its state, and closes with the score.
fn incomplete_take_page() {
    let fx = Fixture::new();
    let score = good_score(&fx);
    fx.window.add_takes_paths(&[support::media("corrupt.m4a")]);
    wait_row(&fx, 0, "a rejected recording", |r| {
        r.text().contains(&tr("Recording not usable"))
    });

    ActionRowExt::activate(rows(&fx)[0].widget());
    let page = fx.window.take_page().expect("the take page is pushed");
    assert_eq!(page.content(), crate::ui::take_page::Content::State);
    assert!(page.shown_report().is_none());
    assert_eq!(page.mark_count(), 0);
    assert!(!page.analyse_again_button().is_sensitive());
    let take = fx
        .session
        .session
        .engine()
        .unwrap()
        .takes(&score)
        .unwrap()
        .remove(0);
    assert!(fx.session.session.report_records(&take.id).is_empty());

    // Another score closes the page.
    fx.open_replacing(&support::score("other_piece.musicxml"));
    assert!(support::wait_for(|| fx.window.take_page().is_none()));
}

/// Copies and analyses that are on their way when the score is replaced report nothing into the
/// new score, and the new score takes its own takes as usual.
fn replace_while_attaching() {
    let fx = Fixture::new();
    let session = fx.session.session.clone();
    let first = good_score(&fx);
    fx.window.add_takes_paths(&[
        support::media("scale_g_major.m4a"),
        support::media("scale_g_major_restart.webm"),
        support::media("corrupt.m4a"),
    ]);
    let old = session.engine().unwrap().takes(&first).unwrap();
    assert_eq!(old.len(), 3);
    assert!(session.attaching(), "the copies are still on their way");
    let toast = fx.window.last_toast();

    let second = fx.open_replacing(&support::score("other_piece.musicxml"));
    assert!(support::wait_for(|| !session.attaching()));
    support::settle();

    for take in &old {
        assert!(session.media_failure(&take.id).is_none(), "a stale failure");
        assert!(
            session.report_records(&take.id).is_empty(),
            "a stale report"
        );
    }
    assert!(session.attach_queue.borrow().is_empty());
    assert!(session.polling.borrow().is_none());
    assert!(session.report_history.borrow().is_empty());
    assert_eq!(fx.window.last_toast(), toast);
    assert!(fx.window.window().visible_dialog().is_none());
    assert!(rows(&fx).is_empty());
    assert_eq!(session.loaded().unwrap().id, second.id);
    assert_eq!(session.loaded().unwrap().take_count, 0);

    fx.window
        .add_takes_paths(&[support::media("scale_g_major.m4a")]);
    wait_analysed(&fx, 0);
    assert_eq!(rows(&fx).len(), 1);
    assert_eq!(
        session.engine().unwrap().takes(&second.id).unwrap().len(),
        1
    );
}
