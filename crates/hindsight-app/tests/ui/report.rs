//! The take page against reports the engine made from the fixture score and recordings:
//! states while analysing, the side panel, note details, occurrences, low confidence, Analyse
//! Again.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::gdk;
use gtk::prelude::GtkWindowExt;
use gtk4 as gtk;
use hindsight_app::present::compare::{ComparisonOutcome, ReportComparison};
use hindsight_app::present::errors::{ErrorContext, reason_sentence};
use hindsight_app::present::format;
use hindsight_app::present::glance::Glance;
use hindsight_app::present::import::PendingImport;
use hindsight_app::present::marks::{OccurrenceChoice, marks};
use hindsight_app::present::onset;
use hindsight_app::present::symbols::{self, CentsRange, ScaleKind, Symbol};
use hindsight_app::session::{ImportReply, Session};
use hindsight_core::{
    AnalysisState, DeclaredProvenance, EngineConfig, MatchStatus, Outcome, ReviewStatus, ScoreId,
    TakeId, TakeReport, Versions,
};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::support::{self, TempDir, TestSession};
use crate::ui::glance_panel::{
    GlancePanel, Playing, ROW_CLASS, STACK_CLASS, SlotStack, comparison_line, version_line,
    wrap_box,
};
use crate::ui::scale_gauge::{GaugeSize, ScaleGauge, gauge_extent};
use crate::ui::score_canvas::ScoreCanvas;
use crate::ui::symbol_icon::{Shape, SymbolIcon, figure_cell, names as symbol_names};
use crate::ui::take_page::{
    self, Content, DetailRow, DetailStyle, TakePage, cents_cell, onset_cell, playing_slots,
};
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
            "report::playing_slots_count_the_most_playings_of_a_note",
            slot_counts,
        ),
        Test::new(
            "report::details_show_only_the_playings_of_the_selected_note",
            details_show_only_the_selection,
        ),
        Test::new(
            "report::details_show_only_the_playings_for_every_kind_of_note",
            details_show_only_the_selection_for_every_kind,
        ),
        Test::new(
            "report::hidden_slots_are_neither_announced_nor_focusable",
            hidden_slots,
        ),
        Test::new(
            "report::the_milliseconds_change_no_size",
            milliseconds_change_no_size,
        ),
        Test::new(
            "report::scales_fill_the_panel_and_keep_their_minimum_while_the_window_narrows",
            scales_fill_the_panel,
        ),
        Test::new(
            "report::scales_grow_with_the_panel",
            scales_grow_with_the_panel,
        ),
        Test::new(
            "report::the_label_breaks_at_the_same_width_for_every_note",
            label_breaks_alike,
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
    let style = DetailStyle::default();
    assert_eq!(
        cell(&tr("Deviation (cents)")),
        cents_cell(note, style.cents)
    );
    assert_eq!(
        cell(&tr("Onset")),
        onset_cell(note, style.onset, style.milliseconds)
    );
    assert_eq!(cell(&tr("Status")), symbols::status_cell(note.status));

    // No number stands beside a scale: the amount is the tooltip. The milliseconds stay out
    // until asked for.
    let cents = cents_cell(note, style.cents);
    assert!(cents.text.is_empty() && cents.symbol.is_none());
    let beats = note.onset_deviation_beats.expect("a beats figure");
    let ms = format::ms_magnitude_text(note.onset_deviation_ms.expect("milliseconds").abs());
    let plain = onset_cell(note, style.onset, false);
    assert_eq!(plain.words, onset::note_fraction(beats).words);
    assert!(plain.text.is_empty());
    let text = s.page.details_text();
    assert!(!text.contains(&ms), "{text}");
    assert!(!text.contains("(ms)"), "{text}");
    assert!(text.contains(&plain.words), "{text}");
    assert!(text.contains(&cents.words), "{text}");
    assert!(!text.contains("about"), "{text}");
    assert_eq!(s.page.announcements().last(), Some(&text));
    // The words are the tooltip of the figure's cell.
    let shown = all_text(s.page.page());
    assert!(has(&shown, &cents.words));
    assert!(has(&shown, &plain.words));
    assert!(!has(&shown, &ms), "{shown:?}");
    // The panel is open, so the one-line details under the notation stay hidden.
    assert!(!s.page.details_line().is_visible());

    // The setting adds the milliseconds to the onset words, in the rows, the tooltip and the text
    // that is announced next, and takes them away again.
    s.ts.session.set_show_milliseconds(true);
    s.page.refresh();
    let with_ms = onset_cell(note, style.onset, true);
    assert_eq!(with_ms.words, format!("{}, {ms}", plain.words));
    assert_eq!(with_ms.scale, plain.scale, "the scale does not change");
    let rows = s.page.detail_rows();
    let onset_row = rows.iter().find(|r| r.label == tr("Onset")).unwrap();
    assert_eq!(onset_row.cell, Some(with_ms.clone()));
    let text = s.page.details_text();
    assert!(text.contains(&with_ms.words), "{text}");
    assert!(has(&all_text(s.page.page()), &with_ms.words));
    s.page.select_note(&id);
    assert_eq!(s.page.announcements().last(), Some(&text));
    s.ts.session.set_show_milliseconds(false);
    s.page.refresh();
    assert_eq!(
        s.page
            .detail_rows()
            .iter()
            .find(|r| r.label == tr("Onset"))
            .and_then(|r| r.cell.clone()),
        Some(plain)
    );
    assert!(!has(&all_text(s.page.page()), &ms));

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
    // With nothing selected there is nothing to show in one line.
    assert!(!s.page.details_line().is_visible());
    assert!(s.page.detail_rows().is_empty());
    assert!(cell_widgets(s.page.details_line().upcast_ref()).is_empty());
    assert!(gauges(s.page.details_line().upcast_ref()).is_empty());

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
        assert!(label_texts(widget).len() <= usize::from(cell.scale.is_none()));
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
    cell.symbol.map(Shape::Symbol).into_iter().collect()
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
    let mut no_figures = reports::note("n4", "1", 1, 1, MatchStatus::Correct, None, None);
    no_figures.string = None;
    let report = reports::analysed(
        vec![flat_early, wrong, no_figures],
        vec![reports::missed("n3", "1", 1)],
        vec![],
        vec![],
    );

    let plain = DetailStyle::default();
    let rows = take_page::note_detail_rows(&report, "n1", plain);
    let labels: Vec<_> = rows.iter().map(|r| r.label.clone()).collect();
    assert_eq!(labels, [tr("Deviation (cents)"), tr("Onset"), tr("Status")]);
    let widgets: Vec<_> = rows
        .iter()
        .map(|r| figure_cell(r.cell.as_ref().unwrap(), GaugeSize::Regular))
        .collect();
    // Cents: a scale with the marker left of the target and nothing beside it; the amount and the
    // direction are the tooltip.
    let g = gauges(&widgets[0]);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].size(), GaugeSize::Regular);
    assert_eq!(g[0].scale().kind, ScaleKind::Cents);
    assert!(g[0].scale().position < 0.0, "{:?}", g[0].scale());
    assert!(shapes(&widgets[0]).is_empty());
    assert!(label_texts(&widgets[0]).is_empty());
    assert_eq!(
        only_child(&widgets[0]),
        g[0].clone().upcast::<gtk::Widget>()
    );
    assert_eq!(widgets[0].tooltip_text().as_deref(), Some("17 cents flat"));
    // Onset: a scale with the marker left of the target, and no visible words.
    let g = gauges(&widgets[1]);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].scale().kind, ScaleKind::Onset);
    assert!(g[0].scale().position < 0.0, "{:?}", g[0].scale());
    assert!(shapes(&widgets[1]).is_empty());
    assert!(label_texts(&widgets[1]).is_empty());
    assert_eq!(
        only_child(&widgets[1]),
        g[0].clone().upcast::<gtk::Widget>()
    );
    assert_eq!(
        widgets[1].tooltip_text().as_deref(),
        Some("1/16 note early")
    );
    // Status: a check mark before its word, and no scale.
    assert!(gauges(&widgets[2]).is_empty());
    assert_eq!(shapes(&widgets[2]), [Shape::Symbol(Symbol::Correct)]);
    assert_eq!(label_texts(&widgets[2]), [tr("Correct")]);
    for (w, row) in widgets.iter().zip(&rows) {
        assert!(w.is_focusable(), "a cell takes focus so its tooltip shows");
        assert!(gtk::test_accessible_has_property(
            w,
            gtk::AccessibleProperty::Description
        ));
        assert!(gtk::test_accessible_has_property(
            w,
            gtk::AccessibleProperty::Label
        ));
        assert_eq!(
            w.tooltip_text().map(String::from),
            tooltip_of(row.cell.as_ref().unwrap())
        );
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
    let rows = take_page::note_detail_rows(&report, "n2", plain);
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
    let rows = take_page::note_detail_rows(&report, "n3", plain);
    assert_eq!(rows.len(), 1);
    let missed = figure_cell(rows[0].cell.as_ref().unwrap(), GaugeSize::Regular);
    assert!(gauges(&missed).is_empty());
    assert_eq!(shapes(&missed), [Shape::Symbol(Symbol::Missed)]);
    assert_eq!(label_texts(&missed), [tr("Missed")]);

    // A figure the engine did not give is a dash with no scale and no tooltip, as tall as a scale.
    let rows = take_page::note_detail_rows(&report, "n4", plain);
    assert_eq!(rows.len(), 3);
    for row in &rows[..2] {
        let cell = row.cell.as_ref().unwrap();
        let dash = figure_cell(cell, GaugeSize::Regular);
        assert!(gauges(&dash).is_empty() && shapes(&dash).is_empty());
        assert_eq!(label_texts(&dash), ["\u{2013}"]);
        assert_eq!(dash.tooltip_text(), None);
        assert_eq!(cell.spoken(), "\u{2013}");
    }
    assert!(take_page::details_text(&rows).contains("\u{2013}"));

    // The milliseconds are in steps of ten, in the onset words only and only when asked for.
    let with_ms = DetailStyle {
        milliseconds: true,
        ..plain
    };
    let rows = take_page::note_detail_rows(&report, "n1", with_ms);
    let onset_cell = rows
        .iter()
        .find(|r| r.label == tr("Onset"))
        .and_then(|r| r.cell.clone())
        .unwrap();
    assert_eq!(onset_cell.words, "1/16 note early, 130 ms");
    assert!(onset_cell.text.is_empty());
    assert!(
        take_page::details_text(&rows).contains("1/16 note early, 130 ms"),
        "{}",
        take_page::details_text(&rows)
    );
    let widget = figure_cell(&onset_cell, GaugeSize::Regular);
    assert_eq!(
        widget.tooltip_text().as_deref(),
        Some("1/16 note early, 130 ms")
    );
    assert!(label_texts(&widget).is_empty());
    let rows = take_page::note_detail_rows(&report, "n2", with_ms);
    let on_beat = rows.iter().find(|r| r.label == tr("Onset")).unwrap();
    assert_eq!(on_beat.cell.as_ref().unwrap().words, "on the beat, 0 ms");
    let rows = take_page::note_detail_rows(&report, "n1", plain);
    assert!(!take_page::details_text(&rows).contains("ms"));
}

