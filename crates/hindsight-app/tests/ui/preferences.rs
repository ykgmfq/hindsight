//! The Preferences dialog's scale-range rows: their options, defaults and effect on the session
//! and on the scales a take page shows.

use gtk4 as gtk;
use hindsight_app::present::symbols::{self, CentsRange, OnsetRange, Scale, ScaleKind};
use hindsight_core::{ReportNote, TakeReport};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::report::{analysed, find_named, gauges, settle_layout};
use crate::support::{self, TestSession};
use crate::ui::preferences::{self, names};
use crate::ui::scale_gauge::ScaleGauge;
use crate::{Test, test_app};

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "preferences::range_rows_offer_their_options_and_set_the_session",
            range_rows,
        ),
        Test::new(
            "preferences::changing_a_range_redraws_the_shown_scales",
            ranges_redraw_the_scales,
        ),
    ]
}

/// The ranges in the order the rows offer them.
const CENTS: [CentsRange; 3] = [CentsRange::Narrow, CentsRange::Normal, CentsRange::Wide];
const ONSET: [OnsetRange; 2] = [OnsetRange::Narrow, OnsetRange::Normal];

/// The combo row of the dialog with the given name.
fn row(dialog: &adw::PreferencesDialog, name: &str) -> adw::ComboRow {
    find_named(&dialog.child().unwrap(), name)
        .and_downcast::<adw::ComboRow>()
        .unwrap_or_else(|| panic!("no combo row {name}"))
}

/// The options a combo row offers, in order.
fn options(row: &adw::ComboRow) -> Vec<String> {
    let model = row
        .model()
        .and_downcast::<gtk::StringList>()
        .expect("strings");
    (0..model.n_items())
        .map(|i| model.string(i).unwrap().into())
        .collect()
}

/// Both rows offer their options, start at normal and set the session when chosen.
fn range_rows() {
    let session = &TestSession::new().session;
    assert_eq!(session.cents_range(), CentsRange::Normal);
    assert_eq!(session.onset_range(), OnsetRange::Normal);

    let dialog = preferences::build(session);
    let cents = row(&dialog, names::CENTS_RANGE);
    let onset = row(&dialog, names::ONSET_RANGE);
    assert_eq!(cents.title(), tr("Cents scale range"));
    assert_eq!(onset.title(), tr("Onset scale range"));
    assert_eq!(options(&cents), [tr("Narrow"), tr("Normal"), tr("Wide")]);
    assert_eq!(options(&onset), [tr("Narrow"), tr("Normal")]);
    assert_eq!(cents.selected(), 1);
    assert_eq!(onset.selected(), 1);

    cents.set_selected(0);
    assert_eq!(session.cents_range(), CentsRange::Narrow);
    cents.set_selected(2);
    assert_eq!(session.cents_range(), CentsRange::Wide);
    cents.set_selected(1);
    assert_eq!(session.cents_range(), CentsRange::Normal);
    onset.set_selected(0);
    assert_eq!(session.onset_range(), OnsetRange::Narrow);
    assert_eq!(
        session.cents_range(),
        CentsRange::Normal,
        "the rows are independent"
    );
    onset.set_selected(1);
    assert_eq!(session.onset_range(), OnsetRange::Normal);

    // Reopened, the dialog shows what the session holds.
    session.set_cents_range(CentsRange::Wide);
    session.set_onset_range(OnsetRange::Narrow);
    let reopened = preferences::build(session);
    assert_eq!(row(&reopened, names::CENTS_RANGE).selected(), 2);
    assert_eq!(row(&reopened, names::ONSET_RANGE).selected(), 0);

    let window = gtk::Window::builder().application(&test_app()).build();
    window.present();
    let shown = preferences::present(&window, session);
    support::settle();
    shown.close();
}

/// The first gauge of `kind` below `host`.
fn gauge_of(host: &gtk::Widget, kind: ScaleKind) -> ScaleGauge {
    gauges(host)
        .into_iter()
        .find(|g| g.scale().kind == kind)
        .unwrap_or_else(|| panic!("no {kind:?} gauge"))
}

