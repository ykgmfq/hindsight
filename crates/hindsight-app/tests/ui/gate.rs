//! The ear-training gate on the take page: with ear training on and no rating the page shows
//! the rating prompt and nothing that comes from the playing.

use std::cell::RefCell;
use std::time::Duration;

use gtk::gdk;
use gtk4 as gtk;
use hindsight_app::present::format;
use hindsight_app::present::gate::{Visibility, gate as ask_gate};
use hindsight_app::present::glance::{Glance, glance};
use hindsight_app::present::onset;
use hindsight_app::present::symbols::{self, CentsRange, OnsetRange};
use hindsight_app::present::take_status::take_status;
use hindsight_core::{ErrorKind, Rating, TakeReport};
use libadwaita::prelude::*;

use crate::Test;
use crate::i18n::tr;
use crate::import::Fixture;
use crate::report::{add_take, all_text, find_named, finish, gauges, has, import, open};
use crate::support::{self, TestSession};
use crate::ui::glance_panel::{self, ROW_CLASS};
use crate::ui::overview::Overview;
use crate::ui::preferences;
use crate::ui::scale_gauge::GaugeSize;
use crate::ui::score_page::TakeRow;
use crate::ui::symbol_icon::{self, SymbolIcon};
use crate::ui::take_page::{self, Content, DetailStyle, TakePage};

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "gate::unrated_take_shows_only_the_prompt",
            unrated_shows_only_the_prompt,
        ),
        Test::new(
            "gate::rating_returns_the_report_and_locks",
            rating_returns_the_report,
        ),
        Test::new(
            "gate::toggling_affects_only_unreturned_reports",
            toggling_the_setting,
        ),
        Test::new(
            "gate::score_page_row_and_overview_hold_back_an_unrated_take",
            row_and_overview,
        ),
        Test::new(
            "gate::preferences_switch_reaches_open_pages",
            preferences_reach_pages,
        ),
        Test::new(
            "gate::preferences_work_without_a_score_and_survive_replacing_it",
            preferences_without_a_score,
        ),
    ]
}

/// Analyses run on a worker thread, so waits for them are long.
const ANALYSIS: Duration = Duration::from_secs(180);

/// Switches ear training on or off for the session, whether or not a score is loaded.
fn ear_training(ts: &TestSession, on: bool) {
    ts.session.set_ear_training(on).unwrap();
}

/// What the engine reports for the fixture take, made with ear training off in a session of
/// its own, so the tests know every figure the gate must keep back.
fn reference() -> TakeReport {
    thread_local!(static CACHE: RefCell<Option<TakeReport>> = const { RefCell::new(None) });
    if let Some(report) = CACHE.with(|c| c.borrow().clone()) {
        return report;
    }
    let ts = TestSession::new();
    let score = import(&ts.session, "scale_g_major.musicxml");
    let take = add_take(&ts.session, &score, support::media("scale_g_major.m4a"));
    finish(&ts.session, &take);
    let report = ts.session.engine().unwrap().take_report(&take).unwrap();
    CACHE.with(|c| *c.borrow_mut() = Some(report.clone()));
    report
}

/// The words that only a take page shows once the take is analysed.
fn report_words(report: &TakeReport) -> Vec<String> {
    vec![
        tr("Analysed"),
        tr("Low confidence"),
        tr("Not analysable"),
        tr("Tuning offset"),
        tr("Reference: {name} (version {version})")
            .replace("{name}", &report.common.reference.name)
            .replace("{version}", &report.common.reference.version.to_string()),
    ]
}

/// The measured values of the take, with the concert pitch and the tile figures.
fn values(report: &TakeReport) -> Vec<String> {
    let tiles = glance(report, Visibility::Shown);
    let mut out = vec![format::cents_text(report.tuning_offset_cents.unwrap())];
    out.push(tiles.pitch.unwrap().headline);
    out.extend(tiles.accuracy.map(|a| a.figure));
    out.extend(tiles.tempo.map(|t| t.word));
    for n in &report.notes {
        out.push(format::cents_text(n.deviation_cents.unwrap()));
        out.push(onset::note_fraction(n.onset_deviation_beats.unwrap()).words);
        out.push(symbols::cents_cell(n.deviation_cents, CentsRange::default()).words);
        let onset = symbols::onset_cell(
            n.onset_deviation_beats,
            OnsetRange::default(),
            n.onset_deviation_ms,
        );
        out.push(onset.words);
        out.push(onset::byline(n.onset_deviation_ms.unwrap()));
    }
    if let Some(tempo) = &report.tempo {
        out.extend(tempo.section_passes.iter().map(|p| format::qpm(p.mean_qpm)));
    }
    out.retain(|f| !f.is_empty());
    out
}

