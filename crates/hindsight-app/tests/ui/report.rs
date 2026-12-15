//! The take page against reports the engine made from the fixture score and recordings:
//! states while analysing, Summary, note details, occurrences, low confidence, Analyse Again.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::gdk;
use gtk4 as gtk;
use hindsight_app::present::compare::{ComparisonOutcome, ReportComparison};
use hindsight_app::present::errors::{ErrorContext, reason_sentence};
use hindsight_app::present::format;
use hindsight_app::present::marks::{OccurrenceChoice, marks};
use hindsight_app::session::Session;
use hindsight_core::{
    AnalysisState, DeclaredProvenance, EngineConfig, ImportScore, Outcome, ScoreId, TakeId,
    TakeReport, Versions,
};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::support::{self, TempDir, TestSession};
use crate::ui::notes_table::{self, NotesTable};
use crate::ui::score_canvas::ScoreCanvas;
use crate::ui::take_page::{self, Content, TakePage};
use crate::{Test, test_app};

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "report::analysing_take_shows_only_its_state",
            analysing_state_only,
        ),
        Test::new("report::summary_shows_the_report_figures", summary_figures),
        Test::new(
            "report::selecting_a_note_fills_details_and_announces",
            details_and_announce,
        ),
        Test::new(
            "report::notes_table_selection_follows_the_canvas",
            table_follows_canvas,
        ),
        Test::new(
            "report::occurrence_switcher_only_with_several_occurrences",
            occurrence_switcher,
        ),
        Test::new(
            "report::low_confidence_shows_banner_and_no_marks",
            low_confidence,
        ),
        Test::new(
            "report::not_analysable_shows_banner_and_no_marks",
            not_analysable,
        ),
        Test::new(
            "report::analyse_again_shows_both_reports",
            analyse_again_compares,
        ),
        Test::new("report::comparison_line_words", comparison_words),
        Test::new(
            "report::stored_copy_changed_keeps_the_earlier_report",
            stored_copy_changed,
        ),
        Test::new("report::ctrl_r_is_bound_to_analyse_again", ctrl_r),
    ]
}

/// Imports a hand-authored score fixture without sidecar detection.
pub fn import(session: &Session, name: &str) -> ScoreId {
    let mut request = ImportScore::new(support::score(name));
    request.detect_sidecar = false;
    request.provenance = Some(DeclaredProvenance::HandAuthored);
    session.engine.import_score(request).expect("import").id
}

/// Adds one take made from the file at `path`.
pub fn add_take(session: &Rc<Session>, score: &ScoreId, path: PathBuf) -> TakeId {
    session
        .add_takes(score, &[path])
        .expect("take added")
        .remove(0)
        .id
}

/// Whether the take's newest analysis has ended.
fn settled(session: &Session, take: &TakeId) -> bool {
    session
        .engine
        .analyses(take)
        .unwrap()
        .last()
        .is_some_and(|a| matches!(a.state, AnalysisState::Succeeded | AnalysisState::Failed))
}

/// Waits until the take's latest analysis has ended and polling has stopped.
pub fn finish(session: &Session, take: &TakeId) {
    let ended = support::run_until(Duration::from_secs(120), || {
        settled(session, take) && session.polling.borrow().is_none()
    });
    assert!(ended, "the analysis did not finish");
}

/// The page in a mapped window, refreshed on every session change as the score page does.
pub fn open(ts: &TestSession, score: &ScoreId, take: &TakeId) -> (TakePage, gtk::Window) {
    let page = TakePage::new(ts.session.clone(), score.clone(), take.clone());
    let refreshed = page.clone();
    ts.session.connect_changed(move || refreshed.refresh());
    let view = adw::NavigationView::new();
    view.push(page.page());
    let window = gtk::Window::builder()
        .application(&test_app())
        .default_width(1000)
        .default_height(800)
        .child(&view)
        .build();
    window.present();
    assert!(
        support::wait_for(|| page.page().is_mapped() && page.page().width() > 0),
        "the take page did not map"
    );
    (page, window)
}

