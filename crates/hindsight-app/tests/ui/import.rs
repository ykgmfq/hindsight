//! Opening scores through the window: the dialogs, the score page and the error sentences.
//! The file chooser cannot be driven headless, so tests start the flow after it, with the path.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gtk4 as gtk;
use hindsight_app::session::{ImportReply, takes_refusal};
use hindsight_core::{AnalysisState, DeclaredProvenance, ReviewStatus, ScoreSummary};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::support::{self, TempDir, TestSession};
use crate::ui::score_page::views;
use crate::ui::window::{Window, actions};
use crate::{Test, test_app};

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "import::origin_dialog_defaults_then_the_score_appears",
            origin_defaults_then_import,
        ),
        Test::new(
            "import::cancelling_the_origin_dialog_adds_nothing",
            origin_cancel,
        ),
        Test::new(
            "import::sidecar_skips_the_origin_dialog",
            sidecar_skips_dialog,
        ),
        Test::new(
            "import::inconsistent_score_lists_issues_and_refuses_takes",
            inconsistent_score,
        ),
        Test::new(
            "import::playing_order_is_shown_beside_the_written_structure",
            playing_order,
        ),
        Test::new(
            "import::already_loaded_toasts_and_a_changed_file_replaces",
            already_loaded_and_changed,
        ),
        Test::new(
            "import::replace_score_dialog_guards_takes_and_cancel_keeps_the_page",
            replace_dialog,
        ),
        Test::new(
            "import::replace_score_dialog_names_a_running_analysis",
            replace_names_running_analysis,
        ),
        Test::new(
            "import::a_failed_open_leaves_the_loaded_score_and_its_takes",
            failed_open_keeps_page,
        ),
        Test::new(
            "import::review_status_changes_everywhere_but_earlier_reports",
            review_status,
        ),
        Test::new(
            "import::invalid_files_give_sentences_and_add_nothing",
            invalid_files,
        ),
        Test::new("import::choose_part_lists_the_engine_parts", choose_part),
        Test::new("import::score_files_are_only_read", score_files_untouched),
        Test::new(
            "import::view_actions_switch_pages_and_shortcuts_open",
            view_actions,
        ),
        Test::new(
            "import::switcher_moves_to_the_bottom_bar_when_narrow",
            switcher_placement,
        ),
    ]
}

/// A window over a real engine.
pub struct Fixture {
    pub window: Window,
    pub session: TestSession,
}

impl Fixture {
    /// Opens a mapped window over a fresh session.
    pub fn new() -> Fixture {
        let session = TestSession::new();
        let window = Window::new(&test_app(), session.session.clone());
        window.window().set_default_size(1000, 700);
        window.present();
        assert!(
            support::wait_for(|| window.window().is_mapped() && window.empty_state().width() > 0),
            "the window did not map"
        );
        Fixture { window, session }
    }

    /// Opens a score with the Score Origin dialog confirmed as it stands. A loaded score that has
    /// takes would ask first, so tests of that use [`Fixture::open_replacing`].
    pub fn open_with_defaults(&self, path: &Path) -> ScoreSummary {
        let before = self.session.session.loaded();
        self.window.open_score_path(path.to_path_buf());
        let dialog = wait_for_dialog(&self.window);
        click(&dialog, &tr("Import"));
        self.finish();
        let loaded = self
            .session
            .session
            .loaded()
            .expect("the score was not loaded");
        if let Some(before) = before {
            assert_ne!(before.id, loaded.id, "the score was not replaced");
        }
        loaded
    }

    /// Opens a score over one that has takes and confirms Replace Score?.
    pub fn open_replacing(&self, path: &Path) -> ScoreSummary {
        let before = self.session.session.loaded().expect("a loaded score");
        self.window.open_score_path(path.to_path_buf());
        click(&wait_for_dialog(&self.window), &tr("Import"));
        click(&wait_for_dialog(&self.window), &tr("Replace"));
        self.finish();
        let loaded = self
            .session
            .session
            .loaded()
            .expect("the score was not loaded");
        assert_ne!(before.id, loaded.id, "the score was not replaced");
        loaded
    }