/// Every word and value of the report that a held-back page must not show.
fn figures(report: &TakeReport) -> Vec<String> {
    [report_words(report), values(report)].concat()
}

/// Asserts that nothing derived from the report is on the page, in any view.
fn assert_nothing_shown(page: &TakePage, figures: &[String]) {
    let shown = all_text(page.page());
    for figure in figures {
        assert!(!has(&shown, figure), "{figure:?} is shown: {shown:?}");
    }
    // No scale, cell or tooltip of the details exists, so nothing can be read from them.
    assert!(gauges(page.page().upcast_ref()).is_empty());
    assert!(gauges(page.details_line().upcast_ref()).is_empty());
    assert!(page.shown_report().is_none());
    assert_eq!(page.mark_count(), 0);
    assert_eq!(page.glance(), Glance::default());
    assert!(page.header_title().subtitle().is_empty());
    assert!(!page.panel_toggle().is_visible());
    assert!(page.detail_rows().is_empty());
    assert!(page.details_text().is_empty());
    assert_no_details(page);
    assert!(page.announcements().is_empty());
    assert!(!page.unreviewed_banner().is_revealed());
    assert!(!page.outcome_banner().is_revealed());
    assert!(!page.failure_banner().is_revealed());
    assert!(!page.earlier_banner().is_revealed());
}

/// The widgets at and below `widget`.
fn descendants(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut out = vec![widget.clone()];
    let mut child = widget.first_child();
    while let Some(c) = child {
        out.extend(descendants(&c));
        child = c.next_sibling();
    }
    out
}

/// Asserts that the details hold no slot, figure or tooltip: the host and the one-line version
/// are empty, and nothing of a figure is anywhere on the page.
fn assert_no_details(page: &TakePage) {
    assert!(page.panel().details_host().first_child().is_none());
    assert!(page.details_line().first_child().is_none());
    for widget in descendants(page.page().upcast_ref()) {
        let name = widget.widget_name();
        assert!(
            ![
                symbol_icon::names::CELL,
                symbol_icon::names::ICON,
                take_page::names::DETAILS,
            ]
            .contains(&name.as_str()),
            "{name} is on a held-back page"
        );
        assert!(!widget.is::<SymbolIcon>());
    }
}

/// Asserts that the details of a note hold no figure of an unplayed row: the cells below `root`
/// are exactly the shown rows' figures, and every row without one is hidden and empty. With
/// `nothing_selected` no row, heading or figure is shown at all, only the placeholder is, and no
/// figure of the report or tooltip is anywhere below `root`.
fn assert_hidden_rows(root: &gtk::Widget, report: &TakeReport, nothing_selected: bool) {
    let rows: Vec<_> = descendants(root)
        .into_iter()
        .filter(|w| w.has_css_class(ROW_CLASS))
        .collect();
    assert!(!rows.is_empty(), "no row to check");
    for row in &rows {
        let holder = row.last_child().expect("a holder");
        if !row.is_visible() {
            assert!(holder.first_child().is_none(), "a hidden row has content");
            assert!(row.tooltip_text().is_none());
        } else {
            assert!(!nothing_selected, "a row is shown with nothing selected");
        }
    }
    if !nothing_selected {
        return;
    }
    let structure = [
        tr("Deviation (cents)"),
        tr("Onset"),
        tr("Status"),
        tr("Select a note to see how it was played"),
        String::new(),
    ];
    for widget in descendants(root) {
        assert!(!widget.is::<SymbolIcon>());
        assert_ne!(widget.widget_name(), symbol_icon::names::CELL);
        assert!(widget.tooltip_text().is_none(), "a tooltip with no note");
        assert!(widget.tooltip_markup().is_none());
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            let text = label.text();
            assert!(structure.iter().any(|s| *s == text), "label {text:?}");
            if text != tr("Select a note to see how it was played") {
                assert!(!label.is_visible(), "label {text:?} is shown");
            }
        }
    }
    let shown: Vec<String> = descendants(root)
        .iter()
        .filter(|w| w.is_visible())
        .filter_map(|w| w.downcast_ref::<gtk::Label>().map(|l| l.text().to_string()))
        .collect();
    for figure in &values(report) {
        assert!(!has(&shown, figure), "{figure:?} is shown with no note");
    }
}