/// Every string a widget tree can show or announce: labels, buttons, banners, tooltips, rows,
/// drop-down items and progress text.
pub fn all_text(root: &impl IsA<gtk::Widget>) -> Vec<String> {
    let mut out = Vec::new();
    collect(root.upcast_ref(), &mut out);
    out
}

/// Appends the texts of `widget` and everything below it to `out`.
fn collect(widget: &gtk::Widget, out: &mut Vec<String>) {
    out.extend(widget.tooltip_text().map(String::from));
    out.extend(widget.tooltip_markup().map(String::from));
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        out.push(label.label().into());
        out.push(label.text().into());
    }
    if let Some(button) = widget.downcast_ref::<gtk::Button>() {
        out.extend(button.label().map(String::from));
    }
    if let Some(banner) = widget.downcast_ref::<adw::Banner>() {
        out.push(banner.title().into());
        out.extend(banner.button_label().map(String::from));
    }
    if let Some(status) = widget.downcast_ref::<adw::StatusPage>() {
        out.push(status.title().into());
        out.push(status.description().unwrap_or_default().into());
    }
    if let Some(group) = widget.downcast_ref::<adw::PreferencesGroup>() {
        out.push(group.title().into());
        out.push(group.description().unwrap_or_default().into());
    }
    if let Some(row) = widget.downcast_ref::<adw::ActionRow>() {
        out.push(row.title().into());
        out.push(row.subtitle().unwrap_or_default().into());
    }
    if let Some(bar) = widget.downcast_ref::<gtk::ProgressBar>() {
        out.extend(bar.text().map(String::from));
    }
    if let Some(drop_down) = widget.downcast_ref::<gtk::DropDown>()
        && let Some(model) = drop_down.model().and_downcast::<gtk::StringList>()
    {
        out.extend((0..model.n_items()).filter_map(|i| model.string(i).map(String::from)));
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        collect(&c, out);
        child = c.next_sibling();
    }
}

/// Whether some text contains `needle`.
pub fn has(texts: &[String], needle: &str) -> bool {
    texts.iter().any(|t| t.contains(needle))
}

/// The first widget at or below `widget` with the given name.
pub fn find_named(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if widget.widget_name() == name {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        if let Some(found) = find_named(&c, name) {
            return Some(found);
        }
        child = c.next_sibling();
    }
    None
}

/// A session with one analysed take and its page open.
pub struct Setup {
    pub ts: TestSession,
    pub score: ScoreId,
    pub take: TakeId,
    pub page: TakePage,
    _window: gtk::Window,
}

impl Setup {
    /// The session behind the page.
    pub fn session(&self) -> &Rc<Session> {
        &self.ts.session
    }

    /// The report the engine holds for the take.
    pub fn report(&self) -> TakeReport {
        self.ts.session.engine.take_report(&self.take).unwrap()
    }
}

/// A take of `score` made from `media`, analysed, with its page open.
pub fn analysed(score: &str, media: &str) -> Setup {
    analysed_with(TestSession::new(), score, support::media(media))
}

/// Like [`analysed`], over a session and a media file the caller chose.
pub fn analysed_with(ts: TestSession, score: &str, media: PathBuf) -> Setup {
    let score = import(&ts.session, score);
    let take = add_take(&ts.session, &score, media);
    finish(&ts.session, &take);
    let (page, window) = open(&ts, &score, &take);
    assert!(
        support::wait_for(|| page.content() == Content::Report),
        "the page did not show the report"
    );
    Setup {
        ts,
        score,
        take,
        page,
        _window: window,
    }
}

/// The canvas's event controller of type `T`.
fn controller<T: IsA<gtk::EventController> + IsA<glib::Object>>(canvas: &ScoreCanvas) -> T {
    canvas
        .observe_controllers()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .find_map(|o| o.downcast::<T>().ok())
        .expect("controller installed")
}

/// Sends a key press without modifiers; true when the canvas handled it.
fn press(canvas: &ScoreCanvas, key: gdk::Key) -> bool {
    let keys: gtk::EventControllerKey = controller(canvas);
    keys.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &gdk::ModifierType::empty()])
}