    /// The score the session holds: none or one.
    pub fn scores(&self) -> Vec<ScoreSummary> {
        self.session.session.scores().unwrap().to_vec()
    }

    /// Waits until the import flow is done and its dialogs are gone.
    pub fn finish(&self) {
        assert!(
            support::wait_for(|| !self.window.import_running()),
            "the import did not finish"
        );
        wait_for_no_dialog(&self.window);
    }
}

/// Every widget below `root`, `root` first.
pub fn descendants(root: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut out = vec![root.clone()];
    let mut next = 0;
    while next < out.len() {
        let mut child = out[next].first_child();
        next += 1;
        while let Some(c) = child {
            child = c.next_sibling();
            out.push(c);
        }
    }
    out
}

/// The alert dialog the window shows, once there is one.
pub fn wait_for_dialog(window: &Window) -> adw::AlertDialog {
    let found = support::wait_for(|| {
        window
            .window()
            .visible_dialog()
            .is_some_and(|d| d.is::<adw::AlertDialog>())
    });
    assert!(found, "no dialog appeared");
    window
        .window()
        .visible_dialog()
        .and_then(|d| d.downcast::<adw::AlertDialog>().ok())
        .unwrap()
}

/// Waits until the window shows no dialog.
pub fn wait_for_no_dialog(window: &Window) {
    assert!(
        support::wait_for(|| window.window().visible_dialog().is_none()),
        "a dialog stayed open"
    );
    // The flow that awaited the dialog resumes a moment after it closes.
    support::settle();
}

/// Presses the response button with `label`, as the player would.
pub fn click(dialog: &adw::AlertDialog, label: &str) {
    let button = descendants(dialog.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.label().as_deref() == Some(label))
        .unwrap_or_else(|| panic!("no button {label:?} in the dialog"));
    button.emit_clicked();
}

