//! The take page against reports the engine made from the fixture score and recordings:
//! states while analysing, the side panel, note details, occurrences, low confidence, Analyse
//! Again.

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
use hindsight_app::present::glance::Glance;
use hindsight_app::present::import::PendingImport;
use hindsight_app::present::marks::{OccurrenceChoice, marks};
use hindsight_app::present::onset;
use hindsight_app::present::symbols::{self, NoteValue, ScaleKind, Symbol};
use hindsight_app::session::{ImportReply, Session};
use hindsight_core::{
    AnalysisState, DeclaredProvenance, EngineConfig, MatchStatus, Outcome, ReviewStatus, ScoreId,
    TakeId, TakeReport, Versions,
};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::support::{self, TempDir, TestSession};
use crate::ui::glance_panel::{comparison_line, version_line};
use crate::ui::scale_gauge::{GaugeSize, ScaleGauge};
use crate::ui::score_canvas::ScoreCanvas;
use crate::ui::symbol_icon::{Shape, SymbolIcon, figure_cell, names as symbol_names};
use crate::ui::take_page::{self, Content, TakePage, cents_cell, onset_byline, onset_cell};
use crate::{Test, test_app};

#[path = "../support/reports.rs"]
mod reports;

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "report::analysing_take_shows_only_its_state",
            analysing_state_only,
        ),
        Test::new("report::panel_shows_the_report_figures", panel_figures),
        Test::new(
            "report::selecting_a_note_fills_details_and_announces",
            details_and_announce,
        ),
        Test::new(
            "report::details_cells_carry_symbols_tooltips_and_words",
            details_cells,
        ),
        Test::new(
            "report::hidden_panel_leaves_the_pitch_and_a_details_line",
            hidden_panel,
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
    let mut pending = PendingImport::new(support::score(name), false);
    pending.start();
    pending.confirm_origin(DeclaredProvenance::HandAuthored, ReviewStatus::Unreviewed);
    match glib::MainContext::default().block_on(session.import(&mut pending)) {
        ImportReply::Imported(summary) => summary.id,
        other => panic!("{name}: {other:?}"),
    }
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
        .engine()
        .unwrap()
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
    if let Some(title) = widget.downcast_ref::<adw::WindowTitle>() {
        out.push(title.title().into());
        out.push(title.subtitle().into());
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
        self.ts
            .session
            .engine()
            .unwrap()
            .take_report(&self.take)
            .unwrap()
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

/// The panel's small print and tiles as one list of strings.
fn panel_text(page: &TakePage) -> Vec<String> {
    all_text(page.panel().widget())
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
                assert_eq!(page.glance(), Glance::default());
                assert!(page.about_data().previous.is_empty());
                assert!(!page.panel_toggle().is_visible());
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

/// The side panel shows the figures of the engine's report as tiles and small print.
fn panel_figures() {
    let s = analysed("scale_g_major.musicxml", "scale_g_major.m4a");
    let report = s.report();
    let shown = all_text(s.page.page());

    // The reference, the review status and what was left out are behind About this analysis.
    let reference = &report.common.reference;
    let about = s.page.about_data();
    assert_eq!(
        about.reference,
        tr("Reference: {name} (version {version})")
            .replace("{name}", &reference.name)
            .replace("{version}", &reference.version.to_string())
    );
    assert_eq!(
        about.review,
        tr("Review status at report time: {status}").replace(
            "{status}",
            &take_page::review_status_text(report.common.score_review_status)
        )
    );
    assert_eq!(about.left_out, s.page.glance().left_out);
    assert!(!has(&shown, "Reference:"), "{shown:?}");
    assert!(!has(&shown, &about.review), "{shown:?}");
    assert!(s.page.unreviewed_banner().is_revealed());
    assert_eq!(
        s.page.unreviewed_banner().title().as_str(),
        report.common.unreviewed_notice.as_deref().unwrap()
    );

    // The concert pitch is the first tile and is read from the same report.
    let glance = s.page.glance();
    let pitch = glance.pitch.as_ref().expect("a pitch tile");
    let tuning = report.tuning_offset_cents.unwrap();
    assert_eq!(
        pitch.hz,
        hindsight_app::present::glance::concert_pitch_hz(tuning)
    );
    let panel = panel_text(&s.page);
    let at = |text: &str| {
        panel
            .iter()
            .position(|t| t == text)
            .unwrap_or_else(|| panic!("{text:?} not in the panel: {panel:?}"))
    };
    let tempo = glance.tempo.as_ref().expect("a tempo tile");
    let accuracy = glance.accuracy.as_ref().expect("an accuracy tile");
    assert!(
        at(&pitch.headline) < at(&tempo.word) && at(&tempo.word) < at(&accuracy.figure),
        "the concert pitch comes first: {panel:?}"
    );
    assert!(has(&panel, &pitch.note));
    assert!(has(&panel, &format::n_label(report.counts.matched)));
    assert!(s.page.panel().widget().is_mapped());

    let c = &report.counts;
    assert_eq!(
        accuracy.figure,
        tr("{correct} of {written}")
            .replace("{correct}", &c.correct.to_string())
            .replace(
                "{written}",
                &(c.correct + c.wrong_pitch + c.missed).to_string()
            )
    );

    // No table, list of passes or list of counts is left on the page.
    for gone in [
        tr("Tempo by section"),
        tr("Jumps recorded"),
        tr("Double stops"),
    ] {
        assert!(!has(&shown, &gone), "{gone}");
    }
    assert_eq!(report.outcome, Outcome::Analysed);
    assert!(s.page.mark_count() > 0, "an analysed take has marks");
    assert!(s.page.canvas().layout().unwrap().reserve_mark_room);
    assert!(s.page.panel_toggle().is_visible());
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
    let cell = |label: &str| {
        rows.iter()
            .find(|r| r.label == label)
            .and_then(|r| r.cell.clone())
            .unwrap_or_else(|| panic!("row {label}: {rows:?}"))
    };
    for label in ["Pitch", "Measure", "Beat", "String", "Position"] {
        assert!(rows.iter().all(|r| r.label != tr(label)), "{rows:?}");
    }
    assert_eq!(cell(&tr("Deviation (cents)")), cents_cell(note));
    assert_eq!(cell(&tr("Onset")), onset_cell(note));
    assert_eq!(cell(&tr("Status")), symbols::status_cell(note.status));

    // The fraction is the details' onset figure and the milliseconds stay out until asked for.
    let beats = note.onset_deviation_beats.expect("a beats figure");
    assert_eq!(onset_cell(note).words, onset::note_fraction(beats).words);
    let byline = onset_byline(note).expect("milliseconds");
    assert!(rows.iter().all(|r| r.byline.is_empty()), "{rows:?}");
    let text = s.page.details_text();
    assert!(!text.contains(&byline), "{text}");
    assert!(!text.contains("(ms)"), "{text}");
    assert!(text.contains(&onset_cell(note).words), "{text}");
    assert!(text.contains(&cents_cell(note).words), "{text}");
    assert!(!text.contains("about"), "{text}");
    assert_eq!(s.page.announcements().last(), Some(&text));
    // The words are the tooltip of the figure's cell.
    assert!(has(&all_text(s.page.page()), &cents_cell(note).words));
    // The panel is open, so the one-line details under the notation stay hidden.
    assert!(!s.page.details_line().is_visible());

    // The setting adds the milliseconds under the fraction, in the rows and in the text that is
    // announced next, and takes them away again.
    s.ts.session.set_show_milliseconds(true);
    s.page.refresh();
    let rows = s.page.detail_rows();
    let onset_row = rows.iter().find(|r| r.label == tr("Onset")).unwrap();
    assert_eq!(onset_row.cell, Some(onset_cell(note)));
    assert_eq!(onset_row.byline, byline);
    let text = s.page.details_text();
    assert!(
        text.contains(&format!("{}, {byline}", onset_cell(note).words)),
        "{text}"
    );
    assert!(has(&all_text(s.page.page()), &byline));
    s.page.select_note(&id);
    assert_eq!(s.page.announcements().last(), Some(&text));
    s.ts.session.set_show_milliseconds(false);
    s.page.refresh();
    assert!(s.page.detail_rows().iter().all(|r| r.byline.is_empty()));
    assert!(!has(&all_text(s.page.page()), &byline));

    // Escape clears the selection and the panel.
    assert!(press(s.page.canvas(), gdk::Key::Escape));
    assert!(s.page.detail_rows().is_empty());
}

/// With the panel hidden the header names the concert pitch and a selected note's details take
/// one line under the notation; Enter on the canvas brings the panel back.
fn hidden_panel() {
    let s = analysed("scale_g_major.musicxml", "scale_g_major.m4a");
    assert!(support::wait_for(|| s.page.canvas().layout().is_some()));
    let pitch = s.page.glance().pitch.expect("a pitch tile").headline;
    assert!(s.page.split_view().shows_sidebar());
    assert!(s.page.header_title().subtitle().is_empty());

    s.page
        .page()
        .activate_action("take.toggle-panel", None)
        .unwrap();
    assert!(!s.page.split_view().shows_sidebar());
    assert!(!s.page.panel_toggle().is_active());
    assert_eq!(s.page.header_title().subtitle(), pitch);
    assert!(!s.page.details_line().is_visible(), "nothing is selected");

    assert!(press(s.page.canvas(), gdk::Key::Right));
    let text = s.page.details_text();
    assert!(!text.is_empty());
    assert!(s.page.details_line().is_visible());
    // The one-line version holds the same cells as the panel's rows.
    let line = cell_widgets(s.page.details_line().upcast_ref());
    let rows = s.page.detail_rows();
    let expected: Vec<_> = rows.iter().filter_map(|r| r.cell.as_ref()).collect();
    assert_eq!(line.len(), expected.len());
    for (widget, cell) in line.iter().zip(&expected) {
        assert_eq!(widget.tooltip_text().map(String::from), tooltip_of(cell));
        assert_eq!(shapes(widget), shapes_of(cell));
    }
    // Both scales are there, in the small size, each at its cell's position.
    let line_gauges = gauges(s.page.details_line().upcast_ref());
    let scales: Vec<_> = expected.iter().filter_map(|c| c.scale).collect();
    assert_eq!(scales.len(), 2, "cents and onset each have a scale");
    assert_eq!(line_gauges.len(), scales.len());
    for (gauge, scale) in line_gauges.iter().zip(&scales) {
        assert_eq!(gauge.size(), GaugeSize::Small);
        assert_eq!(gauge.scale(), *scale);
    }
    assert_eq!(s.page.announcements().last(), Some(&text));

    assert!(press(s.page.canvas(), gdk::Key::Return));
    assert!(s.page.split_view().shows_sidebar());
    assert!(s.page.header_title().subtitle().is_empty());
    assert!(!s.page.details_line().is_visible());
}

/// The widgets at and below `widget` that are cells of a figure.
fn cell_widgets(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut out = Vec::new();
    if widget.widget_name() == symbol_names::CELL {
        out.push(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        out.extend(cell_widgets(&c));
        child = c.next_sibling();
    }
    out
}

/// The scale gauges at and below `widget`, in order.
pub fn gauges(widget: &gtk::Widget) -> Vec<ScaleGauge> {
    let mut out = Vec::new();
    if let Some(gauge) = widget.downcast_ref::<ScaleGauge>() {
        out.push(gauge.clone());
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        out.extend(gauges(&c));
        child = c.next_sibling();
    }
    out
}

/// The shapes of the icons at and below `widget`, in order.
fn shapes(widget: &gtk::Widget) -> Vec<Shape> {
    let mut out = Vec::new();
    if let Some(icon) = widget.downcast_ref::<SymbolIcon>() {
        out.push(icon.shape());
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        out.extend(shapes(&c));
        child = c.next_sibling();
    }
    out
}

/// The shapes a cell is drawn with.
fn shapes_of(cell: &symbols::Cell) -> Vec<Shape> {
    cell.symbol
        .map(Shape::Symbol)
        .into_iter()
        .chain(cell.note.map(Shape::Note))
        .collect()
}

/// The tooltip a cell has: its words, none without a figure.
fn tooltip_of(cell: &symbols::Cell) -> Option<String> {
    Some(cell.words.clone()).filter(|w| !w.is_empty())
}

/// The text of the labels at and below `widget`, in order.
fn label_texts(widget: &gtk::Widget) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        out.push(label.text().into());
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        out.extend(label_texts(&c));
        child = c.next_sibling();
    }
    out
}

/// The figures of a flat, early note and a wrong-pitch note: each cell's symbols, visible text and
/// tooltip, and the words that are announced, without a symbol character.
fn details_cells() {
    let flat_early = reports::note(
        "n1",
        "1",
        1,
        1,
        MatchStatus::Correct,
        Some(-17.4),
        Some(-125.0),
    );
    let wrong = reports::note(
        "n2",
        "1",
        1,
        1,
        MatchStatus::WrongPitch,
        Some(30.0),
        Some(1.0),
    );
    let report = reports::analysed(
        vec![flat_early, wrong],
        vec![reports::missed("n3", "1", 1)],
        vec![],
        vec![],
    );

    let rows = take_page::note_detail_rows(&report, "n1", false);
    let labels: Vec<_> = rows.iter().map(|r| r.label.clone()).collect();
    assert_eq!(labels, [tr("Deviation (cents)"), tr("Onset"), tr("Status")]);
    let widgets: Vec<_> = rows
        .iter()
        .map(|r| figure_cell(r.cell.as_ref().unwrap(), GaugeSize::Regular))
        .collect();
    // Cents: a scale with the marker left of the target and the signed whole cents; the
    // direction words are the tooltip.
    let g = gauges(&widgets[0]);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].size(), GaugeSize::Regular);
    assert_eq!(g[0].scale().kind, ScaleKind::Cents);
    assert!(g[0].scale().position < 0.0, "{:?}", g[0].scale());
    assert!(shapes(&widgets[0]).is_empty());
    assert_eq!(label_texts(&widgets[0]), ["-17"]);
    assert_eq!(widgets[0].tooltip_text().as_deref(), Some("17 cents flat"));
    // Onset: a scale with the marker left of the target and a sixteenth note, and no visible
    // words.
    let g = gauges(&widgets[1]);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].scale().kind, ScaleKind::Onset);
    assert!(g[0].scale().position < 0.0, "{:?}", g[0].scale());
    assert_eq!(shapes(&widgets[1]), [Shape::Note(NoteValue::Sixteenth)]);
    assert!(label_texts(&widgets[1]).is_empty());
    assert_eq!(
        widgets[1].tooltip_text().as_deref(),
        Some("1/16 note early")
    );
    // Status: a check mark before its word, and no scale.
    assert!(gauges(&widgets[2]).is_empty());
    assert_eq!(shapes(&widgets[2]), [Shape::Symbol(Symbol::Correct)]);
    assert_eq!(label_texts(&widgets[2]), [tr("Correct")]);
    for w in &widgets {
        assert!(w.is_focusable(), "a cell takes focus so its tooltip shows");
    }

    // The announced text is words only.
    let text = take_page::details_text(&rows);
    assert_eq!(
        text,
        format!(
            "{}: 17 cents flat. {}: 1/16 note early. {}: {}",
            tr("Deviation (cents)"),
            tr("Onset"),
            tr("Status"),
            tr("Correct")
        )
    );
    for symbol in [
        '\u{25b2}', '\u{25bc}', '\u{25c0}', '\u{25b6}', '\u{2713}', '\u{25cf}',
    ] {
        assert!(!text.contains(symbol), "{text}");
    }
    assert!(!text.contains("about"));

    // A wrong-pitch note: a solid ring before its words; 1 ms is on the beat.
    let rows = take_page::note_detail_rows(&report, "n2", false);
    let cell = |label: &str| {
        rows.iter()
            .find(|r| r.label == label)
            .and_then(|r| r.cell.clone())
            .unwrap()
    };
    assert_eq!(cell(&tr("Status")).symbol, Some(Symbol::WrongPitch));
    assert_eq!(cell(&tr("Status")).words, tr("Wrong pitch"));
    let sharp = figure_cell(&cell(&tr("Deviation (cents)")), GaugeSize::Regular);
    assert!(gauges(&sharp)[0].scale().position > 0.0);
    // On the beat: the marker sits on the target and there is no note symbol.
    let onset = figure_cell(&cell(&tr("Onset")), GaugeSize::Regular);
    let g = gauges(&onset);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].scale().position, 0.0);
    assert!(shapes(&onset).is_empty());
    assert_eq!(onset.tooltip_text().as_deref(), Some("on the beat"));

    // A note that was not played: a dashed ring before "Missed".
    let rows = take_page::note_detail_rows(&report, "n3", false);
    assert_eq!(rows.len(), 1);
    let missed = figure_cell(rows[0].cell.as_ref().unwrap(), GaugeSize::Regular);
    assert!(gauges(&missed).is_empty());
    assert_eq!(shapes(&missed), [Shape::Symbol(Symbol::Missed)]);
    assert_eq!(label_texts(&missed), [tr("Missed")]);

    // The milliseconds byline is in steps of ten and only when asked for.
    let rows = take_page::note_detail_rows(&report, "n1", true);
    let onset_row = rows.iter().find(|r| r.label == tr("Onset")).unwrap();
    assert_eq!(onset_row.byline, "-130 ms");
    assert!(
        take_page::details_text(&rows).contains("1/16 note early, -130 ms"),
        "{}",
        take_page::details_text(&rows)
    );
    let rows = take_page::note_detail_rows(&report, "n1", false);
    assert!(rows.iter().all(|r| r.byline.is_empty()));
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
                .any(|r| r.label == take_page::occurrence_text(n)),
            "occurrence {} missing: {rows:?}",
            take_page::occurrence_text(n)
        );
        assert!(
            rows.iter()
                .any(|r| r.cell.as_ref() == Some(&take_page::cents_cell(n))),
            "cents of {} missing",
            take_page::occurrence_text(n)
        );
    }

    // Each playing has its own pair of scales.
    let playings = report.notes.iter().filter(|n| n.note_id == id).count();
    let panel = gauges(s.page.panel().widget().upcast_ref());
    assert_eq!(panel.len(), 2 * playings, "a pair of scales per playing");
    assert!(panel.iter().all(|g| g.size() == GaugeSize::Regular));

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
    // Only the status, the reason and the concert pitch are shown.
    let glance = s.page.glance();
    let status = glance.status.as_ref().expect("a status line");
    assert_eq!(status.outcome, words);
    assert!(status.reason.contains(&reason.message), "{}", status.reason);
    assert!(glance.tempo.is_none() && glance.accuracy.is_none());
    assert_eq!(
        glance.pitch.as_ref().map(|p| p.hz),
        report
            .tuning_offset_cents
            .filter(|_| outcome == Outcome::LowConfidence)
            .map(hindsight_app::present::glance::concert_pitch_hz)
    );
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
    // The one-sentence comparison sits under the tiles; the rest is behind About this analysis.
    let shown = all_text(s.page.page());
    assert!(has(&shown, &tr("Same result as before")));
    let about = s.page.about_data();
    assert_eq!(about.versions, version_line(&latest, &records[1].versions));
    let comparison = about.comparison.expect("a comparison");
    assert_eq!(comparison.line, tr("Same result as before"));
    assert_eq!(
        comparison.previous.versions,
        version_line(&previous, &records[0].versions)
    );
    assert_eq!(
        comparison.latest.versions,
        version_line(&latest, &records[1].versions)
    );
    assert_eq!(about.previous.len(), 1);
    assert_eq!(about.previous[0].id, records[0].report_id);
    assert_eq!(
        about.previous[0].line,
        version_line(&previous, &records[0].versions)
    );

    // The previous report is reachable and shown whole, with the way back.
    assert!(!s.page.earlier_banner().is_revealed());
    s.page.show_earlier_report(&records[0].report_id);
    assert_eq!(
        s.page.shown_report().unwrap().common.id,
        records[0].report_id
    );
    assert!(s.page.earlier_banner().is_revealed());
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
    assert_eq!(comparison_line(&same), tr("Same result as before"));
    let changed = ReportComparison {
        outcome: ComparisonOutcome::Changed {
            tuning_offset: (Some(-3.2), Some(-2.9)),
            notes_changed: 4,
            notes_compared: 9,
        },
        ..same
    };
    assert_eq!(
        comparison_line(&changed),
        tr("Result changed: tuning offset {a} → {b} cents, {n} of {m} notes differ")
            .replace("{a}", "-3")
            .replace("{b}", "-3")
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
    let pitch = s.page.glance().pitch.expect("a pitch tile");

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
    let failed = session
        .engine()
        .unwrap()
        .analyses(&s.take)
        .unwrap()
        .pop()
        .unwrap();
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
    assert_eq!(s.page.glance().pitch, Some(pitch));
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