/// The value of the summary row with this title.
fn summary_value(page: &TakePage, title: &str) -> Option<String> {
    page.summary_sections()
        .into_iter()
        .flat_map(|s| s.rows)
        .find(|(t, _)| t == title)
        .map(|(_, v)| v)
}

/// While the take is analysed the page shows its state in words and no figure.
fn analysing_state_only() {
    let ts = TestSession::new();
    let score = import(&ts.session, "scale_g_major.musicxml");
    let take = add_take(&ts.session, &score, support::media("scale_g_major.m4a"));
    let (page, _window) = open(&ts, &score, &take);

    let (mut turns, mut saw_state) = (0, false);
    let done = support::run_until(Duration::from_secs(120), || {
        turns += 1;
        page.refresh();
        match page.content() {
            Content::Report => true,
            Content::Prompt => panic!("no rating prompt without ear training"),
            Content::State => {
                saw_state = true;
                let shown = all_text(page.page());
                assert!(page.shown_report().is_none());
                assert_eq!(page.mark_count(), 0);
                assert_eq!(page.notes_table().n_rows(), 0);
                assert!(page.summary_sections().is_empty());
                assert!(page.detail_rows().is_empty());
                assert!(!has(&shown, &tr("Tuning offset")), "{shown:?}");
                assert!(!has(&shown, "Reference:"), "{shown:?}");
                assert!(!page.unreviewed_banner().is_revealed());
                let words = page.status_page().title();
                if words.starts_with(&tr("Analysing — {stage}").replace("{stage}", "")) {
                    assert!(page.progress().is_visible());
                    assert!((0.0..=1.0).contains(&page.progress().fraction()));
                }
                false
            }
        }
    });
    assert!(done, "the report never appeared");
    assert!(saw_state, "the take showed its state before the report");
    assert!(turns > 3, "the main loop kept running while analysing");
}

/// The Summary view shows the figures of the engine's report.
fn summary_figures() {
    let s = analysed("scale_g_major.musicxml", "scale_g_major.m4a");
    let report = s.report();
    let shown = all_text(s.page.page());

    let reference = &report.common.reference;
    assert!(has(
        &shown,
        &tr("Reference: {name} (version {version})")
            .replace("{name}", &reference.name)
            .replace("{version}", &reference.version.to_string())
    ));
    assert!(has(
        &shown,
        &tr("Review status at report time: {status}").replace(
            "{status}",
            &take_page::review_status_text(report.common.score_review_status)
        )
    ));
    assert!(s.page.unreviewed_banner().is_revealed());
    assert_eq!(
        s.page.unreviewed_banner().title().as_str(),
        report.common.unreviewed_notice.as_deref().unwrap()
    );

    let tuning = report.tuning_offset_cents.unwrap();
    let value = summary_value(&s.page, &tr("Tuning offset")).expect("tuning offset row");
    assert!(value.contains(&format::cents_text(tuning)), "{value}");
    assert!(
        value.contains(&format::n_label(report.counts.matched)),
        "{value}"
    );
    assert!(has(&shown, &format::cents_text(tuning)));

    let tempo = report.tempo.as_ref().expect("tempo");
    assert!(!tempo.section_passes.is_empty());
    for pass in &tempo.section_passes {
        let row = s
            .page
            .summary_sections()
            .into_iter()
            .flat_map(|s| s.rows)
            .find(|(t, _)| t.contains(&pass.section_id) && t.contains(&pass.pass.to_string()))
            .unwrap_or_else(|| panic!("tempo row of {pass:?}"));
        assert!(row.1.contains(&format::qpm(pass.mean_qpm)), "{row:?}");
        assert!(row.1.contains(&format::percent_signed(pass.drift_percent)));
        assert!(row.1.contains(&format::n_label(pass.n)));
    }

    let c = &report.counts;
    for (title, n) in [
        (tr("Correct notes"), c.correct),
        (tr("Wrong-pitch notes"), c.wrong_pitch),
        (tr("Extra notes"), c.extra),
        (tr("Missed notes"), c.missed),
        (tr("Double stops"), c.excluded.simultaneous),
        (tr("Grace notes"), c.excluded.grace),
        (tr("Ornaments"), c.excluded.ornament),
        (tr("Harmonics"), c.excluded.harmonic),
        (tr("Rhythm not fitted"), c.excluded.rhythm_unfitted),
    ] {
        assert_eq!(
            summary_value(&s.page, &title),
            Some(n.to_string()),
            "{title}"
        );
    }
    assert!(
        s.page
            .summary_sections()
            .iter()
            .any(|g| g.title == tr("Left out"))
    );
    assert_eq!(report.outcome, Outcome::Analysed);
    assert!(s.page.mark_count() > 0, "an analysed take has marks");
    assert!(s.page.canvas().layout().unwrap().reserve_mark_room);
    assert_eq!(s.page.view_stack().pages().n_items(), 3);
}

