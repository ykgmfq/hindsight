//! Behaviour that the other UI tests cover only in part: the player's files stay untouched
//! through every file-adding flow (sha256, mtime, size, no new files), the written repeat
//! structure is drawn, the app answers at once while an analysis runs, the Quit? dialog names a
//! running analysis, and a file that changes while it is copied is refused.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gtk4 as gtk;
use hindsight_core::{ScoreId, TakeId, TakeState};
use hindsight_notation::{Glyph, Item};
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::import::{Fixture, click, wait_for_dialog, wait_for_no_dialog};
use crate::support::{self, TempDir, Untouched};
use crate::ui::score_page::{TakeRow, views};
use crate::ui::take_page::Content;
use crate::{Test, test_app};

/// Analyses run on a worker thread, so waits for them are long.
const ANALYSIS: Duration = Duration::from_secs(180);

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "walkthrough::scores_are_only_read_in_every_opening_scenario",
            scores_untouched,
        ),
        Test::new(
            "walkthrough::an_explicit_sidecar_that_is_invalid_adds_nothing",
            explicit_sidecar,
        ),
        Test::new(
            "walkthrough::recordings_are_only_read_in_every_take_scenario",
            recordings_untouched,
        ),
        Test::new(
            "walkthrough::repeat_barlines_and_ending_brackets_are_drawn",
            repeats_drawn,
        ),
        Test::new(
            "walkthrough::a_restart_is_drawn_and_listed_and_the_rest_is_aligned",
            restart_jump,
        ),
        Test::new(
            "walkthrough::the_score_fills_the_score_tab",
            score_fills_tab,
        ),
        Test::new(
            "walkthrough::the_app_answers_at_once_while_analysing",
            responsive_while_analysing,
        ),
        Test::new(
            "walkthrough::the_window_works_after_the_caller_drops_its_handle",
            window_outlives_its_handle,
        ),
        Test::new(
            "walkthrough::quit_names_a_running_analysis_and_cancel_keeps_it",
            quit_with_running_analysis,
        ),
        Test::new(
            "walkthrough::a_file_that_changes_while_copied_is_refused_and_retried",
            source_changes_while_copied,
        ),
    ]
}

/// A copy of a fixture the app may read, in a directory of the test's own.
fn copy_into(dir: &TempDir, from: &Path, name: &str) -> PathBuf {
    let to = dir.path().join(name);
    fs::copy(from, &to).unwrap();
    to
}

/// Dismisses the error dialog that is shown and returns its sentence.
fn error_sentence(fx: &Fixture) -> String {
    let dialog = wait_for_dialog(&fx.window);
    let body = dialog.body().to_string();
    click(&dialog, &tr("Close"));
    fx.finish();
    body
}