/// The one child of `widget`; it has no other.
fn only_child(widget: &gtk::Widget) -> gtk::Widget {
    let child = widget.first_child().expect("a child");
    assert!(child.next_sibling().is_none(), "one child only");
    child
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
                .any(|r| r.cell.as_ref() == Some(&take_page::cents_cell(n, CentsRange::Normal))),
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

/// One report with a note of every kind the details meet: played once, twice and three times (the
/// third time missed), only missed, with no figures, and one more played once.
fn kinds_report() -> TakeReport {
    let mut no_figures = reports::note("nf", "3", 1, 1, MatchStatus::Correct, None, None);
    no_figures.string = None;
    reports::analysed(
        vec![
            reports::note(
                "one",
                "1",
                1,
                1,
                MatchStatus::Correct,
                Some(-17.4),
                Some(-125.0),
            ),
            reports::note(
                "two",
                "1",
                1,
                1,
                MatchStatus::Correct,
                Some(3.0),
                Some(40.0),
            ),
            reports::note(
                "two",
                "1",
                2,
                1,
                MatchStatus::WrongPitch,
                Some(80.0),
                Some(500.0),
            ),
            reports::note(
                "three",
                "2",
                1,
                1,
                MatchStatus::Correct,
                Some(-2.0),
                Some(-10.0),
            ),
            reports::note(
                "three",
                "2",
                2,
                1,
                MatchStatus::WrongPitch,
                Some(21.0),
                Some(260.0),
            ),
            no_figures,
            reports::note(
                "late",
                "4",
                1,
                1,
                MatchStatus::Correct,
                Some(12.0),
                Some(90.0),
            ),
        ],
        vec![
            reports::missed("three", "2", 3),
            reports::missed("gone", "5", 1),
        ],
        vec![],
        vec![],
    )
}

/// The ids of [`kinds_report`], with the selection steps of the stability tests: `None` is no
/// selection.
const KINDS: [Option<&str>; 11] = [
    None,
    Some("one"),
    Some("two"),
    Some("three"),
    Some("one"),
    Some("gone"),
    Some("nf"),
    None,
    Some("three"),
    Some("late"),
    None,
];

/// What the slots hold for `rows`: a playing per heading, or one playing without a heading; the
/// cells fill the rows from the end, so a missed note's status lands in the status row.
fn playings_of(rows: &[DetailRow]) -> Vec<Playing> {
    let mut out = Vec::new();
    let mut heading = String::new();
    let mut group: Vec<symbols::Cell> = Vec::new();
    let mut flush = |heading: &mut String, group: &mut Vec<symbols::Cell>| {
        if group.is_empty() && heading.is_empty() {
            return;
        }
        let mut cells = [None, None, None];
        let offset = 3 - group.len().min(3);
        for (i, cell) in group.drain(..).take(3).enumerate() {
            cells[offset + i] = Some(cell);
        }
        out.push(Playing {
            heading: std::mem::take(heading),
            cells,
        });
    };
    for row in rows {
        match &row.cell {
            None => {
                flush(&mut heading, &mut group);
                heading = row.label.clone();
            }
            Some(cell) => group.push(cell.clone()),
        }
    }
    flush(&mut heading, &mut group);
    out
}

/// The three labels of the rows.
fn row_labels() -> [String; 3] {
    [tr("Deviation (cents)"), tr("Onset"), tr("Status")]
}

/// A one-line version as the take page builds it.
fn line_box() -> gtk::Box {
    let line = wrap_box(18, 4);
    line.set_halign(gtk::Align::Start);
    line.set_margin_start(12);
    line.set_margin_end(12);
    line.set_margin_top(8);
    line.set_margin_bottom(8);
    line
}

/// The panel's details and the one-line version for `slots` playings, in one window.
struct Stacks {
    window: gtk::Window,
    _panel: GlancePanel,
    stack: SlotStack,
    line_box: gtk::Box,
    line: SlotStack,
}

impl Stacks {
    fn new(slots: usize, width: i32) -> Stacks {
        let panel = GlancePanel::new();
        let stack = SlotStack::new_panel(slots, &row_labels());
        panel.set_details(Some(&stack));
        let line_box = line_box();
        let line = SlotStack::new_line(&line_box, slots, &row_labels());
        panel.widget().set_vexpand(true);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(panel.widget());
        content.append(&line_box);
        let window = gtk::Window::builder()
            .application(&test_app())
            .default_width(width)
            .default_height(900)
            .child(&content)
            .build();
        window.present();
        assert!(support::wait_for(|| line_box.is_mapped()));
        let stacks = Stacks {
            window,
            _panel: panel,
            stack,
            line_box,
            line,
        };
        stacks.fill(&[]);
        stacks
    }

    fn fill(&self, playings: &[Playing]) {
        self.stack.fill(playings);
        self.line.fill(playings);
        support::settle();
        settle_layout(self.window.upcast_ref());
    }

    /// Shows the details of `id` in `report`, or none.
    fn select(&self, report: &TakeReport, id: Option<&str>) -> Vec<DetailRow> {
        let rows = id.map_or_else(Vec::new, |id| {
            take_page::note_detail_rows(report, id, DetailStyle::default())
        });
        self.fill(&playings_of(&rows));
        rows
    }

    /// Resizes the window to `width` and returns the width it got.
    fn resize(&self, width: i32) -> i32 {
        resize_to(&self.window, width)
    }
}

/// Resizes `window` as far as its content allows toward `width` and returns the width it got.
fn resize_to(window: &gtk::Window, width: i32) -> i32 {
    let mut tries = 0;
    support::wait_for(|| {
        tries += 1;
        if tries % 20 == 1 {
            window.set_default_size(width, window.height().max(200));
        }
        window.width() == width
    });
    // A window cannot get narrower than its content, so the answer is where it settled.
    support::run_until(Duration::from_millis(150), || false);
    window.width()
}

/// The rounded bounds of `widget` in `to`, or none while it is not placed.
fn bounds_in(widget: &gtk::Widget, to: &gtk::Widget) -> Option<[i32; 4]> {
    widget.compute_bounds(to).map(|r| {
        [
            r.x().round() as i32,
            r.y().round() as i32,
            r.width().round() as i32,
            r.height().round() as i32,
        ]
    })
}

/// The allocated bounds in `to` of `root` and everything below it that does not hold a figure: the
/// slots, rows, labels and holders, in order. A shown figure comes and goes, the room it fills
/// does not.
fn frames(root: &gtk::Widget, to: &gtk::Widget) -> Vec<(String, Option<[i32; 4]>)> {
    fn walk(
        widget: &gtk::Widget,
        to: &gtk::Widget,
        path: String,
        out: &mut Vec<(String, Option<[i32; 4]>)>,
    ) {
        if widget.widget_name() == symbol_names::CELL
            || widget.widget_name() == crate::ui::glance_panel::names::DETAILS_PLACEHOLDER
        {
            return;
        }
        out.push((
            format!("{path} {}", widget.type_().name()),
            bounds_in(widget, to),
        ));
        let mut n = 0;
        let mut child = widget.first_child();
        while let Some(c) = child {
            walk(&c, to, format!("{path}/{n}"), out);
            n += 1;
            child = c.next_sibling();
        }
    }
    let mut out = Vec::new();
    walk(root, to, String::new(), &mut out);
    out
}

/// Asserts that `now` has the same widgets in the same places and sizes as `before`.
fn assert_same_frames(
    before: &[(String, Option<[i32; 4]>)],
    now: &[(String, Option<[i32; 4]>)],
    step: &str,
) {
    assert_eq!(before.len(), now.len(), "{step}: the widget tree changed");
    for (b, n) in before.iter().zip(now) {
        assert_eq!(b, n, "{step}: {} moved or changed size", b.0);
    }
}

/// The cells below `root` that hold a figure.
fn shown_cells(root: &gtk::Widget) -> Vec<gtk::Widget> {
    cell_widgets(root)
}

/// Every shown cell lies inside the room its holder keeps for it, at the holder's start.
fn assert_cells_inside_holders(root: &gtk::Widget, to: &gtk::Widget, step: &str) {
    for cell in shown_cells(root) {
        let holder = cell.parent().expect("a holder");
        let (c, h) = (
            bounds_in(&cell, to).expect("placed cell"),
            bounds_in(&holder, to).expect("placed holder"),
        );
        assert_eq!(c[0], h[0], "{step}: a cell starts where its holder does");
        assert!(
            c[2] <= h[2] && c[1] >= h[1] && c[1] + c[3] <= h[1] + h[3],
            "{step}: a cell fits its holder: {c:?} in {h:?}"
        );
    }
}

/// A scale cell holds its gauge and nothing else, with the words as tooltip and description.
fn assert_scale_cells_bare(root: &gtk::Widget) {
    for cell in shown_cells(root) {
        let gauge = gauges(&cell);
        if gauge.is_empty() {
            continue;
        }
        assert_eq!(gauge.len(), 1);
        assert_eq!(only_child(&cell), gauge[0].clone().upcast::<gtk::Widget>());
        assert!(label_texts(&cell).is_empty());
        assert!(
            cell.tooltip_text().is_some_and(|t| !t.is_empty()),
            "a scale has its words as tooltip"
        );
        assert!(gtk::test_accessible_has_property(
            &cell,
            gtk::AccessibleProperty::Description
        ));
        assert!(cell.is_focusable());
    }
}

/// How many playings the most-played note of a report has: one, two and three, a missed one counts.
fn slot_counts() {
    let kinds = kinds_report();
    assert_eq!(playing_slots(&kinds), 3);
    let only = |ids: &[&str]| {
        let mut report = kinds_report();
        report.notes.retain(|n| ids.contains(&n.note_id.as_str()));
        report.missed.retain(|m| ids.contains(&m.note_id.as_str()));
        playing_slots(&report)
    };
    assert_eq!(only(&["one"]), 1);
    assert_eq!(only(&["two"]), 2);
    assert_eq!(only(&["three"]), 3);
    assert_eq!(only(&["gone"]), 1, "a note that was only missed");
    assert_eq!(only(&["one", "gone", "late"]), 1);
    assert_eq!(only(&["one", "two"]), 2);
    assert_eq!(only(&["nf"]), 1);
    assert_eq!(only(&[]), 1, "at least one");
    let played_and_missed = reports::analysed(
        vec![reports::correct("a", 0.0, 0.0)],
        vec![reports::missed("a", "1", 2)],
        vec![],
        vec![],
    );
    assert_eq!(playing_slots(&played_and_missed), 2);
}

/// Runs the main loop for `ms` milliseconds, so animations end.
fn pause(ms: u64) {
    support::run_until(Duration::from_millis(ms), || false);
}

/// The ids of the notes with the given number of playings in `report`.
fn notes_played(report: &TakeReport, times: usize) -> Vec<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for n in &report.notes {
        *counts.entry(n.note_id.as_str()).or_default() += 1;
    }
    counts
        .into_iter()
        .filter(|(_, n)| *n == times)
        .map(|(id, _)| id.to_string())
        .collect()
}