/// Selecting a note on the canvas fills the details panel and announces its text.
fn details_and_announce() {
    let s = analysed("scale_g_major.musicxml", "scale_g_major.m4a");
    let report = s.report();
    assert!(support::wait_for(|| s.page.canvas().layout().is_some()));
    assert!(s.page.announcements().is_empty());

    assert!(press(s.page.canvas(), gdk::Key::Right));
    let id = s.page.canvas().selected_note_id().expect("a note");
    let note = report.notes.iter().find(|n| n.note_id == id).unwrap();

    let rows = s.page.detail_rows();
    let value = |label: &str| {
        rows.iter()
            .find(|r| r.label == label)
            .map(|r| r.value.clone())
            .unwrap_or_else(|| panic!("row {label}: {rows:?}"))
    };
    assert_eq!(value(&tr("Pitch")), note.pitch);
    assert_eq!(value(&tr("Measure")), note.measure_number);
    assert_eq!(value(&tr("Beat")), note.beat.to_string());
    assert!(rows.iter().any(|r| r.label == tr("String")));
    assert!(rows.iter().any(|r| r.label == tr("Position")));
    assert_eq!(
        value(&tr("Deviation (cents)")),
        notes_table::cents_text(note)
    );
    assert_eq!(value(&tr("Onset (ms)")), notes_table::ms_text(note));
    assert_eq!(value(&tr("Status")), notes_table::status_text(note.status));

    let text = s.page.details_text();
    assert!(text.contains(&notes_table::cents_text(note)), "{text}");
    assert_eq!(s.page.announcements().last(), Some(&text));
    assert!(has(
        &all_text(s.page.page()),
        &notes_table::cents_text(note)
    ));

    // Escape clears the selection and the panel.
    assert!(press(s.page.canvas(), gdk::Key::Escape));
    assert!(s.page.detail_rows().is_empty());
}

/// The Notes table and the canvas select the same note whichever the player uses.
fn table_follows_canvas() {
    let s = analysed("scale_g_major.musicxml", "scale_g_major.m4a");
    let report = s.report();
    let table: &NotesTable = s.page.notes_table();
    assert_eq!(table.n_rows() as usize, report.notes.len());
    let first = table.row_cells(0).unwrap();
    assert_eq!(first[5], notes_table::cents_text(&report.notes[0]));
    assert_eq!(first[6], notes_table::ms_text(&report.notes[0]));
    assert!(support::wait_for(|| s.page.canvas().layout().is_some()));

    press(s.page.canvas(), gdk::Key::Right);
    press(s.page.canvas(), gdk::Key::Right);
    let id = s.page.canvas().selected_note_id().unwrap();
    assert_eq!(table.selected_note().as_deref(), Some(id.as_str()));

    let other = &report.notes[5].note_id;
    table.column_view().model().unwrap().select_item(5, true);
    assert_eq!(s.page.canvas().selected_note_id().as_ref(), Some(other));
    assert!(
        s.page
            .detail_rows()
            .iter()
            .any(|r| r.value == report.notes[5].pitch)
    );
    assert_eq!(s.page.announcements().last(), Some(&s.page.details_text()));
}