/// The rating button of the prompt with this widget name.
fn rate_button(page: &TakePage, name: &str) -> gtk::Button {
    find_named(page.page().upcast_ref(), name)
        .and_downcast::<gtk::Button>()
        .unwrap_or_else(|| panic!("button {name}"))
}

/// An unrated take under ear training shows the prompt and nothing from the playing.
fn unrated_shows_only_the_prompt() {
    let figures = figures(&reference());
    let ts = TestSession::new();
    ear_training(&ts, true);
    // The milliseconds are a figure of the report like the fraction: the gate holds both back.
    ts.session.set_show_milliseconds(true);
    let score = import(&ts.session, "scale_g_major.musicxml");
    let take = add_take(&ts.session, &score, support::media("scale_g_major.m4a"));
    finish(&ts.session, &take);
    let (page, _window) = open(&ts, &score, &take);
    support::settle();
    page.refresh();

    assert_eq!(page.content(), Content::Prompt);
    assert_no_details(&page);
    let prompt = tr("Analysis finished — rate this take to see the report");
    let shown = all_text(page.page());
    assert!(has(&shown, &prompt));
    for (name, words) in [
        (take_page::names::RATE_POOR, tr("Poor")),
        (take_page::names::RATE_AVERAGE, tr("Average")),
        (take_page::names::RATE_ABOVE_AVERAGE, tr("Above average")),
    ] {
        assert_eq!(rate_button(&page, name).label().unwrap(), words);
    }
    assert_nothing_shown(&page, &figures);

    // The row words of the same take, from the pure status function.
    let engine = &ts.session.engine().unwrap();
    let current = engine.take(&take).unwrap();
    let analyses = engine.analyses(&take).unwrap();
    let status = take_status(&current, analyses.last(), &engine.settings().unwrap(), None);
    assert_eq!(status.words(), prompt);

    // No report was fetched: the rating is still open and nothing was recorded.
    assert!(ts.session.report_records(&take).is_empty());
    assert!(ts.session.earlier_report(&take).is_none());
    assert!(engine.take(&take).unwrap().rating.is_none());
    assert_eq!(
        ask_gate(&engine.settings().unwrap(), &current, false),
        Visibility::Hidden {
            prompt_rating: true
        }
    );

    // Selection signals and keys reveal nothing either.
    let id = reference().notes[0].note_id.clone();
    page.canvas().emit_by_name::<()>("note-selected", &[&id]);
    page.select_note(&id);
    let keys: gtk::EventControllerKey = page
        .canvas()
        .observe_controllers()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .find_map(|o| o.downcast().ok())
        .unwrap();
    keys.emit_by_name::<bool>(
        "key-pressed",
        &[&gdk::Key::Right, &0u32, &gdk::ModifierType::empty()],
    );
    page.refresh();
    support::settle();
    assert_eq!(page.content(), Content::Prompt);
    assert_nothing_shown(&page, &figures);

    // The Overview leaves the take out without revealing it.
    if let Ok(aggregate) = engine.aggregate_report(&score) {
        let overview = Overview::new();
        overview.set_aggregate(&aggregate);
        let shown = all_text(overview.widget());
        assert!(has(&shown, &tr("Awaiting your rating")), "{shown:?}");
        for figure in &values(&reference()) {
            assert!(!has(&shown, figure), "{figure:?} in the overview");
        }
        assert!(aggregate.included.is_empty());
    }
}

