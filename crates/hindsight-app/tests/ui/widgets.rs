//! The notes table, the overview and the preferences dialog, fed with reports the engine made
//! from the fixture score and recording.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gtk4 as gtk;
use hindsight_app::present::format;
use hindsight_core::{
    AggregateReport, AnalysisState, DeclaredProvenance, Finding, FindingGroup, FindingKind,
    ImportScore, ReviewStatus, TakeReport, Unit,
};
use hindsight_io::FileSource;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::support::{self, TestSession};
use crate::ui::notes_table::NotesTable;
use crate::ui::overview::{self, Overview};
use crate::ui::preferences;
use crate::{Test, test_app};

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new("widgets::notes_table_shows_the_report", notes_table_rows),
        Test::new("widgets::notes_table_selection", notes_table_selection),
        Test::new("widgets::overview_shows_the_aggregate", overview_content),
        Test::new(
            "widgets::preferences_switch_sets_ear_training",
            preferences_switch,
        ),
    ]
}

/// A take report and the aggregate over two takes of the same recording.
fn reports() -> (TakeReport, AggregateReport) {
    thread_local!(static CACHE: RefCell<Option<(TakeReport, AggregateReport)>> = const { RefCell::new(None) });
    if let Some(cached) = CACHE.with(|c| c.borrow().clone()) {
        return cached;
    }
    let session = TestSession::new();
    let engine = &session.session.engine;
    let mut request = ImportScore::new(support::score("scale_g_major.musicxml"));
    request.detect_sidecar = false;
    request.provenance = Some(DeclaredProvenance::HandAuthored);
    let score = engine.import_score(request).expect("import");

    let mut takes = Vec::new();
    for _ in 0..2 {
        let take = engine.create_take(&score.id, None).expect("take");
        let source = FileSource::new(support::media("scale_g_major.m4a"));
        engine
            .attach_source(&take.id, Arc::new(source))
            .expect("attach");
        let analysis = engine.start_analysis(&take.id).expect("analysis");
        assert!(
            support::run_until(std::time::Duration::from_secs(120), || {
                engine.analysis(&analysis.id).is_ok_and(|a| {
                    matches!(a.state, AnalysisState::Succeeded | AnalysisState::Failed)
                })
            }),
            "the analysis did not finish"
        );
        takes.push(take.id);
    }
    let take_report = engine.take_report(&takes[0]).expect("take report");
    let aggregate = engine.aggregate_report(&score.id).expect("aggregate");
    CACHE.with(|c| *c.borrow_mut() = Some((take_report.clone(), aggregate.clone())));
    (take_report, aggregate)
}

/// Presents `child` in a window and waits until it is mapped.
fn in_window(child: &impl IsA<gtk::Widget>) -> gtk::Window {
    let window = gtk::Window::builder()
        .default_width(900)
        .default_height(500)
        .child(child)
        .build();
    window.present();
    assert!(
        support::wait_for(|| child.is_mapped() && child.width() > 0),
        "the widget did not map"
    );
    window
}

/// Appends the text of every label below `widget` to `out`.
fn labels(widget: &gtk::Widget, out: &mut Vec<String>) {
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        out.push(label.label().to_string());
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        labels(&c, out);
        child = c.next_sibling();
    }
}

/// The text of every label below `widget`.
fn texts(widget: &impl IsA<gtk::Widget>) -> Vec<String> {
    let mut out = Vec::new();
    labels(widget.upcast_ref(), &mut out);
    out
}

/// Whether some text contains `needle`.
fn has_text(texts: &[String], needle: &str) -> bool {
    texts.iter().any(|t| t.contains(needle))
}