/// The notes that were played more than once, with their ids.
fn repeated(report: &TakeReport) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for n in &report.notes {
        *counts.entry(n.note_id.clone()).or_insert(0usize) += 1;
    }
    counts.retain(|_, n| *n > 1);
    counts
}

/// The occurrence switcher appears only for a take that plays notes more than once.
fn occurrence_switcher() {
    let single = analysed("scale_g_major.musicxml", "scale_g_major.m4a");
    assert!(repeated(&single.report()).is_empty());
    assert!(!single.page.occurrence_switcher_visible());
    drop(single);

    let s = analysed("scale_g_major.musicxml", "scale_g_major_restart.webm");
    let report = s.report();
    let repeats = repeated(&report);
    assert!(!repeats.is_empty(), "the restart take plays notes twice");
    assert!(s.page.occurrence_switcher_visible());
    assert_eq!(s.page.occurrence(), OccurrenceChoice::Latest);
    let choices = s.page.occurrence_choices();
    assert!(
        choices.contains(&OccurrenceChoice::Attempt(2)),
        "{choices:?}"
    );
    let shown = all_text(s.page.occurrence_switcher());
    assert!(has(&shown, &tr("Attempt {n}").replace("{n}", "2")));

    // The details name every occurrence.
    let id = repeats.keys().next().unwrap().clone();
    s.page.select_note(&id);
    let rows = s.page.detail_rows();
    for n in report.notes.iter().filter(|n| n.note_id == id) {
        assert!(
            rows.iter()
                .any(|r| r.label == notes_table::occurrence_text(n)),
            "occurrence {} missing: {rows:?}",
            notes_table::occurrence_text(n)
        );
        assert!(
            rows.iter().any(|r| r.value == notes_table::cents_text(n)),
            "cents of {} missing",
            notes_table::occurrence_text(n)
        );
    }

    // Choosing an attempt re-marks the score with that attempt's notes.
    let index = choices
        .iter()
        .position(|c| *c == OccurrenceChoice::Attempt(1))
        .unwrap();
    s.page.occurrence_switcher().set_selected(index as u32);
    assert_eq!(s.page.occurrence(), OccurrenceChoice::Attempt(1));
    let notation = s.session().notation(&s.score).unwrap();
    assert_eq!(
        s.page.mark_count(),
        marks(&report, &notation, OccurrenceChoice::Attempt(1)).len()
    );
}

/// Asserts that a take without an analysed outcome shows its reason and no figure of notes.
fn assert_outcome_page(s: &Setup, outcome: Outcome, words: &str) {
    let report = s.report();
    assert_eq!(report.outcome, outcome);
    assert_eq!(s.page.content(), Content::Report);
    let reason = report.outcome_reason.as_ref().expect("a reason");
    assert!(s.page.outcome_banner().is_revealed());
    let banner = s.page.outcome_banner().title();
    assert!(banner.contains(words), "{banner}");
    assert!(banner.contains(&reason.message), "{banner}");
    assert_eq!(s.page.mark_count(), 0);
    assert_eq!(s.page.notes_table().n_rows(), 0);
    assert_eq!(
        summary_value(&s.page, &tr("Status")).as_deref(),
        Some(words)
    );
    assert!(
        summary_value(&s.page, &tr("Left out of the overview")).is_some(),
        "the take is said to be left out"
    );
    if let Some(offset) = report.tuning_offset_cents {
        let row = summary_value(&s.page, &tr("Tuning offset")).expect("tuning offset");
        assert!(row.contains(&format::cents_text(offset)));
    }
    assert!(summary_value(&s.page, &tr("Correct notes")).is_none());
}

/// A take that does not follow the score reports low confidence.
fn low_confidence() {
    let s = analysed("other_piece.musicxml", "scale_g_major.m4a");
    assert_outcome_page(&s, Outcome::LowConfidence, &tr("Low confidence"));
}