/// Each rating returns the report and locks the rating.
fn rating_returns_the_report() {
    let ts = TestSession::new();
    ear_training(&ts, true);
    ts.session.set_show_milliseconds(true);
    let score = import(&ts.session, "scale_g_major.musicxml");
    let takes: Vec<_> = (0..3)
        .map(|_| add_take(&ts.session, &score, support::media("scale_g_major.m4a")))
        .collect();
    for take in &takes {
        finish(&ts.session, take);
    }

    let ratings = [
        (take_page::names::RATE_POOR, Rating::Poor, tr("Poor")),
        (
            take_page::names::RATE_AVERAGE,
            Rating::Average,
            tr("Average"),
        ),
        (
            take_page::names::RATE_ABOVE_AVERAGE,
            Rating::AboveAverage,
            tr("Above average"),
        ),
    ];
    for (take, (button, rating, words)) in takes.iter().zip(ratings) {
        let (page, _window) = open(&ts, &score, take);
        assert_eq!(page.content(), Content::Prompt);
        rate_button(&page, button).emit_clicked();
        assert!(
            support::wait_for(|| page.content() == Content::Report),
            "the report did not appear"
        );

        let report = page.shown_report().expect("the report");
        assert_eq!(report.rating.as_ref().map(|r| r.value), Some(rating));
        assert!(report.rating.unwrap().locked);
        let shown = all_text(page.page());
        assert!(has(
            &shown,
            &tr("Your rating: {rating}").replace("{rating}", &words)
        ));
        let pitch = page.glance().pitch.expect("a pitch tile").headline;
        assert!(has(&shown, &pitch), "the tile appears once rated");
        assert!(page.mark_count() > 0);

        // The slots exist now, and with no note selected only the placeholder is shown.
        let host = page.panel().details_host();
        assert!(
            host.first_child().is_some(),
            "the details host holds the slots"
        );
        assert!(gauges(host.upcast_ref()).is_empty());
        assert!(page.details_text().is_empty());
        assert_hidden_rows(host.upcast_ref(), &report, true);
        let placeholder = find_named(host.upcast_ref(), glance_panel::names::DETAILS_PLACEHOLDER)
            .expect("the placeholder");
        assert!(placeholder.is_visible());
        assert!(!page.details_line().is_visible());
        assert_hidden_rows(page.details_line().upcast_ref(), &report, true);

        // The fraction, with the milliseconds in its words, appears with the rest of the report.
        let note = report.notes[0].clone();
        page.select_note(&note.note_id);
        let text = page.details_text();
        let regular = gauges(page.page().upcast_ref())
            .into_iter()
            .filter(|g| g.size() == GaugeSize::Regular)
            .count();
        assert_eq!(regular, 2, "cents and onset");
        let style = DetailStyle::of(&ts.session);
        let onset_words = take_page::onset_cell(&note, style.onset, style.milliseconds).words;
        assert!(text.contains(&onset_words), "{text}");
        let ms = format::ms_magnitude_text(note.onset_deviation_ms.unwrap());
        assert!(onset_words.contains(&ms), "{onset_words}");

        // A missed note has a status only: its cents and onset rows are hidden.
        if let Some(missed) = report.missed.first() {
            page.select_note(&missed.note_id);
            assert_hidden_rows(page.panel().details_host().upcast_ref(), &report, false);
        }
        page.select_note(&note.note_id);

        // The header shows the same pitch while the panel is hidden.
        assert!(page.header_title().subtitle().is_empty());
        page.split_view().set_show_sidebar(false);
        assert_eq!(page.header_title().subtitle(), pitch);
        page.split_view().set_show_sidebar(true);

        // Unchangeable: no way to rate again in the page or in the engine.
        for name in [
            take_page::names::RATE_POOR,
            take_page::names::RATE_AVERAGE,
            take_page::names::RATE_ABOVE_AVERAGE,
        ] {
            assert!(
                find_named(page.page().upcast_ref(), name).is_none(),
                "{name}"
            );
        }
        let err = ts
            .session
            .engine()
            .unwrap()
            .set_rating(take, "poor")
            .expect_err("rating is locked");
        assert_eq!(err.kind, ErrorKind::RatingLocked);
        assert_eq!(ts.session.report_records(take).len(), 1);
        assert_eq!(
            ts.session
                .engine()
                .unwrap()
                .take(take)
                .unwrap()
                .rating
                .unwrap()
                .value,
            rating
        );
    }
}

/// Switching ear training changes only the reports the app has not yet returned.
fn toggling_the_setting() {
    let ts = TestSession::new();
    let session = ts.session.clone();
    let figures = figures(&reference());
    let score = import(&session, "scale_g_major.musicxml");

    // Ear training off: the report is returned as soon as the analysis ends.
    let first = add_take(&session, &score, support::media("scale_g_major.m4a"));
    finish(&session, &first);
    let (page_a, _wa) = open(&ts, &score, &first);
    assert_eq!(page_a.content(), Content::Report);
    let shown_a = page_a.shown_report().unwrap().common.id.clone();
    assert!(!session.report_records(&first).is_empty());

    // Turned on: the returned report stays; a new take is held back.
    ear_training(&ts, true);
    page_a.refresh();
    assert_eq!(page_a.content(), Content::Report);
    assert_eq!(page_a.shown_report().unwrap().common.id, shown_a);
    let second = add_take(&session, &score, support::media("scale_g_major.m4a"));
    finish(&session, &second);
    let (page_b, _wb) = open(&ts, &score, &second);
    assert_eq!(page_b.content(), Content::Prompt);
    assert_nothing_shown(&page_b, &figures);
    assert!(session.report_records(&second).is_empty());

    // Turned off again: the held-back take now shows its report, the first is unchanged.
    ear_training(&ts, false);
    session.refresh();
    assert!(support::wait_for(|| page_b.content() == Content::Report));
    assert_eq!(session.report_records(&second).len(), 1);
    assert_eq!(page_a.shown_report().unwrap().common.id, shown_a);

    // Turned on once more: returned reports stay, the next take is held back again.
    ear_training(&ts, true);
    session.refresh();
    page_a.refresh();
    page_b.refresh();
    assert_eq!(page_a.content(), Content::Report);
    assert_eq!(page_b.content(), Content::Report);
    let third = add_take(&session, &score, support::media("scale_g_major.m4a"));
    finish(&session, &third);
    let (page_c, _wc) = open(&ts, &score, &third);
    assert_eq!(page_c.content(), Content::Prompt);
    assert_nothing_shown(&page_c, &figures);
}