/// The first widget at or below `widget` with the given name.
fn find_named(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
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

/// The Notes table has one row per note, with the cells of the report.
fn notes_table_rows() {
    let (report, _) = reports();
    assert!(!report.notes.is_empty());
    let table = NotesTable::new();
    table.set_report(&report);
    let _window = in_window(table.widget());

    assert_eq!(table.n_rows() as usize, report.notes.len());
    assert_eq!(
        table.column_view().accessible_role(),
        gtk::AccessibleRole::TreeGrid
    );
    assert_eq!(
        table.column_view().columns().n_items() as usize,
        NotesTable::column_titles().len()
    );

    let note = &report.notes[0];
    let cells = table.row_cells(0).unwrap();
    assert_eq!(cells[0], note.pitch);
    assert_eq!(cells[1], note.measure_number);
    assert_eq!(cells[5], format::cents(note.deviation_cents.unwrap()));
    assert_eq!(cells[6], format::ms(note.onset_deviation_ms.unwrap()));
    assert_eq!(cells[7], tr("Correct"));
}

/// Selecting by note id picks the latest occurrence, and only the player's choice is reported.
fn notes_table_selection() {
    let (mut report, _) = reports();
    // A second occurrence of the first note, as after a repeat.
    let mut again = report.notes[0].clone();
    again.pass = 2;
    report.notes.push(again);

    let table = NotesTable::new();
    table.set_report(&report);
    let _window = in_window(table.widget());

    let heard = Rc::new(RefCell::new(Vec::new()));
    let sink = heard.clone();
    table.connect_note_selected(move |id| sink.borrow_mut().push(id.to_string()));

    let first_id = report.notes[0].note_id.clone();
    assert!(table.select_note(&first_id));
    assert_eq!(table.selected_note().as_deref(), Some(first_id.as_str()));
    assert_eq!(
        table.column_view().model().unwrap().selection().size(),
        1,
        "one row selected"
    );
    let last = table.n_rows() - 1;
    assert!(
        table.column_view().model().unwrap().is_selected(last),
        "the latest occurrence is the one selected"
    );
    assert!(
        heard.borrow().is_empty(),
        "the API does not report its own changes"
    );
    assert!(!table.select_note("no-such-note"));

    let second_id = report.notes[1].note_id.clone();
    table.column_view().model().unwrap().select_item(1, true);
    assert_eq!(*heard.borrow(), vec![second_id.clone()]);
    assert_eq!(table.selected_note(), Some(second_id));

    table.clear_selection();
    assert_eq!(table.selected_note(), None);
    assert_eq!(heard.borrow().len(), 1);
}

/// The overview shows the aggregate report, its banners and the left-out counts.
fn overview_content() {
    let (_, mut aggregate) = reports();
    let overview = Overview::new();
    assert!(!overview.shows_report());
    let _window = in_window(overview.widget());

    overview.set_aggregate(&aggregate);
    assert!(overview.shows_report());
    let shown = texts(overview.widget());
    let reference = &aggregate.common.reference;
    assert!(has_text(
        &shown,
        &tr("Reference: {name} (version {version})")
            .replace("{name}", &reference.name)
            .replace("{version}", &reference.version.to_string())
    ));
    assert!(has_text(
        &shown,
        &overview::review_status_text(ReviewStatus::Unreviewed)
    ));
    assert!(overview.unreviewed_banner().is_revealed());
    assert_eq!(
        overview.unreviewed_banner().title().as_str(),
        aggregate.common.unreviewed_notice.as_deref().unwrap()
    );
    assert_eq!(
        overview.low_sample_banner().is_revealed(),
        aggregate.common.low_sample
    );
    let pitch = &aggregate.common.groups.by_pitch[0];
    assert!(has_text(&shown, &pitch.key));
    assert!(has_text(&shown, &format::n_label(pitch.intonation_cents.n)));
    assert!(has_text(&shown, &tr("No findings")));

    aggregate.common.low_sample = true;
    aggregate.common.unreviewed_notice = None;
    aggregate.common.score_review_status = ReviewStatus::Checked;
    aggregate.common.grouping_exclusions.no_position = 7;
    aggregate.excluded.unrated = 2;
    aggregate.common.findings = vec![Finding {
        kind: FindingKind::Intonation,
        text: "C#4 averages +12 cents, n=10.".into(),
        group: FindingGroup {
            dimension: "pitch".into(),
            key: "C#4".into(),
        },
        mean: 12.0,
        unit: Unit::Cents,
        n: 10,
        takes: 3,
        qualifiers: Vec::new(),
    }];
    overview.set_aggregate(&aggregate);
    let shown = texts(overview.widget());
    assert!(overview.low_sample_banner().is_revealed());
    assert!(!overview.unreviewed_banner().is_revealed());
    assert!(has_text(&shown, "C#4 averages +12 cents, n=10."));
    assert!(has_text(&shown, &format::n_label(10)));
    assert!(has_text(&shown, &tr("Awaiting your rating")));
    assert!(has_text(
        &shown,
        &tr("Notes left out of the position groups")
    ));
    assert!(shown.iter().any(|t| t == "7"));

    overview.clear();
    assert!(!overview.shows_report());
}

/// The preferences switch sets the engine's ear-training setting and starts from it.
fn preferences_switch() {
    let session = TestSession::new();
    let engine = &session.session.engine;
    assert!(!engine.settings().unwrap().ear_training_enabled);

    let dialog = preferences::build(engine);
    let switch = find_named(&dialog.child().unwrap(), preferences::names::EAR_TRAINING)
        .and_downcast::<libadwaita::SwitchRow>()
        .expect("the switch");
    assert_eq!(switch.title(), tr("Rate takes before seeing the report"));
    assert!(!switch.is_active());

    switch.set_active(true);
    assert!(engine.settings().unwrap().ear_training_enabled);
    switch.set_active(false);
    assert!(!engine.settings().unwrap().ear_training_enabled);
    switch.set_active(true);

    // Reopened, the dialog shows the setting the engine holds.
    let reopened = preferences::build(engine);
    let switch = find_named(&reopened.child().unwrap(), preferences::names::EAR_TRAINING)
        .and_downcast::<libadwaita::SwitchRow>()
        .expect("the switch");
    assert!(switch.is_active());

    let window = gtk::Window::builder().application(&test_app()).build();
    window.present();
    let shown = preferences::present(&window, engine);
    support::settle();
    shown.close();
}
