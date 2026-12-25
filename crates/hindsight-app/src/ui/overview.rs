//! The Overview: the aggregate report of one score, from `Engine::aggregate_report` only.
//! It needs no gate of its own, because the engine leaves unrated takes out and counts them
//! under `excluded.unrated`.

use std::cell::{Cell, RefCell};

use gtk4 as gtk;
use gtk4::prelude::*;
use hindsight_core::{AggregateReport, GroupStat, ReviewStatus, Stat};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{ntr, tr};
use hindsight_app::present::errors::unreviewed_notice_words;
use hindsight_app::present::format;
use hindsight_app::present::onset::{byline, note_fraction, spread_fraction};

/// Widget names, so tests can find widgets by name.
pub mod names {
    pub const OVERVIEW: &str = "overview";
    pub const UNREVIEWED_BANNER: &str = "overview-unreviewed-banner";
    pub const LOW_SAMPLE_BANNER: &str = "overview-low-sample-banner";
    pub const REFERENCE_ROW: &str = "overview-reference";
}

/// Page names of the overview's stack.
mod pages {
    pub const EMPTY: &str = "empty";
    pub const REPORT: &str = "report";
}

/// The translated name of a review status.
pub fn review_status_text(status: ReviewStatus) -> String {
    match status {
        ReviewStatus::Unreviewed => tr("Unreviewed"),
        ReviewStatus::Agent => tr("Reviewed by agent"),
        ReviewStatus::Human => tr("Reviewed by human"),
    }
}

/// The aggregate report page. Clones share the widgets.
#[derive(Clone)]
pub struct Overview {
    root: gtk::Stack,
    unreviewed: adw::Banner,
    low_sample: adw::Banner,
    page: adw::PreferencesPage,
    groups: std::rc::Rc<RefCell<Vec<adw::PreferencesGroup>>>,
    /// Whether each group's rhythm line gets its milliseconds underneath.
    milliseconds: std::rc::Rc<Cell<bool>>,
}

impl Default for Overview {
    fn default() -> Self {
        Overview::new()
    }
}

impl Overview {
    /// An overview that shows its empty state until `set_aggregate` is called.
    pub fn new() -> Overview {
        let unreviewed = adw::Banner::builder()
            .name(names::UNREVIEWED_BANNER)
            .build();
        let low_sample = adw::Banner::builder()
            .name(names::LOW_SAMPLE_BANNER)
            .title(tr("Low sample"))
            .build();
        let page = adw::PreferencesPage::builder().vexpand(true).build();

        let report = gtk::Box::new(gtk::Orientation::Vertical, 0);
        report.append(&unreviewed);
        report.append(&low_sample);
        report.append(&page);

        let empty = adw::StatusPage::builder()
            .icon_name("view-list-symbolic")
            .title(tr("No overview yet"))
            .description(tr(
                "Analyse takes of this score to see patterns across them.",
            ))
            .build();

        let root = gtk::Stack::builder().name(names::OVERVIEW).build();
        root.add_named(&empty, Some(pages::EMPTY));
        root.add_named(&report, Some(pages::REPORT));
        root.set_visible_child_name(pages::EMPTY);

        Overview {
            root,
            unreviewed,
            low_sample,
            page,
            groups: Default::default(),
            milliseconds: Default::default(),
        }
    }

    /// The stack to put into a container.
    pub fn widget(&self) -> &gtk::Stack {
        &self.root
    }

    /// Sets whether the milliseconds show under the rhythm line; it applies to the next
    /// [`set_aggregate`](Overview::set_aggregate).
    pub fn set_show_milliseconds(&self, show: bool) {
        self.milliseconds.set(show);
    }

    /// The banner that carries the engine's unreviewed-score notice.
    pub fn unreviewed_banner(&self) -> &adw::Banner {
        &self.unreviewed
    }

    /// The banner shown when the report rests on few takes.
    pub fn low_sample_banner(&self) -> &adw::Banner {
        &self.low_sample
    }

    /// Whether the report is shown, not the empty state.
    pub fn shows_report(&self) -> bool {
        self.root.visible_child_name().as_deref() == Some(pages::REPORT)
    }

    /// Back to the empty state, for a score without an aggregate.
    pub fn clear(&self) {
        self.remove_groups();
        self.unreviewed.set_revealed(false);
        self.low_sample.set_revealed(false);
        self.root.set_visible_child_name(pages::EMPTY);
    }

    /// Shows `report`, replacing what was shown. Safe to call on every refresh.
    pub fn set_aggregate(&self, report: &AggregateReport) {
        self.remove_groups();
        let common = &report.common;

        match &common.unreviewed_notice {
            Some(notice) => {
                self.unreviewed.set_title(&unreviewed_notice_words(notice));
                self.unreviewed.set_revealed(true);
            }
            None => self.unreviewed.set_revealed(false),
        }
        self.low_sample.set_revealed(common.low_sample);

        self.add_group(header_group(report));
        self.add_group(findings_group(report));
        let g = &common.groups;
        for (title, stats, key) in [
            (tr("By pitch"), &g.by_pitch, key_as_is as fn(&str) -> String),
            (tr("By string"), &g.by_string, key_as_is),
            (tr("By position"), &g.by_position, format::position_words),
            (tr("By section"), &g.by_section, key_as_is),
            (
                tr("By subdivision"),
                &g.by_subdivision,
                format::subdivision_words,
            ),
        ] {
            if !stats.is_empty() {
                self.add_group(stats_group(&title, stats, key, self.milliseconds.get()));
            }
        }
        self.add_group(left_out_group(report));
        self.root.set_visible_child_name(pages::REPORT);
    }