/// Lets the main loop run until `root` and everything below it keep their sizes.
pub fn settle_layout(root: &gtk::Widget) {
    support::settle();
    support::settled(|| {
        all_widgets(root)
            .iter()
            .map(|w| (w.width(), w.height()))
            .collect::<Vec<_>>()
    });
}

/// Whether `widget` and every ancestor below `root` is set visible.
fn shown_in(widget: &gtk::Widget, root: &gtk::Widget) -> bool {
    let mut at = Some(widget.clone());
    while let Some(w) = at {
        if &w == root {
            return true;
        }
        if !w.get_visible() {
            return false;
        }
        at = w.parent();
    }
    true
}

/// Every widget at and below `widget`.
fn all_widgets(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut out = vec![widget.clone()];
    let mut child = widget.first_child();
    while let Some(c) = child {
        out.extend(all_widgets(&c));
        child = c.next_sibling();
    }
    out
}

/// Asserts that `root` shows exactly the headings and rows of `playings`: every other heading and
/// row is hidden and holds no figure. `rules` is whether `root` has a rule between playings.
fn assert_shows_only(root: &gtk::Widget, playings: &[Playing], rules: bool, step: &str) {
    let labels = row_labels();
    let expected: Vec<String> = playings
        .iter()
        .flat_map(|p| {
            p.cells
                .iter()
                .enumerate()
                .filter(|(_, c)| c.is_some())
                .map(|(i, _)| labels[i].clone())
                .collect::<Vec<_>>()
        })
        .collect();
    let rows = row_boxes(root);
    let mut shown = Vec::new();
    for row in &rows {
        let holder = row.last_child().expect("a holder");
        if shown_in(row.upcast_ref(), root) {
            assert!(
                holder.first_child().is_some() && holder.first_child() == holder.last_child(),
                "{step}: a shown row holds one cell"
            );
            shown.push(label_texts(&row.first_child().expect("a label")).remove(0));
        } else {
            assert!(
                holder.first_child().is_none(),
                "{step}: a hidden row holds a cell"
            );
            assert!(cell_widgets(row.upcast_ref()).is_empty(), "{step}");
            assert!(gauges(row.upcast_ref()).is_empty(), "{step}");
        }
    }
    assert_eq!(shown, expected, "{step}: the shown rows");
    assert_eq!(cell_widgets(root).len(), expected.len(), "{step}");

    let headings: Vec<gtk::Label> = all_widgets(root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .filter(|l| l.has_css_class("heading"))
        .collect();
    let mut shown_headings = Vec::new();
    for heading in &headings {
        let shown = shown_in(heading.upcast_ref(), root);
        assert_eq!(shown, !heading.text().is_empty(), "{step}: a heading");
        if shown {
            shown_headings.push(heading.text().to_string());
        }
    }
    let wanted: Vec<String> = playings
        .iter()
        .map(|p| p.heading.clone())
        .filter(|h| !h.is_empty())
        .collect();
    assert_eq!(shown_headings, wanted, "{step}: the shown headings");

    if rules {
        let rules = all_widgets(root)
            .into_iter()
            .filter(|w| w.is::<gtk::Separator>() && shown_in(w, root))
            .count();
        assert_eq!(rules, playings.len().saturating_sub(1), "{step}: the rules");
    }
}

/// Clicking through the notes of a real take shows only the playings of the selected note, in the
/// panel's details and in the one-line version, with the panel open and with it hidden.
fn details_show_only_the_selection() {
    let s = analysed("scale_g_major.musicxml", "scale_g_major_restart.webm");
    let report = s.report();
    assert!(support::wait_for(|| s.page.canvas().layout().is_some()));
    let once = notes_played(&report, 1);
    let twice = notes_played(&report, 2);
    assert!(once.len() > 3 && twice.len() >= 2, "{once:?} {twice:?}");
    assert_eq!(playing_slots(&report), 2);

    let steps: Vec<Option<&String>> = vec![
        None,
        Some(&once[0]),
        Some(&twice[0]),
        Some(&once[once.len() - 1]),
        Some(&twice[1]),
        Some(&once[once.len() / 2]),
        None,
        Some(&twice[0]),
        None,
    ];
    let page = s.page.page().clone().upcast::<gtk::Widget>();
    let host: gtk::Widget = s.page.panel().details_host().clone().upcast();
    let line: gtk::Widget = s.page.details_line().clone().upcast();
    let select = |id: Option<&String>| {
        match id {
            Some(id) => s.page.select_note(id),
            None => {
                press(s.page.canvas(), gdk::Key::Escape);
            }
        }
        support::settle();
        settle_layout(&page);
    };
    let placeholder = find_named(&host, crate::ui::glance_panel::names::DETAILS_PLACEHOLDER)
        .expect("the placeholder is part of the details");
    let mut heights: BTreeMap<usize, Vec<i32>> = BTreeMap::new();
    let check = |panel_open: bool, heights: &mut BTreeMap<usize, Vec<i32>>| {
        select(None);
        let phase = if panel_open { "panel" } else { "one line" };
        for (n, id) in steps.iter().enumerate() {
            select(*id);
            let step = format!("{phase}, step {n} ({id:?})");
            let playings = id.map_or_else(Vec::new, |id| {
                playings_of(&take_page::note_detail_rows(
                    &report,
                    id,
                    DetailStyle::default(),
                ))
            });
            assert_shows_only(&host, &playings, true, &step);
            assert_shows_only(&line, &playings, false, &step);
            for root in [&host, &line] {
                assert_cells_inside_holders(root, &page, &step);
                assert_scale_cells_bare(root);
            }
            assert_eq!(placeholder.is_visible(), id.is_none(), "{step}");
            assert_eq!(
                line.is_visible(),
                id.is_some() && !panel_open,
                "{step}: the one-line version shows with the panel hidden and a note selected: {:?}",
                s.page.detail_rows()
            );
            if panel_open {
                heights
                    .entry(playings.len())
                    .or_default()
                    .push(host.height());
            }
        }
    };

    assert!(s.page.split_view().shows_sidebar());
    check(true, &mut heights);
    assert_eq!(
        label_texts(&placeholder),
        [tr("Select a note to see how it was played")]
    );
    // The panel's details are as large as the playings they show.
    for sizes in heights.values() {
        assert!(sizes.windows(2).all(|w| w[0] == w[1]), "{heights:?}");
    }
    assert!(heights[&2][0] > heights[&1][0], "{heights:?}");
    assert!(heights[&1][0] > 0 && heights[&0][0] > 0, "{heights:?}");

    s.page
        .page()
        .activate_action("take.toggle-panel", None)
        .unwrap();
    pause(600);
    assert!(!s.page.split_view().shows_sidebar());
    check(false, &mut heights);
}

/// The same for every kind of note: one, two and three playings, a missed one, a missing figure and
/// no selection.
fn details_show_only_the_selection_for_every_kind() {
    let report = kinds_report();
    let stacks = Stacks::new(playing_slots(&report), 500);
    let window: gtk::Widget = stacks.window.clone().upcast();
    let stack = stacks.stack.widget().clone();
    let line = stacks.line_box.clone().upcast::<gtk::Widget>();
    let placeholder = find_named(&stack, crate::ui::glance_panel::names::DETAILS_PLACEHOLDER)
        .expect("the placeholder");
    let mut heights = BTreeMap::new();
    for (n, id) in KINDS.iter().enumerate() {
        let rows = stacks.select(&report, *id);
        let playings = playings_of(&rows);
        let step = format!("step {n} ({id:?})");
        assert_shows_only(&stack, &playings, true, &step);
        assert_shows_only(&line, &playings, false, &step);
        for root in [&stack, &line] {
            assert_cells_inside_holders(root, &window, &step);
            assert_scale_cells_bare(root);
        }
        assert_eq!(placeholder.is_visible(), id.is_none(), "{step}");
        assert_eq!(
            label_texts(&placeholder),
            [tr("Select a note to see how it was played")]
        );
        let height = stack.height();
        assert_eq!(*heights.entry(*id).or_insert(height), height, "{step}");
    }
    // The details are as large as the playings they show.
    let height = |id: &str| heights[&Some(id)];
    assert!(height("one") < height("two"), "{heights:?}");
    assert!(height("two") < height("three"), "{heights:?}");
    assert!(height("gone") < height("one"), "{heights:?}");
}

/// Hidden slots are not announced and take no focus; shown cells are, and do.
fn hidden_slots() {
    let report = kinds_report();
    let stacks = Stacks::new(playing_slots(&report), 500);
    let window = stacks.window.clone();
    for (n, id) in KINDS.iter().enumerate() {
        let rows = stacks.select(&report, *id);
        let step = format!("step {n} ({id:?})");
        let filled: Vec<&DetailRow> = rows.iter().filter(|r| r.cell.is_some()).collect();
        for root in [
            stacks.stack.widget(),
            stacks.line_box.upcast_ref::<gtk::Widget>(),
        ] {
            let shown = shown_cells(root);
            assert_eq!(shown.len(), filled.len(), "{step}");
            for (cell, row) in shown.iter().zip(&filled) {
                assert!(cell.is_focusable(), "{step}");
                let words = row.cell.as_ref().unwrap().spoken().to_string();
                assert!(
                    cell.tooltip_text()
                        .map_or(words == "\u{2013}", |t| t == words),
                    "{step}: {words}"
                );
            }
            // Nothing is announced or focusable outside the shown rows.
            for widget in all_widgets(root) {
                if !shown_in(&widget, root) && widget != *root {
                    assert!(
                        widget.tooltip_text().is_none() && widget.tooltip_markup().is_none(),
                        "{step}"
                    );
                }
            }
            let reachable: Vec<gtk::Widget> = focusable(root)
                .into_iter()
                .filter(|w| w != root && shown_in(w, root))
                .collect();
            assert_eq!(reachable, shown, "{step}: only shown cells take focus");
        }
    }

    // Keyboard focus: the shown cells of a note take it.
    let rows = stacks.select(&report, Some("three"));
    let cells = shown_cells(stacks.stack.widget());
    assert_eq!(
        cells.len(),
        rows.iter().filter(|r| r.cell.is_some()).count()
    );
    // Tab itself cannot be driven here: the window is never the active one under the test
    // compositor. A shown cell takes focus when asked.
    for cell in &cells {
        assert!(cell.grab_focus());
        assert_eq!(GtkWindowExt::focus(&window).as_ref(), Some(cell));
    }
}

/// The widgets at and below `widget` that take focus.
fn focusable(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut out = Vec::new();
    if widget.is_focusable() {
        out.push(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        out.extend(focusable(&c));
        child = c.next_sibling();
    }
    out
}

/// The row layouts below `root`: a wrapping box of a label and a cell each.
fn row_boxes(root: &gtk::Widget) -> Vec<gtk::Box> {
    let mut out = Vec::new();
    let mut child = root.first_child();
    while let Some(c) = child {
        if let Some(row) = c.downcast_ref::<gtk::Box>()
            && row.has_css_class(ROW_CLASS)
        {
            out.push(row.clone());
        }
        out.extend(row_boxes(&c));
        child = c.next_sibling();
    }
    out
}

/// Whether a row has put its cell below its label.
fn wrapped(row: &gtk::Box) -> bool {
    let part = |w: Option<gtk::Widget>| {
        w.and_then(|w| bounds_in(&w, row.upcast_ref()))
            .expect("a placed part")
    };
    let label = part(row.first_child());
    let cell = part(row.last_child());
    cell[1] >= label[1] + label[3]
}

/// The wrap flags of the first rows `root` shows: the first playing's rows, whatever the note.
fn first_flags(root: &gtk::Widget) -> Vec<bool> {
    row_boxes(root)
        .iter()
        .filter(|r| shown_in(r.upcast_ref(), root))
        .take(3)
        .map(wrapped)
        .collect()
}

/// The milliseconds go into the onset words and change nothing that can be seen to move.
fn milliseconds_change_no_size() {
    let s = analysed("scale_g_major.musicxml", "scale_g_major_restart.webm");
    let report = s.report();
    assert!(support::wait_for(|| s.page.canvas().layout().is_some()));
    let id = notes_played(&report, 2).remove(0);
    let page = s.page.page().clone().upcast::<gtk::Widget>();
    let host: gtk::Widget = s.page.panel().details_host().clone().upcast();
    s.page.select_note(&id);
    settle_layout(&page);

    let ms: Vec<String> = report
        .notes
        .iter()
        .filter(|n| n.note_id == id)
        .map(|n| format::ms_magnitude_text(n.onset_deviation_ms.unwrap().abs()))
        .collect();
    let scales =
        |root: &gtk::Widget| -> Vec<_> { gauges(root).iter().map(ScaleGauge::scale).collect() };
    let words = |root: &gtk::Widget| -> Vec<String> {
        shown_cells(root)
            .iter()
            .filter_map(|c| c.tooltip_text().map(String::from))
            .collect()
    };
    let panel_state = |root: &gtk::Widget| (frames(root, &page), scales(root), words(root));

    let toggle = || {
        s.page
            .page()
            .activate_action("take.toggle-panel", None)
            .unwrap();
        pause(600);
    };
    for phase in ["panel", "one line"] {
        let root: gtk::Widget = if phase == "panel" {
            host.clone()
        } else {
            toggle();
            s.page.details_line().clone().upcast()
        };
        let (frames_off, scales_off, words_off) = panel_state(&root);
        assert!(ms.iter().all(|m| !words_off.iter().any(|w| w.contains(m))));
        s.ts.session.set_show_milliseconds(true);
        s.page.refresh();
        settle_layout(&page);
        let (frames_on, scales_on, words_on) = panel_state(&root);
        assert_same_frames(&frames_off, &frames_on, phase);
        assert_eq!(scales_off, scales_on, "{phase}: the scales do not change");
        assert_eq!(words_off.len(), words_on.len());
        for m in &ms {
            assert!(
                words_on.iter().any(|w| w.ends_with(&format!(", {m}"))),
                "{phase}: {m} in {words_on:?}"
            );
        }
        s.ts.session.set_show_milliseconds(false);
        s.page.refresh();
        settle_layout(&page);
        let (frames_back, scales_back, words_back) = panel_state(&root);
        assert_same_frames(&frames_off, &frames_back, phase);
        assert_eq!((scales_off, words_off), (scales_back, words_back));
    }
}

/// The room left of a column's content on the right edge of the card in the panel.
const COLUMN_MARGIN: i32 = 0;

/// The gauges that are drawn below `root`: each is at least as long as its minimum, the small
/// ones exactly that long, and in the panel each fills the row's width up to the card's inner edge.
fn assert_gauges_full(root: &gtk::Widget, expected: usize, step: &str) {
    let found: Vec<ScaleGauge> = gauges(root)
        .into_iter()
        .filter(ScaleGauge::is_mapped)
        .collect();
    assert_eq!(found.len(), expected, "{step}");
    for gauge in found {
        let min = gauge_extent(&gauge, gauge.size());
        assert_eq!(gauge.height(), min.1, "{step}");
        assert!(
            gauge.width() >= min.0,
            "{step}: a gauge is never shorter than its minimum"
        );
        if gauge.size() == GaugeSize::Small {
            assert_eq!(
                gauge.width(),
                min.0,
                "{step}: a small gauge keeps its length"
            );
            continue;
        }
        let mut card = gauge.parent();
        while let Some(c) = card.clone().filter(|c| !c.has_css_class(STACK_CLASS)) {
            card = c.parent();
        }
        let card = card.expect("the gauge is in the details");
        let b = bounds_in(gauge.upcast_ref(), &card).expect("placed");
        let gap = card.width() - (b[0] + b[2]);
        assert!(
            (COLUMN_MARGIN - 2..=COLUMN_MARGIN + 2).contains(&gap),
            "{step}: the scale fills the row, {b:?} in a card {} wide",
            card.width()
        );
    }
}

/// Narrowing the window from wide to 360 px moves the label and the status word before it
/// shortens a scale, and the label breaks at the same width for every note.
fn scales_fill_the_panel() {
    let s = analysed("scale_g_major.musicxml", "scale_g_major_restart.webm");
    let report = s.report();
    assert!(support::wait_for(|| s.page.canvas().layout().is_some()));
    let once = notes_played(&report, 1).remove(0);
    let twice = notes_played(&report, 2).remove(0);
    let window = s
        .page
        .page()
        .root()
        .and_downcast::<gtk::Window>()
        .expect("the page is in a window");
    let host: gtk::Widget = s.page.panel().details_host().clone().upcast();
    let line: gtk::Widget = s.page.details_line().clone().upcast();

    // One entry per width and note: the width reached, whether the panel is shown and how the
    // first playing's rows are laid out.
    type Seen = Vec<(i32, Vec<bool>, Vec<bool>)>;
    let widths = [1000, 900, 800, 720, 700, 600, 500, 400, 360];
    let mut seen: Vec<Seen> = Vec::new();
    for id in [&once, &twice] {
        s.page.select_note(id);
        let mut walk = Vec::new();
        for &width in &widths {
            let got = resize_to(&window, width);
            support::settle();
            let step = format!("{id} at {got} px");
            assert!(got <= width.max(360), "{step}");
            let panel_shown = s.page.split_view().shows_sidebar() && host.is_mapped();
            let details = if panel_shown { &host } else { &line };
            assert!(details.is_mapped(), "{step}");
            assert_gauges_full(details, if id == &once { 2 } else { 4 }, &step);
            assert_scale_cells_bare(details);
            walk.push((got, vec![panel_shown], first_flags(details)));
        }
        seen.push(walk);
    }
    assert_eq!(
        seen[0].last().unwrap().0,
        360,
        "the window reaches the narrowest width"
    );
    // At the same width the details are laid out alike for the note played once and twice.
    for (a, b) in seen[0].iter().zip(&seen[1]) {
        assert_eq!(a, b, "the layout depends on the width only");
    }
    // Wide: the panel is open. Narrow: it is hidden and the one-line version takes over.
    assert!(seen[0][0].1[0]);
    assert!(!seen[0].last().unwrap().1[0]);

    // With the panel opened over the notation at 360 px the scales keep their minimum too.
    s.page.split_view().set_show_sidebar(true);
    pause(600);
    assert!(host.is_mapped());
    assert_gauges_full(&host, 4, "the panel over the notation at 360 px");
    let rows = row_boxes(&host);
    assert!(rows.iter().all(|r| r.last_child() != r.first_child()));
}

/// In the open panel the scale is longer than its minimum and grows with the panel.
fn scales_grow_with_the_panel() {
    let s = analysed("scale_g_major.musicxml", "scale_g_major_restart.webm");
    assert!(support::wait_for(|| s.page.canvas().layout().is_some()));
    let id = notes_played(&s.report(), 1).remove(0);
    let window = s
        .page
        .page()
        .root()
        .and_downcast::<gtk::Window>()
        .expect("the page is in a window");
    s.page.select_note(&id);
    let host: gtk::Widget = s.page.panel().details_host().clone().upcast();
    let mut widths = Vec::new();
    for width in [1400, 1000] {
        resize_to(&window, width);
        support::settle();
        assert!(s.page.split_view().shows_sidebar() && host.is_mapped());
        let gauge = gauges(&host).remove(0);
        assert!(gauge.width() > gauge_extent(&gauge, gauge.size()).0);
        widths.push(gauge.width());
    }
    assert!(widths[0] >= widths[1], "{widths:?}");
}

/// The label of a row moves above its cell before the cell is shortened, at the same width for a
/// note played once and one played three times.
fn label_breaks_alike() {
    let report = kinds_report();
    let stacks = Stacks::new(playing_slots(&report), 700);
    let widths = [700, 600, 500, 420, 360, 300, 260, 220, 180, 140, 100];
    // Per width: the width reached and the wrap flags of the panel's rows and of the line's.
    type Step = (i32, Vec<bool>, Vec<bool>);
    let mut walks: Vec<Vec<Step>> = Vec::new();
    for id in ["one", "three"] {
        stacks.select(&report, Some(id));
        let mut walk = Vec::new();
        for &width in &widths {
            let got = stacks.resize(width);
            support::settle();
            let step = format!("{id} at {got} px");
            let (stack, line) = (
                stacks.stack.widget().clone(),
                stacks.line_box.clone().upcast::<gtk::Widget>(),
            );
            let expected = if id == "one" { 2 } else { 4 };
            for root in [&stack, &line] {
                assert_gauges_full(root, expected, &step);
            }
            walk.push((got, first_flags(&stack), first_flags(&line)));
        }
        walks.push(walk);
    }
    // A note with more rows can keep the window wider, so compare the widths both walks reached.
    let mut compared = 0;
    for a in &walks[0] {
        if let Some(b) = walks[1].iter().find(|b| b.0 == a.0) {
            assert_eq!(a, b, "the break comes at the same width for every note");
            compared += 1;
        }
    }
    assert!(compared >= widths.len() - 2, "{walks:?}");
    let walk = &walks[0];
    // Wide, every label stands beside its cell; narrow, it stands above, and the scale is whole.
    assert!(walk[0].1.iter().chain(&walk[0].2).all(|w| !w));
    let last = walk.last().unwrap();
    assert!(last.0 < walk[0].0);
    assert!(
        last.1.iter().chain(&last.2).any(|w| *w),
        "a label moved above its cell: {last:?}"
    );
    // Once a row has wrapped it stays wrapped while the window narrows.
    for column in 0..walk[0].1.len() {
        let mut seen = false;
        for step in walk {
            assert!(
                !seen || step.1[column],
                "panel row {column} unwrapped again"
            );
            seen |= step.1[column];
        }
    }
}