/// Writes a mono 16-bit WAV file of silence.
fn silent_wav(path: &Path, seconds: f64) {
    let rate = 44_100u32;
    let data = (f64::from(rate) * seconds) as u32 * 2;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + data).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * 2).to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(data.to_le_bytes());
    bytes.extend(vec![0u8; data as usize]);
    fs::write(path, bytes).unwrap();
}

/// A silent take is not analysable.
fn not_analysable() {
    let dir = TempDir::new("silence");
    let wav = dir.path().join("short.wav");
    silent_wav(&wav, 0.5);
    let s = analysed_with(TestSession::new(), "scale_g_major.musicxml", wav);
    assert_outcome_page(&s, Outcome::NotAnalysable, &tr("Not analysable"));
}

/// The versions line as the page words it.
fn version_line(report: &TakeReport, versions: &Versions) -> String {
    tr("Analysis {analysis_version} · Reference {name} {version} · Decoder {decoder}")
        .replace("{analysis_version}", &versions.analysis_version)
        .replace("{name}", &report.common.reference.name)
        .replace("{version}", &versions.reference.version.to_string())
        .replace("{decoder}", &versions.decoder)
}

/// Analysing again keeps the earlier report and compares the two.
fn analyse_again_compares() {
    let s = analysed("scale_g_major.musicxml", "scale_g_major.m4a");
    let session = s.session().clone();
    assert!(s.page.analyse_again_button().is_sensitive());
    assert!(!has(&all_text(s.page.page()), &tr("Same result as before")));
    assert_eq!(session.report_records(&s.take).len(), 1);

    s.page
        .page()
        .activate_action("take.analyse-again", None)
        .unwrap();
    assert!(
        support::wait_for(|| s.page.content() == Content::State),
        "the take shows only its state while the new analysis runs"
    );
    assert!(support::run_until(Duration::from_secs(120), || {
        session.report_records(&s.take).len() == 2
            && s.page.content() == Content::Report
            && s.page
                .shown_report()
                .is_some_and(|r| Some(&r.common.id) == session.earlier_report(&s.take).as_ref())
    }));

    let records = session.report_records(&s.take);
    let previous = session.report_by_id(&records[0].report_id).unwrap();
    let latest = session.report_by_id(&records[1].report_id).unwrap();
    let shown = all_text(s.page.page());
    for (report, record) in [(&previous, &records[0]), (&latest, &records[1])] {
        let line = version_line(report, &record.versions);
        assert!(
            shown.iter().filter(|t| t.contains(&line)).count() >= 1,
            "{line}"
        );
    }
    assert!(
        shown
            .iter()
            .filter(|t| t.contains(&version_line(&latest, &records[1].versions)))
            .count()
            >= 2,
        "both reports name their versions"
    );
    assert!(has(&shown, &tr("Same result as before")));
    assert!(has(&shown, &tr("Previous reports")));

    // The previous report is reachable and shown whole, with the way back.
    assert!(!s.page.earlier_banner().is_revealed());
    s.page.show_earlier_report(&records[0].report_id);
    assert_eq!(
        s.page.shown_report().unwrap().common.id,
        records[0].report_id
    );
    assert!(s.page.earlier_banner().is_revealed());
    assert_eq!(s.page.notes_table().n_rows() as usize, previous.notes.len());
    s.page.show_latest_report();
    assert_eq!(
        s.page.shown_report().unwrap().common.id,
        records[1].report_id
    );
    assert!(!s.page.earlier_banner().is_revealed());
}