    /// Adds a group to the page and remembers it for removal.
    fn add_group(&self, group: adw::PreferencesGroup) {
        self.page.add(&group);
        self.groups.borrow_mut().push(group);
    }

    /// Removes every group added by [`add_group`](Overview::add_group).
    fn remove_groups(&self) {
        for group in self.groups.borrow_mut().drain(..) {
            self.page.remove(&group);
        }
    }
}

/// A plain row; an empty `subtitle` is left off.
fn row(title: &str, subtitle: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .use_markup(false)
        .subtitle_selectable(false)
        .build();
    if !subtitle.is_empty() {
        row.set_subtitle(subtitle);
    }
    row
}

/// A take count with its unit.
fn takes_text(n: usize) -> String {
    let count = u32::try_from(n).unwrap_or(u32::MAX);
    ntr("{n} take", "{n} takes", count).replace("{n}", &n.to_string())
}

/// The reference, review status and take counts of the report.
fn header_group(report: &AggregateReport) -> adw::PreferencesGroup {
    let common = &report.common;
    let group = adw::PreferencesGroup::new();

    let reference = row(
        &tr("Reference: {name} (version {version})")
            .replace("{name}", &common.reference.name)
            .replace("{version}", &common.reference.version.to_string()),
        "",
    );
    reference.set_widget_name(names::REFERENCE_ROW);
    group.add(&reference);

    group.add(&row(
        &tr("Review status"),
        &review_status_text(common.score_review_status),
    ));

    let included = report.included.len();
    group.add(&row(
        &tr("Takes included"),
        &tr("{included} of {total}")
            .replace("{included}", &included.to_string())
            .replace("{total}", &takes_text(report.takes_total)),
    ));
    group
}

/// The report's findings, or a row saying there are none.
fn findings_group(report: &AggregateReport) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title(tr("Findings"))
        .build();
    let findings = &report.common.findings;
    if findings.is_empty() {
        group.add(&row(&tr("No findings"), ""));
    }
    for f in findings {
        let mut detail = vec![format::n_label(f.n), takes_text(f.takes)];
        detail.extend(f.qualifiers.iter().cloned());
        group.add(&row(&f.text, &detail.join(" · ")));
    }
    group
}

/// Fills the `{mean}`, `{sd}` and `{n}` placeholders of `label`; a missing figure shows as a dash.
fn stat_text(label: &str, stat: &Stat, mean: fn(f64) -> String, sd: fn(f64) -> String) -> String {
    label
        .replace("{mean}", &stat.mean.map_or_else(|| mean(f64::NAN), mean))
        .replace("{sd}", &stat.sd.map_or_else(|| sd(f64::NAN), sd))
        .replace("{n}", &format::n_label(stat.n))
}

/// The lines under a group's key: intonation, then rhythm against the written music, then the
/// rhythm in milliseconds when `milliseconds` is on.
fn group_subtitle(stat: &GroupStat, milliseconds: bool) -> String {
    let mut lines = vec![
        stat_text(
            &tr("Intonation: mean {mean}, sd {sd}, {n}"),
            &stat.intonation_cents,
            format::cents_text,
            format::cents_unsigned,
        ),
        rhythm_text(&stat.rhythm_beats),
    ];
    if milliseconds && stat.rhythm_ms.n > 0 {
        lines.push(stat_text(
            &tr("In milliseconds: mean {mean}, sd {sd}"),
            &stat.rhythm_ms,
            byline,
            format::ms_unsigned,
        ));
    }
    lines.join("\n")
}

/// The rhythm line: the mean and spread as fractions of a note, a dash where the engine gave
/// none.
fn rhythm_text(stat: &Stat) -> String {
    let dash = format::cents_unsigned(f64::NAN);
    tr("Rhythm: mean {mean}, sd {sd}, {n}")
        .replace(
            "{mean}",
            &stat
                .mean
                .map_or_else(|| dash.clone(), |beats| note_fraction(beats).words),
        )
        .replace(
            "{sd}",
            &stat.sd.map_or(dash, |beats| spread_fraction(beats).words),
        )
        .replace("{n}", &format::n_label(stat.n))
}

/// The key of a group that needs no translation.
fn key_as_is(key: &str) -> String {
    key.to_string()
}

/// One row per key of a grouping, such as by pitch; `key` words the key.
fn stats_group(
    title: &str,
    stats: &[GroupStat],
    key: fn(&str) -> String,
    milliseconds: bool,
) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title(title).build();
    for stat in stats {
        group.add(&row(&key(&stat.key), &group_subtitle(stat, milliseconds)));
    }
    group
}

/// What the report left out: takes by reason, and notes missing from the string and position
/// groups.
fn left_out_group(report: &AggregateReport) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title(tr("Left out"))
        .build();
    let excluded = &report.excluded;
    let by_reason = [
        (tr("Low confidence"), excluded.low_confidence),
        (tr("Not analysable"), excluded.not_analysable),
        (tr("Not analysed yet"), excluded.not_analysed),
        (tr("Awaiting your rating"), excluded.unrated),
    ];
    let mut any = false;
    for (reason, n) in by_reason {
        if n > 0 {
            any = true;
            group.add(&row(&reason, &takes_text(n)));
        }
    }
    if !any {
        group.add(&row(&tr("No takes left out"), ""));
    }

    let notes = &report.common.grouping_exclusions;
    group.add(&row(
        &tr("Notes left out of the string groups"),
        &notes.no_string_marking.to_string(),
    ));
    group.add(&row(
        &tr("Notes left out of the position groups"),
        &notes.no_position.to_string(),
    ));
    group
}