/// Opening scores of every kind leaves the files and their directory untouched.
fn scores_untouched() {
    let fx = Fixture::new();
    let dir = TempDir::new("walk-scores");
    let plain = copy_into(
        &dir,
        &support::score("scale_g_major.musicxml"),
        "g_major.musicxml",
    );
    let omr = copy_into(&dir, &support::score("omr_piece.mxl"), "omr_piece.mxl");
    copy_into(
        &dir,
        &support::score("omr_piece.omr.json"),
        "omr_piece.omr.json",
    );
    let bad = copy_into(
        &dir,
        &support::score("bad_measure.musicxml"),
        "bad_measure.musicxml",
    );
    let repeats = copy_into(
        &dir,
        &support::score("repeats_endings.musicxml"),
        "repeats_endings.musicxml",
    );
    let edited = copy_into(
        &dir,
        &support::score("scale_g_major_edited.musicxml"),
        "g_major_edited.musicxml",
    );
    let parts = copy_into(
        &dir,
        &support::score("ambiguous_parts.musicxml"),
        "ambiguous_parts.musicxml",
    );
    let broken = copy_into(&dir, &support::media("not_audio.flac"), "broken.musicxml");
    let watch = Untouched::watch(dir.path());

    fx.open_with_defaults(&plain);
    watch.assert_unchanged("scenario 1");

    fx.window.open_score_path(omr);
    fx.finish();
    assert_eq!(fx.scores().len(), 2);
    watch.assert_unchanged("scenario 2");

    fx.open_with_defaults(&bad);
    watch.assert_unchanged("scenario 3");

    fx.open_with_defaults(&repeats);
    watch.assert_unchanged("scenario 4");

    fx.window.open_score_path(plain.clone());
    click(&wait_for_dialog(&fx.window), &tr("Import"));
    fx.finish();
    assert_eq!(fx.scores().len(), 4, "the duplicate is not added");
    fx.open_with_defaults(&edited);
    watch.assert_unchanged("scenario 5");

    fx.window.open_score_path(broken);
    click(&wait_for_dialog(&fx.window), &tr("Import"));
    let sentence = error_sentence(&fx);
    assert!(sentence.contains("broken.musicxml"), "{sentence}");
    assert_eq!(fx.scores().len(), 5, "nothing was added");
    watch.assert_unchanged("scenario 7");

    fx.window.open_score_path(parts);
    click(&wait_for_dialog(&fx.window), &tr("Import"));
    let dialog = wait_for_dialog(&fx.window);
    assert_eq!(dialog.heading().unwrap(), tr("Which part should be used?"));
    click(&dialog, &tr("Import"));
    fx.finish();
    assert_eq!(fx.scores().len(), 6);
    watch.assert_unchanged("scenario 8");
}

/// The window reaches this path when the player answers the origin dialog with
/// **Add OMR sidecar…**: the chooser itself cannot be driven headless, the import after it can.
fn explicit_sidecar() {
    let fx = Fixture::new();
    let dir = TempDir::new("walk-sidecar");
    let omr = copy_into(&dir, &support::score("omr_piece.mxl"), "omr_piece.mxl");
    let bad = copy_into(
        &dir,
        &support::score("omr_bad.omr.json"),
        "omr_bad.omr.json",
    );
    let good = copy_into(
        &dir,
        &support::score("omr_piece.omr.json"),
        "omr_good.omr.json",
    );
    let watch = Untouched::watch(dir.path());
    let session = &fx.session.session;

    let mut pending = hindsight_app::present::import::PendingImport::new(&omr, true);
    pending.start();
    let reply = glib::MainContext::default().block_on(session.import_with(&mut pending, Some(bad)));
    let hindsight_app::session::ImportReply::Failed(sentence) = reply else {
        panic!("an invalid sidecar must fail: {reply:?}");
    };
    assert!(sentence.contains("omr_bad.omr.json"), "{sentence}");
    assert!(sentence.contains("is not valid"), "{sentence}");
    assert!(sentence.ends_with("Nothing was added."), "{sentence}");
    assert!(fx.scores().is_empty());
    watch.assert_unchanged("scenario 7, invalid sidecar");

    let mut pending = hindsight_app::present::import::PendingImport::new(&omr, true);
    pending.start();
    let reply =
        glib::MainContext::default().block_on(session.import_with(&mut pending, Some(good)));
    assert!(
        matches!(reply, hindsight_app::session::ImportReply::Imported(_)),
        "{reply:?}"
    );
    let score = &fx.scores()[0];
    assert_eq!(score.provenance.kind, hindsight_core::ProvenanceKind::Omr);
    watch.assert_unchanged("scenario 7, valid sidecar");
}

/// The take rows of the score page.
fn rows(fx: &Fixture) -> Vec<TakeRow> {
    fx.window.score_page().take_rows()
}

/// Selects the score in the list and waits until the score page shows it.
fn select(fx: &Fixture, score: &ScoreId) {
    fx.window.score_list().select(score);
    assert!(support::wait_for(|| {
        fx.window.score_page().score().as_ref() == Some(score)
    }));
}

/// Whether the row says how its take ended.
fn row_done(row: &TakeRow) -> bool {
    let text = row.text();
    [
        "Analysed",
        "Low confidence",
        "Not analysable",
        "Analysis failed",
        "Recording not usable",
    ]
    .iter()
    .any(|words| text.contains(&tr(words)))
}