/// The drawn length of the first gauge of `kind` once the page has laid it out.
fn drawn_width(host: &gtk::Widget, kind: ScaleKind) -> i32 {
    assert!(
        support::wait_for(|| gauge_of(host, kind).width() > 0),
        "the {kind:?} gauge was never allocated"
    );
    gauge_of(host, kind).width()
}

/// The note of the report whose scale differs most over the ranges (in tick count or marker
/// position), at least in two, so the range changes what it shows. The fixture take plays so
/// evenly that its onsets are all "on the beat": there only the tick count differs.
fn note_where(report: &TakeReport, scales: impl Fn(&ReportNote) -> Vec<Scale>) -> &ReportNote {
    let distinct = |n: &ReportNote| {
        let mut all = scales(n);
        let mut unique: Vec<Scale> = Vec::new();
        for scale in all.drain(..) {
            if !unique.contains(&scale) {
                unique.push(scale);
            }
        }
        unique.len()
    };
    let best = report
        .notes
        .iter()
        .max_by_key(|n| distinct(n))
        .expect("notes");
    assert!(distinct(best) >= 2, "no note's scale depends on the range");
    best
}

/// Choosing a range in the dialog redraws the shown take's scales at once with the new spacing,
/// while each gauge keeps its drawn length and the panel its size.
fn ranges_redraw_the_scales() {
    let s = analysed("scale_g_major.musicxml", "scale_g_major.m4a");
    let report = s.report();
    assert!(support::wait_for(|| s.page.canvas().layout().is_some()));

    let cents_note = note_where(&report, |n| {
        CENTS
            .iter()
            .filter_map(|r| symbols::cents_cell(n.deviation_cents, *r).scale)
            .collect()
    });
    let onset_note = note_where(&report, |n| {
        ONSET
            .iter()
            .filter_map(|r| symbols::onset_cell(n.onset_deviation_beats, *r, None).scale)
            .collect()
    });

    let dialog = preferences::build(s.session());
    let cents_row = row(&dialog, names::CENTS_RANGE);
    let onset_row = row(&dialog, names::ONSET_RANGE);
    let host = s
        .page
        .panel()
        .details_host()
        .clone()
        .upcast::<gtk::Widget>();
    let panel = s.page.panel().widget().clone().upcast::<gtk::Widget>();
    let size = |w: &gtk::Widget| (w.width(), w.height());

    s.page.select_note(&cents_note.note_id);
    settle_layout(&panel);
    let (host_size, panel_size) = (size(&host), size(&panel));
    let cents_width = drawn_width(&host, ScaleKind::Cents);
    for (index, range) in CENTS.into_iter().enumerate() {
        cents_row.set_selected(index as u32);
        support::settle();
        let expected = symbols::cents_cell(cents_note.deviation_cents, range)
            .scale
            .expect("a cents scale");
        let gauge = gauge_of(&host, ScaleKind::Cents);
        assert_eq!(gauge.scale(), expected, "{range:?}");
        assert_eq!(
            drawn_width(&host, ScaleKind::Cents),
            cents_width,
            "{range:?}"
        );
        assert_eq!(size(&host), host_size, "{range:?}");
        assert_eq!(size(&panel), panel_size, "{range:?}");
    }

    s.page.select_note(&onset_note.note_id);
    settle_layout(&panel);
    let (host_size, panel_size) = (size(&host), size(&panel));
    let onset_width = drawn_width(&host, ScaleKind::Onset);
    for (index, range) in ONSET.into_iter().enumerate() {
        onset_row.set_selected(index as u32);
        support::settle();
        let expected = symbols::onset_cell(onset_note.onset_deviation_beats, range, None)
            .scale
            .expect("an onset scale");
        let gauge = gauge_of(&host, ScaleKind::Onset);
        assert_eq!(gauge.scale(), expected, "{range:?}");
        assert_eq!(
            drawn_width(&host, ScaleKind::Onset),
            onset_width,
            "{range:?}"
        );
        assert_eq!(size(&host), host_size, "{range:?}");
        assert_eq!(size(&panel), panel_size, "{range:?}");
    }
}