/// The comparison line reads the same and changed results.
fn comparison_words() {
    let versions = Versions {
        analysis_version: "1".into(),
        reference: hindsight_core::ReferenceVersion {
            id: "melodic-pythagorean-a".into(),
            version: 1,
        },
        decoder: "d".into(),
    };
    let same = ReportComparison {
        previous_versions: versions.clone(),
        latest_versions: versions.clone(),
        outcome: ComparisonOutcome::Same,
    };
    assert_eq!(
        take_page::comparison_line(&same),
        tr("Same result as before")
    );
    let changed = ReportComparison {
        outcome: ComparisonOutcome::Changed {
            tuning_offset: (Some(-3.2), Some(-2.9)),
            notes_changed: 4,
            notes_compared: 9,
        },
        ..same
    };
    assert_eq!(
        take_page::comparison_line(&changed),
        tr("Result changed: tuning offset {a} → {b} cents, {n} of {m} notes differ")
            .replace("{a}", "-3.2")
            .replace("{b}", "-2.9")
            .replace("{n}", "4")
            .replace("{m}", "9")
    );
}

/// The engine's stored copy of a take's recording below `dir`.
fn find_stored(dir: &Path, take: &TakeId) -> Option<PathBuf> {
    for entry in fs::read_dir(dir).ok()? {
        let path = entry.ok()?.path();
        if path.is_dir() {
            if let Some(found) = find_stored(&path, take) {
                return Some(found);
            }
        } else if path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().contains(take.as_str()))
        {
            return Some(path);
        }
    }
    None
}

/// A failed re-analysis shows its reason and keeps the earlier report in view.
fn stored_copy_changed() {
    let ts = TestSession::with_config(EngineConfig::default());
    let s = analysed_with(
        ts,
        "scale_g_major.musicxml",
        support::media("scale_g_major.m4a"),
    );
    let session = s.session().clone();
    let before = session.report_records(&s.take);
    assert_eq!(before.len(), 1);
    let tuning = summary_value(&s.page, &tr("Tuning offset")).expect("tuning offset");

    let stored = find_stored(s.ts.work_dir(), &s.take).expect("the engine's stored copy");
    let mut bytes = fs::read(&stored).unwrap();
    bytes.truncate(bytes.len() / 2);
    // The stored copy is read-only, so replace it rather than write in place.
    fs::remove_file(&stored).unwrap();
    fs::write(&stored, bytes).unwrap();

    s.page
        .page()
        .activate_action("take.analyse-again", None)
        .unwrap();
    finish(&session, &s.take);
    let failed = session.engine.analyses(&s.take).unwrap().pop().unwrap();
    assert_eq!(failed.state, AnalysisState::Failed);
    let reason = failed.error.unwrap();
    assert_eq!(reason.code, "stored_copy_changed");

    assert!(support::wait_for(|| s.page.failure_banner().is_revealed()));
    let sentence = reason_sentence(&reason.code, &reason.message, &ErrorContext::default());
    assert_eq!(s.page.failure_banner().title().as_str(), sentence);
    assert_eq!(
        sentence,
        tr(
            "The saved copy of this recording is missing or has changed, so it cannot be analysed again. The earlier report is kept."
        )
    );
    assert_eq!(
        s.page.content(),
        Content::Report,
        "the earlier report stays in view"
    );
    assert_eq!(
        s.page.shown_report().unwrap().common.id,
        before[0].report_id
    );
    assert_eq!(session.report_records(&s.take), before);
    assert_eq!(summary_value(&s.page, &tr("Tuning offset")), Some(tuning));
    assert!(s.page.mark_count() > 0);
    assert!(s.page.analyse_again_button().is_sensitive());
}

/// Ctrl+R is bound to the Analyse Again action of the page.
fn ctrl_r() {
    let s = analysed("scale_g_major.musicxml", "scale_g_major.m4a");
    let shortcuts: Vec<String> = s
        .page
        .page()
        .observe_controllers()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|o| o.downcast::<gtk::ShortcutController>().ok())
        .flat_map(|c| {
            c.iter::<glib::Object>()
                .filter_map(Result::ok)
                .filter_map(|s| s.downcast::<gtk::Shortcut>().ok())
                .filter_map(|s| s.trigger().map(|t| t.to_str().to_string()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        shortcuts
            .iter()
            .any(|t| t.eq_ignore_ascii_case("<Control>r")),
        "{shortcuts:?}"
    );
    assert_eq!(
        s.page.analyse_again_button().action_name().as_deref(),
        Some("take.analyse-again")
    );
}