/// Waits until `n` rows exist, every copy is finished and every row has reached an end state.
fn wait_settled(fx: &Fixture, n: usize) {
    let session = fx.session.session.clone();
    let done = support::run_until(ANALYSIS, || {
        let rows = rows(fx);
        rows.len() == n
            && !session.attaching()
            && session.polling.borrow().is_none()
            && rows.iter().all(row_done)
    });
    let text: Vec<_> = rows(fx).iter().map(TakeRow::text).collect();
    assert!(done, "the takes did not settle: {text:?}");
}

/// Adding recordings of every kind leaves the files and their directory untouched.
fn recordings_untouched() {
    let fx = Fixture::new();
    let scores = TempDir::new("walk-takes-scores");
    let dir = TempDir::new("walk-takes");
    let main = copy_into(
        &scores,
        &support::score("scale_g_major.musicxml"),
        "scale_g_major.musicxml",
    );
    let other = copy_into(
        &scores,
        &support::score("other_piece.musicxml"),
        "other_piece.musicxml",
    );
    let score_watch = Untouched::watch(scores.path());
    let main = fx.open_with_defaults(&main).id;
    let other = fx.open_with_defaults(&other).id;
    select(&fx, &main);

    let m4a = copy_into(
        &dir,
        &support::media("scale_g_major.m4a"),
        "scale_g_major.m4a",
    );
    let mp4 = copy_into(&dir, &support::media("video_audio.mp4"), "video_audio.mp4");
    let mkv = copy_into(
        &dir,
        &support::media("two_audio_tracks.mkv"),
        "two_audio_tracks.mkv",
    );
    let corrupt = copy_into(&dir, &support::media("corrupt.m4a"), "corrupt.m4a");
    let video_only = copy_into(&dir, &support::media("video_only.mp4"), "video_only.mp4");
    let restart = copy_into(
        &dir,
        &support::media("scale_g_major_restart.webm"),
        "scale_g_major_restart.webm",
    );
    let short = dir.path().join("short.wav");
    write_silent_wav(&short, 0.5);
    let watch = Untouched::watch(dir.path());

    fx.window.add_takes_paths(&[m4a.clone(), mp4]);
    wait_settled(&fx, 2);
    watch.assert_unchanged("scenario 9");

    fx.window.add_takes_paths(&[mkv]);
    wait_settled(&fx, 3);
    assert!(rows(&fx)[2].text().contains("Audio track used"));
    watch.assert_unchanged("scenario 10");

    fx.window.add_takes_paths(&[corrupt, video_only]);
    wait_settled(&fx, 5);
    let session = &fx.session.session;
    for take in session.engine.takes(&main).unwrap().iter().skip(3) {
        assert_eq!(take.state, TakeState::Receiving);
        assert!(
            session.engine.analyses(&take.id).unwrap().is_empty(),
            "a rejected file produces no analysis"
        );
        assert!(session.take_report(&take.id).unwrap().is_none());
        assert!(session.report_records(&take.id).is_empty());
    }
    let first_rejected = session.engine.takes(&main).unwrap()[3].id.clone();
    watch.assert_unchanged("scenario 11");
    fx.window.retry_media_path(&first_rejected, m4a);
    wait_settled(&fx, 5);
    watch.assert_unchanged("scenario 11, Choose Another File");

    fx.window.add_takes_paths(&[short]);
    wait_settled(&fx, 6);
    assert!(rows(&fx)[5].text().contains(&tr("Not analysable")));
    watch.assert_unchanged("scenario 12");

    fx.window.add_takes_paths(&[restart]);
    wait_settled(&fx, 7);
    watch.assert_unchanged("scenario 16");

    select(&fx, &other);
    fx.window
        .add_takes_paths(&[dir.path().join("scale_g_major.m4a")]);
    wait_settled(&fx, 1);
    assert!(rows(&fx)[0].text().contains(&tr("Low confidence")));
    watch.assert_unchanged("scenario 17");
    score_watch.assert_unchanged("the scores while takes were added");
}