/// Every check button below `root`.
pub fn check_buttons(root: &impl IsA<gtk::Widget>) -> Vec<gtk::CheckButton> {
    descendants(root.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
        .collect()
}

/// A copy of the fixtures a test may let the app read, in a directory of its own.
fn copy_into(dir: &TempDir, from: &Path, name: &str) -> PathBuf {
    let to = dir.path().join(name);
    fs::copy(from, &to).unwrap();
    to
}

/// The Score Origin dialog opens with its defaults, and importing then adds the score.
fn origin_defaults_then_import() {
    let fx = Fixture::new();
    fx.window
        .open_score_path(support::score("scale_g_major.musicxml"));
    let dialog = wait_for_dialog(&fx.window);

    assert_eq!(
        dialog.heading().unwrap(),
        tr("Where does this score come from?")
    );
    assert_eq!(dialog.default_response().as_deref(), Some("import"));
    assert_eq!(dialog.close_response(), "cancel");
    let buttons = check_buttons(&dialog.extra_child().unwrap());
    let active: Vec<_> = buttons
        .iter()
        .filter(|b| b.is_active())
        .map(|b| b.label().unwrap().to_string())
        .collect();
    assert_eq!(active, [tr("Written by hand"), tr("Unreviewed")]);
    assert!(fx.scores().is_empty(), "nothing is added before Import");

    click(&dialog, &tr("Import"));
    fx.finish();

    let scores = fx.scores();
    assert_eq!(scores.len(), 1);
    let score = &scores[0];
    assert_eq!(
        score.provenance.kind,
        hindsight_core::ProvenanceKind::HandAuthored
    );
    assert_eq!(score.review_status, ReviewStatus::Unreviewed);

    assert!(!fx.window.shows_empty_state());
    let page = fx.window.score_page();
    assert_eq!(page.score(), Some(score.id.clone()));
    assert_eq!(page.header_title().label(), score.title);
    assert_eq!(page.header_badge().label(), tr("Unreviewed"));
    assert_eq!(page.review_badge().label(), tr("Unreviewed"));
    assert_eq!(page.origin_row().subtitle().unwrap(), tr("Written by hand"));
    assert!(
        support::wait_for(|| page.canvas().layout().is_some()),
        "the notation was not laid out"
    );
    assert_eq!(
        page.open_button().action_name().as_deref(),
        Some("win.open-score")
    );
    assert!(
        page.open_button().is_mapped(),
        "Open Score… is in the page's header"
    );
}

/// Cancelling the Score Origin dialog adds nothing.
fn origin_cancel() {
    let fx = Fixture::new();
    fx.window
        .open_score_path(support::score("scale_g_major.musicxml"));
    let dialog = wait_for_dialog(&fx.window);
    let buttons = check_buttons(&dialog.extra_child().unwrap());
    buttons[1].set_active(true);
    click(&dialog, &tr("Cancel"));
    fx.finish();
    assert!(fx.scores().is_empty());
    assert!(fx.window.shows_empty_state());
}

/// A score with a sidecar declares its origin, so the dialog is skipped.
fn sidecar_skips_dialog() {
    let fx = Fixture::new();
    fx.window.open_score_path(support::score("omr_piece.mxl"));
    assert!(support::wait_for(|| !fx.window.import_running()));
    assert!(
        fx.window.window().visible_dialog().is_none(),
        "a sidecar declares the origin, so nothing is asked"
    );
    let scores = fx.scores();
    assert_eq!(scores.len(), 1);
    let provenance = &scores[0].provenance;
    assert_eq!(provenance.kind, hindsight_core::ProvenanceKind::Omr);
    assert_eq!(scores[0].review_status, ReviewStatus::Unreviewed);

    let page = fx.window.score_page();
    let origin = page.origin_row().subtitle().unwrap().to_string();
    assert!(
        origin.contains(&tr("Optical music recognition")),
        "{origin}"
    );
    assert!(
        origin.contains(provenance.omr_tool.as_deref().unwrap()),
        "{origin}"
    );
    assert!(
        origin.contains(provenance.omr_tool_version.as_deref().unwrap()),
        "{origin}"
    );
    assert_eq!(page.header_badge().label(), tr("Unreviewed"));
}

/// An inconsistent score lists its issues and refuses takes until another score is opened.
fn inconsistent_score() {
    let fx = Fixture::new();
    let score = fx.open_with_defaults(&support::score("bad_measure.musicxml"));
    assert!(!score.consistency.consistent);
    let page = fx.window.score_page();

    assert!(page.consistency_banner().is_revealed());
    let reason = takes_refusal(&score).expect("the score refuses takes");
    assert!(page.consistency_banner().title().contains(&reason));
    let rows = page.issue_rows();
    assert_eq!(rows.len(), score.consistency.issues.len());
    for (row, issue) in rows.iter().zip(&score.consistency.issues) {
        let text = format!("{} {}", row.title(), row.subtitle().unwrap());
        for part in [
            &issue.measure_number,
            &issue.voice,
            &issue.expected_length.to_string(),
            &issue.actual_length.to_string(),
        ] {
            assert!(text.contains(part.as_str()), "{text:?} lacks {part:?}");
        }
    }

    let button = page.add_takes_button();
    assert_eq!(button.label().unwrap(), tr("Add Takes…"));
    assert!(!button.is_sensitive(), "Add Takes… must be disabled");
    assert_eq!(button.tooltip_text().unwrap(), reason);
    assert!(!page.accepts_takes());

    let good = fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    assert_eq!(page.score(), Some(good.id.clone()));
    assert!(page.add_takes_button().is_sensitive());
    assert!(!page.consistency_banner().is_revealed());
    assert!(page.issue_rows().is_empty());
}

/// The playing order differs from the written structure for a score with repeats.
fn playing_order() {
    let fx = Fixture::new();
    let page = fx.window.score_page();
    fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    assert_eq!(
        page.playing_order_row().subtitle().unwrap(),
        tr("As written, with no repeats or jumps")
    );

    let repeats = fx.open_with_defaults(&support::score("repeats_endings.musicxml"));
    assert_eq!(page.score(), Some(repeats.id.clone()));

    let score = fx.session.session.score(&repeats.id).unwrap();
    let unfolded = score.unfolded.as_ref().unwrap();
    assert!(
        unfolded.measure_order.len() > repeats.measure_count,
        "the fixture plays some measures twice"
    );
    let order = page.playing_order_row().subtitle().unwrap().to_string();
    let written = page.structure_row().subtitle().unwrap().to_string();
    assert!(
        order.starts_with(&tr("Measures {runs}").replace("{runs}", "")),
        "{order}"
    );
    assert!(
        written.contains(&repeats.measure_count.to_string()),
        "{written}"
    );
    assert_ne!(order, written);
}

/// The loaded file says so and changes nothing; a changed file with the same title replaces it,
/// with no question while there are no takes and no name-clash warning.
fn already_loaded_and_changed() {
    let fx = Fixture::new();
    let first = fx.open_with_defaults(&support::score("scale_g_major.musicxml"));

    fx.window
        .open_score_path(support::score("scale_g_major.musicxml"));
    click(&wait_for_dialog(&fx.window), &tr("Import"));
    fx.finish();
    assert_eq!(
        fx.window.last_toast(),
        Some(tr("This score is already loaded"))
    );
    assert_eq!(fx.session.session.loaded().unwrap().id, first.id);
    assert_eq!(fx.session.session.generation(), 1);

    let edited = fx.open_with_defaults(&support::score("scale_g_major_edited.musicxml"));
    assert_eq!(
        fx.scores().len(),
        1,
        "there is one loaded score, never a list"
    );
    assert_eq!(edited.title, first.title);
    assert_eq!(fx.window.score_page().score(), Some(edited.id.clone()));
    assert!(edited.warnings.iter().all(|w| w.code != "name_conflict"));
}

/// Opens `path` over a loaded score that has one analysed take, and answers Replace Score? by
/// pressing `answer`. Returns the dialog's body.
fn replace_answered(fx: &Fixture, path: &Path, answer: &str) -> String {
    fx.window.open_score_path(path.to_path_buf());
    click(&wait_for_dialog(&fx.window), &tr("Import"));
    let dialog = wait_for_dialog(&fx.window);
    assert_eq!(dialog.heading().unwrap(), tr("Replace Score?"));
    assert_eq!(dialog.default_response().as_deref(), Some("cancel"));
    assert_eq!(dialog.close_response(), "cancel");
    let body = dialog.body().to_string();
    click(&dialog, &tr(answer));
    fx.finish();
    body
}

/// Replace Score? names what is lost, Cancel keeps the page as it was and Replace swaps it.
fn replace_dialog() {
    let fx = Fixture::new();
    let session = &fx.session.session;
    let first = fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    let take = session
        .add_takes(&first.id, &[support::media("scale_g_major.m4a")])
        .unwrap()
        .remove(0);
    assert!(
        support::run_until(Duration::from_secs(120), || {
            session
                .engine()
                .unwrap()
                .analyses(&take.id)
                .unwrap()
                .last()
                .is_some_and(|a| a.state == AnalysisState::Succeeded)
        }),
        "the analysis did not finish"
    );
    support::wait_for(|| session.polling.borrow().is_none());
    session.refresh();
    assert_eq!(session.report_records(&take.id).len(), 1);
    let generation = session.generation();
    let page = fx.window.score_page();
    assert_eq!(page.take_rows().len(), 1);

    let body = replace_answered(&fx, &support::score("bad_measure.musicxml"), "Cancel");
    assert_eq!(body, "1 take and 1 report will be lost.");
    assert_eq!(session.loaded().unwrap().id, first.id);
    assert_eq!(session.generation(), generation);
    assert_eq!(page.score(), Some(first.id.clone()));
    assert_eq!(page.take_rows().len(), 1);
    assert_eq!(session.report_records(&take.id).len(), 1);
    assert!(session.engine().unwrap().take(&take.id).is_ok());

    replace_answered(&fx, &support::score("bad_measure.musicxml"), "Replace");
    let new = session.loaded().unwrap();
    assert_ne!(new.id, first.id);
    assert_eq!(session.generation(), generation + 1);
    assert_eq!(page.score(), Some(new.id.clone()));
    assert_eq!(page.header_title().label(), new.title);
    assert!(page.take_rows().is_empty());
    assert!(session.report_records(&take.id).is_empty());
    assert!(session.engine().unwrap().take(&take.id).is_err());
    assert!(fx.window.take_page().is_none());
}

/// A running analysis is named in the dialog, and nothing of it shows after Replace.
fn replace_names_running_analysis() {
    let fx = Fixture::new();
    let session = &fx.session.session;
    let first = fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    fx.window
        .add_takes_paths(&[support::media("scale_g_major.m4a")]);
    assert!(
        support::run_until(Duration::from_secs(120), || {
            fx.window
                .score_page()
                .take_rows()
                .first()
                .is_some_and(|r| r.progress_visible())
        }),
        "the analysis never showed progress"
    );

    fx.window
        .open_score_path(support::score("bad_measure.musicxml"));
    click(&wait_for_dialog(&fx.window), &tr("Import"));
    let dialog = wait_for_dialog(&fx.window);
    let running = tr("{n} analysis is still running and will stop.").replace("{n}", "1");
    assert!(dialog.body().contains(&running), "{}", dialog.body());
    click(&dialog, &tr("Replace"));
    fx.finish();

    let new = session.loaded().unwrap();
    assert_ne!(new.id, first.id);
    support::settle();
    assert!(
        session.polling.borrow().is_none(),
        "the old analysis is not polled"
    );
    assert!(fx.window.score_page().take_rows().is_empty());
    assert_eq!(session.loaded().unwrap().take_count, 0);
}

/// A file that cannot be opened leaves the loaded score, its page and its takes alone.
fn failed_open_keeps_page() {
    let fx = Fixture::new();
    let session = &fx.session.session;
    let first = fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    fx.window
        .add_takes_paths(&[support::media("scale_g_major.m4a")]);
    let generation = session.generation();

    let dir = TempDir::new("broken-open");
    let broken = dir.path().join("broken.musicxml");
    fs::write(&broken, "this is not xml").unwrap();
    fx.window.open_score_path(broken);
    click(&wait_for_dialog(&fx.window), &tr("Import"));
    let error = wait_for_error(&fx);
    assert!(error.contains("broken.musicxml"), "{error}");

    assert_eq!(session.loaded().unwrap().id, first.id);
    assert_eq!(session.generation(), generation);
    assert_eq!(fx.window.score_page().score(), Some(first.id.clone()));
    assert_eq!(fx.window.score_page().take_rows().len(), 1);
    assert_eq!(session.engine().unwrap().takes(&first.id).unwrap().len(), 1);
}

/// Changing the review status updates every place that shows it, but not earlier reports.
fn review_status() {
    let fx = Fixture::new();
    let score = fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    let session = &fx.session.session;

    let take = session
        .add_takes(&score.id, &[support::media("scale_g_major.m4a")])
        .unwrap()
        .remove(0);
    assert!(
        support::run_until(Duration::from_secs(120), || {
            session
                .engine()
                .unwrap()
                .analyses(&take.id)
                .unwrap()
                .last()
                .is_some_and(|a| a.state == AnalysisState::Succeeded)
        }),
        "the analysis did not finish"
    );
    session.refresh();
    let earlier = session.take_report(&take.id).unwrap().expect("a report");
    assert_eq!(earlier.common.score_review_status, ReviewStatus::Unreviewed);

    let page = fx.window.score_page();
    ActionRowExt::activate(page.review_row());
    let dialog = wait_for_dialog(&fx.window);
    assert_eq!(dialog.heading().unwrap(), tr("Change Review Status"));
    let buttons = check_buttons(&dialog.extra_child().unwrap());
    assert!(buttons[0].is_active());
    buttons[1].set_active(true);
    click(&dialog, &tr("Change"));
    wait_for_no_dialog(&fx.window);
    assert!(support::wait_for(|| {
        session.summary(&score.id).unwrap().review_status == ReviewStatus::Checked
    }));

    assert_eq!(
        session.summary(&score.id).unwrap().review_status,
        ReviewStatus::Checked
    );
    assert_eq!(page.header_badge().label(), tr("Checked"));
    assert_eq!(page.review_badge().label(), tr("Checked"));

    let kept = session.report_by_id(&earlier.common.id).unwrap();
    assert_eq!(kept.common.score_review_status, ReviewStatus::Unreviewed);
    assert_eq!(session.report_records(&take.id).len(), 1);

    // Cancel leaves the status alone.
    ActionRowExt::activate(page.review_row());
    let dialog = wait_for_dialog(&fx.window);
    click(&dialog, &tr("Cancel"));
    wait_for_no_dialog(&fx.window);
    assert_eq!(
        session.summary(&score.id).unwrap().review_status,
        ReviewStatus::Checked
    );
}

/// Invalid score files give an error sentence and add nothing.
fn invalid_files() {
    let fx = Fixture::new();
    let dir = TempDir::new("invalid");

    let broken = dir.path().join("broken.musicxml");
    fs::write(&broken, "this is not xml").unwrap();
    fx.window.open_score_path(broken.clone());
    click(&wait_for_dialog(&fx.window), &tr("Import"));
    let error = wait_for_error(&fx);
    assert!(error.contains("broken.musicxml"), "{error}");
    assert!(
        error.contains("is not a MusicXML score the app can read"),
        "{error}"
    );
    assert_eq!(fs::read_to_string(&broken).unwrap(), "this is not xml");

    let score = copy_into(&dir, &support::score("omr_piece.mxl"), "omr_piece.mxl");
    copy_into(
        &dir,
        &support::score("omr_bad.omr.json"),
        "omr_piece.omr.json",
    );
    fx.window.open_score_path(score);
    let error = wait_for_error(&fx);
    assert!(error.contains("omr_piece.omr.json"), "{error}");
    assert!(error.contains("is not valid"), "{error}");
    assert!(error.ends_with("Nothing was added."), "{error}");

    assert!(fx.scores().is_empty(), "nothing was added");
    assert!(fx.window.shows_empty_state());
}

/// Dismisses the error dialog that is shown and returns its sentence.
fn wait_for_error(fx: &Fixture) -> String {
    let dialog = wait_for_dialog(&fx.window);
    assert_eq!(dialog.default_response().as_deref(), Some("close"));
    let body = dialog.body().to_string();
    click(&dialog, &tr("Close"));
    fx.finish();
    body
}

/// The part dialog lists the parts the engine found, and the chosen one is imported.
fn choose_part() {
    let fx = Fixture::new();
    let session = &fx.session.session;

    let mut probe = hindsight_app::present::import::PendingImport::new(
        support::score("ambiguous_parts.musicxml"),
        false,
    );
    probe.start();
    probe.confirm_origin(DeclaredProvenance::HandAuthored, ReviewStatus::Unreviewed);
    let ImportReply::NeedsPart(parts) =
        glib::MainContext::default().block_on(session.import(&mut probe))
    else {
        panic!("the fixture has an ambiguous part");
    };

    fx.window
        .open_score_path(support::score("ambiguous_parts.musicxml"));
    click(&wait_for_dialog(&fx.window), &tr("Import"));
    let dialog = wait_for_dialog(&fx.window);
    assert_eq!(dialog.heading().unwrap(), tr("Which part should be used?"));
    let buttons = check_buttons(&dialog.extra_child().unwrap());
    let shown: Vec<String> = buttons
        .iter()
        .map(|b| b.label().unwrap().to_string())
        .collect();
    let expected: Vec<String> = parts.iter().map(|p| p.name.clone()).collect();
    assert_eq!(shown, expected);
    assert!(buttons[0].is_active());

    click(&dialog, &tr("Cancel"));
    fx.finish();
    assert!(fx.scores().is_empty(), "cancelling adds nothing");

    fx.window
        .open_score_path(support::score("ambiguous_parts.musicxml"));
    click(&wait_for_dialog(&fx.window), &tr("Import"));
    let dialog = wait_for_dialog(&fx.window);
    check_buttons(&dialog.extra_child().unwrap())[1].set_active(true);
    click(&dialog, &tr("Import"));
    fx.finish();
    let scores = fx.scores();
    assert_eq!(scores.len(), 1);
    assert_eq!(scores[0].part.id, parts[1].id);
}

/// The player's score and its sidecar are only read: same sha256, same mtime, no new files.
fn score_files_untouched() {
    let fx = Fixture::new();
    let dir = TempDir::new("readonly");
    let plain = copy_into(
        &dir,
        &support::score("scale_g_major.musicxml"),
        "plain.musicxml",
    );
    let omr = copy_into(&dir, &support::score("omr_piece.mxl"), "omr_piece.mxl");
    copy_into(
        &dir,
        &support::score("omr_piece.omr.json"),
        "omr_piece.omr.json",
    );

    let watch = support::Untouched::watch(dir.path());

    fx.open_with_defaults(&plain);
    fx.window.open_score_path(omr.clone());
    fx.finish();
    assert_eq!(fx.scores().len(), 1, "the second score replaced the first");

    watch.assert_unchanged("opening the scores");
}

/// The view actions switch the score page, and the shortcuts action opens its window.
fn view_actions() {
    let fx = Fixture::new();
    fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    let page = fx.window.score_page();
    let win = fx.window.window();
    assert_eq!(page.visible_view().as_deref(), Some(views::SCORE));

    for (action, view) in [
        (actions::VIEW[1], views::TAKES),
        (actions::VIEW[2], views::OVERVIEW),
        (actions::VIEW[0], views::SCORE),
    ] {
        gtk::prelude::WidgetExt::activate_action(win, &format!("win.{action}"), None).unwrap();
        assert_eq!(page.visible_view().as_deref(), Some(view));
    }

    gtk::prelude::WidgetExt::activate_action(win, "win.shortcuts", None).unwrap();
    support::settle();
    let has_shortcuts = gtk::Window::list_toplevels()
        .iter()
        .any(|w| w.is::<gtk::ShortcutsWindow>());
    assert!(has_shortcuts, "Ctrl+? opens the Keyboard Shortcuts window");
}

/// The view switcher sits in the header when wide and in the bottom bar when narrow.
fn switcher_placement() {
    let fx = Fixture::new();
    fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    let page = fx.window.score_page();
    assert!(support::wait_for(|| page.view_switcher().is_mapped()));
    assert!(
        !page.switcher_bar().reveals(),
        "wide: the header holds the switcher"
    );

    fx.window
        .window()
        .set_default_size(crate::ui::window::MIN_WIDTH, 700);
    assert!(
        support::wait_for(|| page.switcher_bar().reveals() && !page.view_switcher().is_visible()),
        "narrow: the bottom bar holds the switcher"
    );
    assert!(
        support::wait_for(|| page.switcher_bar().is_mapped()),
        "the bottom bar shows"
    );
}