/// The take row at `index` of the score page.
fn row_of(fx: &Fixture, index: usize) -> Option<TakeRow> {
    fx.window.score_page().take_rows().get(index).cloned()
}

/// Waits until the row says `words`, and returns it.
fn wait_row_text(fx: &Fixture, index: usize, words: &str) -> TakeRow {
    let found = support::run_until(ANALYSIS, || {
        row_of(fx, index).is_some_and(|r| r.text() == words)
    });
    let texts: Vec<_> = fx
        .window
        .score_page()
        .take_rows()
        .iter()
        .map(TakeRow::text)
        .collect();
    assert!(found, "row {index} never said {words:?}: {texts:?}");
    row_of(fx, index).unwrap()
}

/// Imports the scale fixture through the window.
fn scale_in_window(fx: &Fixture) -> hindsight_core::ScoreId {
    fx.open_with_defaults(&support::score("scale_g_major.musicxml"))
        .id
}

/// The take row and the Overview hold back an unrated take until it is rated.
fn row_and_overview() {
    let report = reference();
    // The overview names its reference whatever the takes, so that line is not a figure.
    let figures: Vec<String> = [
        vec![tr("Analysed"), tr("Low confidence"), tr("Not analysable")],
        values(&report),
    ]
    .concat();
    let fx = Fixture::new();
    ear_training(&fx.session, true);
    let score = scale_in_window(&fx);
    fx.window
        .add_takes_paths(&[support::media("scale_g_major.m4a")]);
    let prompt = tr("Analysis finished — rate this take to see the report");
    let row = wait_row_text(&fx, 0, &prompt);
    support::wait_for(|| fx.session.session.polling.borrow().is_none());
    support::settle();

    // The row says the awaiting words and nothing else, wherever the score page shows it.
    assert_eq!(row.text(), prompt);
    assert!(row.widget().tooltip_text().is_none());
    assert!(!row.progress_visible());
    let page_text = all_text(fx.window.score_page().page());
    for figure in &figures {
        assert!(!has(&page_text, figure), "{figure:?} on the score page");
    }
    assert!(fx.session.session.report_records(&row_take(&fx)).is_empty());
    assert!(
        fx.session
            .session
            .engine()
            .unwrap()
            .take(&row_take(&fx))
            .unwrap()
            .rating
            .is_none(),
        "showing the row asked for the report"
    );

    // The Overview leaves the take out and counts it as awaiting a rating.
    let overview = fx.window.score_page().overview();
    let shown = all_text(overview.widget());
    assert!(has(&shown, &tr("Awaiting your rating")), "{shown:?}");
    for value in &values(&reference()) {
        assert!(!has(&shown, value), "{value:?} in the overview");
    }
    let aggregate = fx
        .session
        .session
        .engine()
        .unwrap()
        .aggregate_report(&score)
        .unwrap();
    assert!(aggregate.included.is_empty());
    assert_eq!(aggregate.excluded.unrated, 1);

    // Rating on the take page returns the report and the row follows.
    let take = row_take(&fx);
    ActionRowExt::activate(row.widget());
    let page = fx.window.take_page().expect("the take page is pushed");
    assert_eq!(page.content(), Content::Prompt);
    rate_button(&page, take_page::names::RATE_AVERAGE).emit_clicked();
    assert!(support::wait_for(|| page.content() == Content::Report));
    support::settle();
    assert!(row_of(&fx, 0).unwrap().text().starts_with(&tr("Analysed")));
    assert_eq!(fx.session.session.report_records(&take).len(), 1);
    assert_eq!(
        fx.session
            .session
            .engine()
            .unwrap()
            .aggregate_report(&score)
            .unwrap()
            .included
            .len(),
        1
    );
}