/// Writes a mono 16-bit WAV file of silence that lasts `seconds`.
fn write_silent_wav(path: &Path, seconds: f64) {
    let rate = 44_100u32;
    let data_len = (f64::from(rate) * seconds) as u32 * 2;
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

/// The canvas is as tall as the whole layout, so the page scrolls and the canvas does not.
fn score_fills_tab() {
    let fx = Fixture::new();
    fx.open_with_defaults(&support::score("suite_prelude.musicxml"));
    let canvas = fx.window.score_page().canvas().clone();
    let fills = || {
        canvas
            .layout()
            .is_some_and(|l| l.systems.len() > 1 && canvas.height() as f32 >= l.height.floor())
    };
    assert!(
        support::wait_for(fills),
        "the canvas is {} px tall for a layout of {:?} px",
        canvas.height(),
        canvas.layout().map(|l| l.height)
    );
}

/// Repeat dots and ending numbers are drawn for a score with repeats and not for a plain one.
fn repeats_drawn() {
    let fx = Fixture::new();
    let plain = fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    let layout_of = |fx: &Fixture| {
        assert!(support::wait_for(|| {
            fx.window.score_page().canvas().layout().is_some()
        }));
        fx.window.score_page().canvas().layout().unwrap()
    };
    let items = |layout: &hindsight_notation::Layout| -> Vec<Item> {
        layout
            .systems
            .iter()
            .flat_map(|s| s.items.clone())
            .collect()
    };
    let dots = |items: &[Item]| {
        items
            .iter()
            .filter(|i| {
                matches!(
                    i,
                    Item::Glyph {
                        glyph: Glyph::RepeatDot,
                        ..
                    }
                )
            })
            .count()
    };
    let numbers = |items: &[Item]| -> Vec<String> {
        items
            .iter()
            .filter_map(|i| match i {
                Item::Text { text, .. } if text.ends_with('.') => Some(text.clone()),
                _ => None,
            })
            .collect()
    };

    let none = items(&layout_of(&fx));
    assert_eq!(dots(&none), 0, "a plain scale has no repeat dots");
    assert!(numbers(&none).is_empty());

    let repeats = fx.open_with_defaults(&support::score("repeats_endings.musicxml"));
    assert_ne!(plain.id, repeats.id);
    let drawn = items(&layout_of(&fx));
    assert!(
        dots(&drawn) >= 4,
        "a start and an end repeat: {}",
        dots(&drawn)
    );
    let numbers = numbers(&drawn);
    assert!(
        numbers.contains(&"1.".to_string()) && numbers.contains(&"2.".to_string()),
        "both endings are numbered: {numbers:?}"
    );
}

/// A restart is drawn on the notation and listed in the summary, and the rest is aligned.
fn restart_jump() {
    let s = crate::report::analysed("scale_g_major.musicxml", "scale_g_major_restart.webm");
    let report = s.report();
    let restart = report
        .jumps
        .iter()
        .find(|j| j.kind == hindsight_core::JumpKind::Restart)
        .expect("the take restarts");

    let notation = s.session().notation(&s.score).unwrap();
    let drawn = hindsight_app::present::marks::marks(
        &report,
        &notation,
        hindsight_app::present::marks::OccurrenceChoice::Latest,
    );
    let label = tr("Restart to m. {to}").replace("{to}", &restart.to_measure_number);
    assert!(
        drawn
            .iter()
            .any(|m| matches!(m, hindsight_notation::Mark::Jump { label: l, .. } if *l == label)),
        "no jump mark labelled {label:?}"
    );
    assert_eq!(s.page.mark_count(), drawn.len());

    let jumps = s
        .page
        .summary_sections()
        .into_iter()
        .find(|g| g.title == tr("Jumps"))
        .expect("the Jumps section");
    let listed = tr("Restart from m. {from} to m. {to}")
        .replace("{from}", &restart.from_measure_number)
        .replace("{to}", &restart.to_measure_number);
    assert!(jumps.rows.iter().any(|(t, _)| *t == listed), "{jumps:?}");

    let aligned = report
        .notes
        .iter()
        .filter(|n| n.deviation_cents.is_some())
        .count();
    assert!(aligned > 0, "the rest of the take is aligned");
}

/// The slowest answer the player may wait for.
const BUDGET: Duration = Duration::from_millis(100);

/// How long `done` takes to hold, failing with `what` after five seconds.
fn timed(what: &str, done: impl FnMut() -> bool) -> Duration {
    let start = Instant::now();
    assert!(support::run_until(Duration::from_secs(5), done), "{what}");
    start.elapsed()
}

/// Switching scores, scrolling and opening a take answer within the budget during an analysis.
fn responsive_while_analysing() {
    let fx = Fixture::new();
    let good = fx
        .open_with_defaults(&support::score("scale_g_major.musicxml"))
        .id;
    let etude = fx
        .open_with_defaults(&support::score("suite_prelude.musicxml"))
        .id;
    select(&fx, &good);
    fx.window
        .add_takes_paths(&[support::media("scale_g_major.m4a")]);
    let found = support::run_until(ANALYSIS, || {
        rows(&fx).first().is_some_and(TakeRow::progress_visible)
    });
    assert!(found, "the analysis never showed progress");
    let page = fx.window.score_page();
    let mut waits = Vec::new();

    page.show_view(views::SCORE);
    let laid_out = page.canvas().layout_count();
    waits.push((
        "switch to the other score",
        timed("the score did not switch", || {
            fx.window.score_list().select(&etude);
            page.score().as_ref() == Some(&etude) && page.canvas().layout_count() > laid_out
        }),
    ));

    // The page scrolls as a whole; the canvas's own scroller only guards wide measures.
    let mut scroller = None;
    let mut up = page.canvas().parent();
    while let Some(widget) = up {
        if let Some(found) = widget.downcast_ref::<gtk::ScrolledWindow>() {
            scroller = Some(found.clone());
        }
        up = widget.parent();
    }
    let adjustment = scroller.expect("the score page scrolls").vadjustment();
    let target = (adjustment.upper() - adjustment.page_size()) / 2.0;
    assert!(target > 0.0, "the score does not scroll in this window");
    let clock = page
        .canvas()
        .frame_clock()
        .expect("a mapped widget has a frame clock");
    let frame = clock.frame_counter();
    adjustment.set_value(target);
    waits.push((
        "scroll the score",
        timed("no frame followed the scroll", || {
            clock.frame_counter() > frame
        }),
    ));
    assert!(adjustment.value() > 0.0);

    let laid_out = page.canvas().layout_count();
    waits.push((
        "switch back",
        timed("the score did not switch back", || {
            fx.window.score_list().select(&good);
            page.score().as_ref() == Some(&good) && page.canvas().layout_count() > laid_out
        }),
    ));

    page.show_view(views::TAKES);
    support::settle();
    let row = rows(&fx).remove(0);
    waits.push((
        "open the take",
        timed("the take page did not open", || {
            if fx.window.take_page().is_none() {
                ActionRowExt::activate(row.widget());
            }
            fx.window.take_page().is_some_and(|p| p.page().is_mapped())
        }),
    ));

    let take_page = fx.window.take_page().unwrap();
    assert_eq!(
        take_page.content(),
        Content::State,
        "the analysis was still running, so the measurements were taken under load"
    );
    assert!(take_page.shown_report().is_none());
    for (what, took) in &waits {
        assert!(
            *took < BUDGET,
            "{what} took {took:?}, the limit is {BUDGET:?}"
        );
    }
}

/// The binary presents the window and drops its handle, as `main` does.
fn window_outlives_its_handle() {
    let session = support::TestSession::new();
    let window = crate::ui::window::Window::new(&test_app(), session.session.clone());
    window.present();
    let gtk_window = window.window().clone();
    drop(window);
    assert!(support::wait_for(|| gtk_window.is_mapped()));

    gtk::prelude::WidgetExt::activate_action(&gtk_window, "win.shortcuts", None).unwrap();
    support::settle();
    assert!(
        gtk::Window::list_toplevels()
            .iter()
            .any(|w| w.is::<gtk::ShortcutsWindow>()),
        "Ctrl+? does nothing once the handle is gone"
    );

    gtk_window.close();
    support::settle();
    assert!(!gtk_window.is_visible());
}

/// The Quit? dialog names a running analysis, and Cancel keeps it.
fn quit_with_running_analysis() {
    let fx = Fixture::new();
    let score = fx
        .open_with_defaults(&support::score("scale_g_major.musicxml"))
        .id;
    select(&fx, &score);
    fx.window
        .add_takes_paths(&[support::media("scale_g_major.m4a")]);
    assert!(
        support::run_until(ANALYSIS, || {
            rows(&fx).first().is_some_and(TakeRow::progress_visible)
        }),
        "the analysis never showed progress"
    );
    let win = fx.window.window();

    test_app().activate_action("quit", None);
    let dialog = wait_for_dialog(&fx.window);
    let running = tr("{n} analysis is still running and will stop.").replace("{n}", "1");
    assert!(dialog.body().contains(&running), "{}", dialog.body());
    assert_eq!(dialog.default_response().as_deref(), Some("cancel"));
    click(&dialog, &tr("Cancel"));
    wait_for_no_dialog(&fx.window);
    assert!(win.is_visible());
    let session = &fx.session.session;
    assert_eq!(session.engine.takes(&score).unwrap().len(), 1);

    wait_settled(&fx, 1);
    assert!(rows(&fx)[0].text().contains(&tr("Analysed")));
    assert_eq!(
        session
            .engine
            .analyses(&rows(&fx)[0].id().clone())
            .unwrap()
            .len(),
        1,
        "Cancel kept the analysis"
    );
}

/// A file that changes while it is copied is refused, and the same file works once it is stable.
fn source_changes_while_copied() {
    let fx = Fixture::new();
    let score = fx
        .open_with_defaults(&support::score("scale_g_major.musicxml"))
        .id;
    select(&fx, &score);
    let dir = TempDir::new("walk-growing");
    let file = dir.path().join("growing.wav");
    write_silent_wav(&file, 30.0);

    // The recorder is still writing while the app copies.
    let stop = Arc::new(AtomicBool::new(false));
    let writer = {
        let (stop, file) = (stop.clone(), file.clone());
        std::thread::spawn(move || {
            use std::io::Write;
            let mut f = fs::OpenOptions::new().append(true).open(file).unwrap();
            while !stop.load(Ordering::Relaxed) {
                f.write_all(&[0u8; 512]).unwrap();
                std::thread::sleep(Duration::from_micros(100));
            }
        })
    };
    fx.window.add_takes_paths(std::slice::from_ref(&file));
    let rejected = tr("Recording not usable");
    let found = support::run_until(ANALYSIS, || {
        rows(&fx)
            .first()
            .is_some_and(|r| r.text().contains(&rejected))
    });
    stop.store(true, Ordering::Relaxed);
    writer.join().unwrap();
    assert!(
        found,
        "{:?}",
        rows(&fx).iter().map(TakeRow::text).collect::<Vec<_>>()
    );

    let text = rows(&fx)[0].text();
    let sentence = tr(
        "“{file}” changed while it was being copied. If it is still being written, try again when it is finished.",
    )
    .replace("{file}", "growing.wav");
    assert!(text.contains(&sentence), "{text}");
    assert!(rows(&fx)[0].choose_button().is_visible());
    let take: TakeId = rows(&fx)[0].id().clone();
    let state = fx.session.session.engine.take(&take).unwrap();
    assert_eq!(state.state, TakeState::Receiving);
    assert!(state.media.is_none());

    // Once the file has stopped changing the same file works.
    fx.window.retry_media_path(&take, file);
    wait_settled(&fx, 1);
    assert!(rows(&fx)[0].text().contains(&tr("Not analysable")));
}
