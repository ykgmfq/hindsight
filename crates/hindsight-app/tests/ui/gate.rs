//! The ear-training gate on the take page: with ear training on and no rating the page shows
//! the rating prompt and nothing that comes from the playing.

use std::cell::RefCell;

use gtk::gdk;
use gtk4 as gtk;
use hindsight_app::present::format;
use hindsight_app::present::gate::{Visibility, gate as ask_gate};
use hindsight_app::present::take_status::take_status;
use hindsight_core::{ErrorKind, Rating, SettingsUpdate, TakeReport};
use libadwaita::prelude::*;

use crate::Test;
use crate::i18n::tr;
use crate::report::{add_take, all_text, find_named, finish, has, import, open};
use crate::support::{self, TestSession};
use crate::ui::overview::Overview;
use crate::ui::take_page::{self, Content, TakePage};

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
    ]
}

fn ear_training(ts: &TestSession, on: bool) {
    ts.session
        .engine
        .set_settings(SettingsUpdate {
            ear_training_enabled: Some(on),
        })
        .unwrap();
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
    let report = ts.session.engine.take_report(&take).unwrap();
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

/// The measured values of the take.
fn values(report: &TakeReport) -> Vec<String> {
    let mut out = vec![format::cents_text(report.tuning_offset_cents.unwrap())];
    for n in &report.notes {
        out.push(format::cents_text(n.deviation_cents.unwrap()));
        out.push(format::ms_text(n.onset_deviation_ms.unwrap()));
    }
    if let Some(tempo) = &report.tempo {
        out.extend(tempo.section_passes.iter().map(|p| format::qpm(p.mean_qpm)));
    }
    out.retain(|f| !f.is_empty());
    out
}

fn figures(report: &TakeReport) -> Vec<String> {
    [report_words(report), values(report)].concat()
}

fn assert_nothing_shown(page: &TakePage, figures: &[String]) {
    let shown = all_text(page.page());
    for figure in figures {
        assert!(!has(&shown, figure), "{figure:?} is shown: {shown:?}");
    }
    assert!(page.shown_report().is_none());
    assert_eq!(page.mark_count(), 0);
    assert_eq!(page.notes_table().n_rows(), 0);
    assert!(page.summary_sections().is_empty());
    assert!(page.detail_rows().is_empty());
    assert!(page.details_text().is_empty());
    assert!(page.announcements().is_empty());
    assert!(!page.unreviewed_banner().is_revealed());
    assert!(!page.outcome_banner().is_revealed());
    assert!(!page.failure_banner().is_revealed());
    assert!(!page.earlier_banner().is_revealed());
}

fn rate_button(page: &TakePage, name: &str) -> gtk::Button {
    find_named(page.page().upcast_ref(), name)
        .and_downcast::<gtk::Button>()
        .unwrap_or_else(|| panic!("button {name}"))
}

fn unrated_shows_only_the_prompt() {
    let figures = figures(&reference());
    let ts = TestSession::new();
    ear_training(&ts, true);
    let score = import(&ts.session, "scale_g_major.musicxml");
    let take = add_take(&ts.session, &score, support::media("scale_g_major.m4a"));
    finish(&ts.session, &take);
    let (page, _window) = open(&ts, &score, &take);
    support::settle();
    page.refresh();

    assert_eq!(page.content(), Content::Prompt);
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
    let engine = &ts.session.engine;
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
    page.notes_table().select_note(&id);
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

fn rating_returns_the_report() {
    let ts = TestSession::new();
    ear_training(&ts, true);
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
        assert!(has(&shown, &tr("Tuning offset")));
        assert!(page.mark_count() > 0);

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
            .engine
            .set_rating(take, "poor")
            .expect_err("rating is locked");
        assert_eq!(err.kind, ErrorKind::RatingLocked);
        assert_eq!(ts.session.report_records(take).len(), 1);
        assert_eq!(
            ts.session.engine.take(take).unwrap().rating.unwrap().value,
            rating
        );
    }
}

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