/// The id of the score's first take.
fn row_take(fx: &Fixture) -> hindsight_core::TakeId {
    let score = fx.window.score_page().score().unwrap();
    fx.session
        .session
        .engine()
        .unwrap()
        .takes(&score)
        .unwrap()
        .remove(0)
        .id
}

/// The preferences switch reaches the open take page, its row and the Overview.
fn preferences_reach_pages() {
    let fx = Fixture::new();
    let session = fx.session.session.clone();
    ear_training(&fx.session, true);
    let score = scale_in_window(&fx);
    fx.window
        .add_takes_paths(&[support::media("scale_g_major.m4a")]);
    let prompt = tr("Analysis finished — rate this take to see the report");
    wait_row_text(&fx, 0, &prompt);
    let take = row_take(&fx);
    ActionRowExt::activate(fx.window.score_page().take_rows()[0].widget());
    let page = fx.window.take_page().expect("the take page is pushed");
    assert_eq!(page.content(), Content::Prompt);

    // The switch in the dialog, as the Preferences action builds it.
    let dialog = preferences::build_with(&session, {
        let session = session.clone();
        move || session.refresh()
    });
    let switch = find_named(&dialog.child().unwrap(), preferences::names::EAR_TRAINING)
        .and_downcast::<libadwaita::SwitchRow>()
        .expect("the switch");
    assert!(switch.is_active());
    switch.set_active(false);

    assert!(
        support::wait_for(|| page.content() == Content::Report),
        "the open take page kept holding the report"
    );
    assert_eq!(session.report_records(&take).len(), 1);
    assert!(row_of(&fx, 0).unwrap().text().starts_with(&tr("Analysed")));
    assert_eq!(
        session
            .engine()
            .unwrap()
            .aggregate_report(&score)
            .unwrap()
            .included
            .len(),
        1
    );

    // Turned on again, the returned report and its row stay.
    switch.set_active(true);
    support::settle();
    assert_eq!(page.content(), Content::Report);
    assert!(row_of(&fx, 0).unwrap().text().starts_with(&tr("Analysed")));
}

/// Ear training can be changed with no score loaded, and a replaced score keeps the choice.
fn preferences_without_a_score() {
    let fx = Fixture::new();
    let session = fx.session.session.clone();
    assert!(fx.window.shows_empty_state());
    assert!(session.engine().is_err());

    gtk::prelude::WidgetExt::activate_action(fx.window.window(), "win.preferences", None).unwrap();
    assert!(
        support::wait_for(|| fx
            .window
            .window()
            .visible_dialog()
            .is_some_and(|d| d.is::<libadwaita::PreferencesDialog>())),
        "Preferences does not open without a score"
    );
    let shown = fx.window.window().visible_dialog().unwrap();
    let switch = find_named(&shown.child().unwrap(), preferences::names::EAR_TRAINING)
        .and_downcast::<libadwaita::SwitchRow>()
        .expect("the switch");
    assert!(!switch.is_active());
    switch.set_active(true);
    assert!(session.ear_training());

    // The milliseconds switch is off by default, belongs to the session and needs no score.
    let ms = find_named(&shown.child().unwrap(), preferences::names::MILLISECONDS)
        .and_downcast::<libadwaita::SwitchRow>()
        .expect("the milliseconds switch");
    assert!(!ms.is_active());
    assert!(!session.show_milliseconds());
    ms.set_active(true);
    assert!(session.show_milliseconds());
    shown.close();
    support::settle();

    fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    assert!(
        session
            .engine()
            .unwrap()
            .settings()
            .unwrap()
            .ear_training_enabled
    );
    let reopened = preferences::build(&session);
    let switch = find_named(&reopened.child().unwrap(), preferences::names::EAR_TRAINING)
        .and_downcast::<libadwaita::SwitchRow>()
        .expect("the switch");
    assert!(switch.is_active());
    let ms = find_named(&reopened.child().unwrap(), preferences::names::MILLISECONDS)
        .and_downcast::<libadwaita::SwitchRow>()
        .expect("the milliseconds switch");
    assert!(ms.is_active(), "the setting survives replacing the score");

    fx.open_with_defaults(&support::score("bad_measure.musicxml"));
    assert!(session.ear_training());
    assert!(session.show_milliseconds());
    assert!(
        session
            .engine()
            .unwrap()
            .settings()
            .unwrap()
            .ear_training_enabled
    );
}
