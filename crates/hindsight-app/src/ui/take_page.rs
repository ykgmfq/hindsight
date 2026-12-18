//! The page of one take: its state while it is analysed, the rating prompt under ear training,
//! and its report as Notation, Summary and Notes. Every figure comes from a `TakeReport`, and
//! the ear-training gate is asked before any report is fetched or any figure is drawn.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use gtk4 as gtk;
use gtk4::prelude::*;
use hindsight_core::{
    Analysis, AnalysisState, Outcome, Rating, ReportId, ReportNote, ReviewStatus, ScoreId, Take,
    TakeId, TakeReport, Versions,
};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::session::{ReportRecord, Session};
use crate::ui::notes_table::{self, NotesTable};
use crate::ui::overview;
use crate::ui::score_canvas::{CANVAS_INSET, ScoreCanvas};
use hindsight_app::present::compare::{ComparisonOutcome, ReportComparison, compare};
use hindsight_app::present::errors::{
    ErrorContext, error_sentence, reason_sentence, unreviewed_notice_words,
};
use hindsight_app::present::format;
use hindsight_app::present::gate::{Visibility, gate};
use hindsight_app::present::marks::{OccurrenceChoice, marks};
use hindsight_app::present::take_status::{TakeStatus, take_status};

/// Widget names, so tests can find widgets by name.
pub mod names {
    pub const PAGE: &str = "take-page";
    pub const CONTENT: &str = "take-content";
    pub const VIEWS: &str = "take-views";
    pub const ANALYSE_AGAIN: &str = "take-analyse-again";
    pub const STATE: &str = "take-state";
    pub const PROMPT: &str = "take-rating-prompt";
    pub const RATE_POOR: &str = "take-rate-poor";
    pub const RATE_AVERAGE: &str = "take-rate-average";
    pub const RATE_ABOVE_AVERAGE: &str = "take-rate-above-average";
    pub const UNREVIEWED_BANNER: &str = "take-unreviewed-banner";
    pub const OUTCOME_BANNER: &str = "take-outcome-banner";
    pub const FAILURE_BANNER: &str = "take-failure-banner";
    pub const EARLIER_BANNER: &str = "take-earlier-banner";
    pub const OCCURRENCE: &str = "take-occurrence";
    pub const DETAILS: &str = "take-note-details";
    pub const SUMMARY: &str = "take-summary";
}

/// Names of the pages of the view stack.
pub mod views {
    pub const NOTATION: &str = "notation";
    pub const SUMMARY: &str = "summary";
    pub const NOTES: &str = "notes";
}

/// The action `Ctrl+R` and the header button run, in the `take` group of the page.
const ANALYSE_AGAIN_ACTION: &str = "take.analyse-again";

/// Page names of the outer stack.
mod pages {
    pub const STATE: &str = "state";
    pub const PROMPT: &str = "prompt";
    pub const REPORT: &str = "report";
}

/// What the page shows instead of, or as, the report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content {
    /// The take's state in words; no figure.
    State,
    /// The rating prompt that replaces the whole page under ear training.
    Prompt,
    Report,
}

/// The translated name of a review status.
pub fn review_status_text(status: ReviewStatus) -> String {
    overview::review_status_text(status)
}

/// The translated name of a rating.
pub fn rating_text(rating: Rating) -> String {
    match rating {
        Rating::Poor => tr("Poor"),
        Rating::Average => tr("Average"),
        Rating::AboveAverage => tr("Above average"),
    }
}

/// The translated name of an analysis outcome.
fn outcome_words(outcome: Outcome) -> String {
    match outcome {
        Outcome::Analysed => tr("Analysed"),
        Outcome::LowConfidence => tr("Low confidence"),
        Outcome::NotAnalysable => tr("Not analysable"),
    }
}

/// “Same result as before”, or what changed.
pub fn comparison_line(comparison: &ReportComparison) -> String {
    match &comparison.outcome {
        ComparisonOutcome::Same => tr("Same result as before"),
        ComparisonOutcome::Changed {
            tuning_offset: (previous, latest),
            notes_changed,
            notes_compared,
        } => {
            let cents = |v: &Option<f64>| v.map_or_else(|| "\u{2013}".to_string(), format::cents);
            tr("Result changed: tuning offset {a} → {b} cents, {n} of {m} notes differ")
                .replace("{a}", &cents(previous))
                .replace("{b}", &cents(latest))
                .replace("{n}", &notes_changed.to_string())
                .replace("{m}", &notes_compared.to_string())
        }
    }
}

/// The versions that produced a report.
pub fn version_line(report: &TakeReport, versions: &Versions) -> String {
    tr("Analysis {analysis_version} · Reference {name} {version} · Decoder {decoder}")
        .replace("{analysis_version}", &versions.analysis_version)
        .replace("{name}", &report.common.reference.name)
        .replace("{version}", &versions.reference.version.to_string())
        .replace("{decoder}", &versions.decoder)
}

/// One labelled value of the note details panel. A row without a value heads the rows below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailRow {
    pub label: String,
    pub value: String,
}

impl DetailRow {
    /// A row with `label` and `value`; an empty value makes it a heading.
    fn new(label: String, value: impl Into<String>) -> DetailRow {
        DetailRow {
            label,
            value: value.into(),
        }
    }
}

/// `value`, or a dash when there is none.
fn or_missing(value: Option<String>) -> String {
    value.unwrap_or_else(|| "\u{2013}".to_string())
}

/// The rows of the details panel for `note_id`: the note, then every occurrence with its cents,
/// milliseconds and status. Empty when the report knows no such note.
pub fn note_detail_rows(report: &TakeReport, note_id: &str) -> Vec<DetailRow> {
    let played: Vec<&ReportNote> = report
        .notes
        .iter()
        .filter(|n| n.note_id == note_id)
        .collect();
    let missed: Vec<_> = report
        .missed
        .iter()
        .filter(|m| m.note_id == note_id)
        .collect();
    let mut rows = Vec::new();
    if let Some(first) = played.first() {
        rows.push(DetailRow::new(tr("Pitch"), first.pitch.clone()));
        rows.push(DetailRow::new(tr("Measure"), first.measure_number.clone()));
        rows.push(DetailRow::new(tr("Beat"), first.beat.to_string()));
        rows.push(DetailRow::new(
            tr("String"),
            or_missing(first.string.map(|s| s.to_string())),
        ));
        rows.push(DetailRow::new(
            tr("Position"),
            or_missing(first.position.as_deref().map(format::position_words)),
        ));
    } else if let Some(first) = missed.first() {
        rows.push(DetailRow::new(tr("Measure"), first.measure_number.clone()));
        rows.push(DetailRow::new(tr("Beat"), first.beat.to_string()));
    }
    let several = played.len() + missed.len() > 1;
    for n in &played {
        if several {
            rows.push(DetailRow::new(notes_table::occurrence_text(n), ""));
        }
        rows.push(DetailRow::new(
            tr("Deviation (cents)"),
            notes_table::cents_text(n),
        ));
        rows.push(DetailRow::new(tr("Onset (ms)"), notes_table::ms_text(n)));
        rows.push(DetailRow::new(
            tr("Status"),
            notes_table::status_text(n.status),
        ));
    }
    for m in &missed {
        if several {
            rows.push(DetailRow::new(
                tr("Pass {pass}").replace("{pass}", &m.pass.to_string()),
                "",
            ));
        }
        rows.push(DetailRow::new(tr("Status"), tr("Missed")));
    }
    rows
}

/// The text of the details panel, which is also what is announced.
pub fn details_text(rows: &[DetailRow]) -> String {
    rows.iter()
        .map(|r| {
            if r.value.is_empty() {
                r.label.clone()
            } else {
                format!("{}: {}", r.label, r.value)
            }
        })
        .collect::<Vec<_>>()
        .join(". ")
}

/// How the Summary view builds a section from its rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SectionKind {
    Plain,
    Comparison,
    History,
}

/// A titled group of the Summary view with its rows as `(title, value)`.
#[derive(Clone, Debug)]
pub struct SummarySection {
    pub title: String,
    pub rows: Vec<(String, String)>,
    kind: SectionKind,
    /// The earlier report each row of a history section opens.
    targets: Vec<ReportId>,
}

impl SummarySection {
    /// A section of plain `(title, value)` rows.
    fn plain(title: String, rows: Vec<(String, String)>) -> SummarySection {
        SummarySection {
            title,
            rows,
            kind: SectionKind::Plain,
            targets: Vec::new(),
        }
    }
}

/// A `(title, value)` row of a summary section.
fn row(title: String, value: impl ToString) -> (String, String) {
    (title, value.to_string())
}

/// The sections of one report. A report that is not `analysed` has only its result, with the
/// reason and the tuning offset, and says the take is left out of the overall figures.
fn report_sections(report: &TakeReport) -> Vec<SummarySection> {
    let counts = &report.counts;
    let mut result = vec![row(tr("Status"), outcome_words(report.outcome))];
    if let Some(reason) = &report.outcome_reason {
        let sentence = reason_sentence(&reason.code, &reason.message, &ErrorContext::default());
        if !sentence.is_empty() {
            result.push(row(tr("Reason"), sentence));
        }
    }
    if let Some(offset) = report.tuning_offset_cents {
        let mut value = format::cents_text(offset);
        if counts.matched > 0 {
            value = format!("{value} · {}", format::n_label(counts.matched));
        }
        result.push(row(tr("Tuning offset"), value));
    }
    if let Some(rating) = &report.rating {
        result.push(row(tr("Your rating"), rating_text(rating.value)));
    }
    if report.outcome != Outcome::Analysed {
        result.push(row(
            tr("Left out of the overview"),
            tr("This take is left out of the overall figures."),
        ));
        return vec![SummarySection::plain(tr("Result"), result)];
    }
    let mut sections = vec![SummarySection::plain(tr("Result"), result)];

    let mut tempo = Vec::new();
    if let Some(t) = &report.tempo {
        if let Some(overall) = t.overall_qpm {
            tempo.push(row(tr("Overall tempo"), format::qpm(overall)));
        }
        for p in &t.section_passes {
            tempo.push(row(
                tr("{section} · Pass {pass}")
                    .replace("{section}", &p.section_id)
                    .replace("{pass}", &p.pass.to_string()),
                tr("{qpm} · drift {drift} · {n}")
                    .replace("{qpm}", &format::qpm(p.mean_qpm))
                    .replace("{drift}", &format::percent_signed(p.drift_percent))
                    .replace("{n}", &format::n_label(p.n)),
            ));
        }
    }
    if !tempo.is_empty() {
        sections.push(SummarySection::plain(tr("Tempo by section"), tempo));
    }

    sections.push(SummarySection::plain(
        tr("Notes"),
        vec![
            row(tr("Correct notes"), counts.correct),
            row(tr("Wrong-pitch notes"), counts.wrong_pitch),
            row(tr("Extra notes"), counts.extra),
            row(tr("Missed notes"), counts.missed),
        ],
    ));
    let excluded = &counts.excluded;
    sections.push(SummarySection::plain(
        tr("Left out"),
        vec![
            row(tr("Double stops"), excluded.simultaneous),
            row(tr("Grace notes"), excluded.grace),
            row(tr("Ornaments"), excluded.ornament),
            row(tr("Harmonics"), excluded.harmonic),
            row(tr("Rhythm not fitted"), excluded.rhythm_unfitted),
        ],
    ));

    let mut jumps = vec![row(tr("Jumps recorded"), report.jumps.len())];
    for j in &report.jumps {
        let template = match j.kind {
            hindsight_core::JumpKind::Restart => tr("Restart from m. {from} to m. {to}"),
            hindsight_core::JumpKind::SkipForward => tr("Skip from m. {from} to m. {to}"),
        };
        jumps.push(row(
            template
                .replace("{from}", &j.from_measure_number)
                .replace("{to}", &j.to_measure_number),
            tr("at {seconds} s").replace("{seconds}", &format!("{:.1}", j.at_seconds)),
        ));
    }
    sections.push(SummarySection::plain(tr("Jumps"), jumps));
    sections
}

/// What the notation view lets the player choose between, when a note was played more than once.
fn occurrence_options(report: &TakeReport) -> Vec<OccurrenceChoice> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for n in &report.notes {
        *seen.entry(n.note_id.as_str()).or_default() += 1;
    }
    let mut options = vec![OccurrenceChoice::Latest];
    if seen.values().all(|n| *n <= 1) {
        return options;
    }
    let passes = report.notes.iter().map(|n| n.pass).max().unwrap_or(1);
    let attempts = report.notes.iter().map(|n| n.attempt).max().unwrap_or(1);
    if passes > 1 {
        options.extend((1..=passes).map(OccurrenceChoice::Pass));
    }
    if attempts > 1 {
        options.extend((1..=attempts).map(OccurrenceChoice::Attempt));
    }
    options
}

/// The translated entry of the occurrence switcher.
fn occurrence_label(choice: OccurrenceChoice) -> String {
    match choice {
        OccurrenceChoice::Latest => tr("Latest"),
        OccurrenceChoice::Pass(n) => tr("Pass {n}").replace("{n}", &n.to_string()),
        OccurrenceChoice::Attempt(n) => tr("Attempt {n}").replace("{n}", &n.to_string()),
    }
}

/// A row with a right-aligned value; an empty `value` leaves the title alone.
fn value_row(title: &str, value: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .use_markup(false)
        .build();
    if !value.is_empty() {
        row.add_suffix(
            &gtk::Label::builder()
                .label(value)
                .valign(gtk::Align::Center)
                .xalign(1.0)
                .wrap(true)
                .justify(gtk::Justification::Right)
                .css_classes(["numeric"])
                .build(),
        );
    }
    row
}

/// A list box in the boxed-list style, without selection.
fn boxed_list() -> gtk::ListBox {
    gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build()
}

/// One report of the side-by-side comparison.
fn report_card(heading: &str, record: &ReportRecord, report: &TakeReport) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
    card.append(
        &gtk::Label::builder()
            .label(heading)
            .xalign(0.0)
            .css_classes(["heading"])
            .build(),
    );
    card.append(
        &gtk::Label::builder()
            .label(version_line(report, &record.versions))
            .xalign(0.0)
            .wrap(true)
            .css_classes(["caption", "dim-label"])
            .build(),
    );
    let list = boxed_list();
    for (title, value) in report_sections(report)
        .into_iter()
        .flat_map(|s| s.rows)
        .filter(|(t, _)| {
            [
                tr("Tuning offset"),
                tr("Correct notes"),
                tr("Wrong-pitch notes"),
                tr("Extra notes"),
                tr("Missed notes"),
            ]
            .contains(t)
        })
    {
        list.append(&value_row(&title, &value));
    }
    card.append(&list);
    card
}

/// The least height of the score canvas, in px; the window's least height leaves room for it.
const CANVAS_MIN_HEIGHT: i32 = 120;

/// A no-argument callback that is safe to hand to GTK signals.
type Handler = Rc<dyn Fn()>;

/// What the heavy rendering was last done for; an equal key means nothing to redo.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RenderKey {
    report: ReportId,
    records: usize,
    viewing: Option<ReportId>,
}

/// The page's widgets and state, shared by every clone of [`TakePage`].
struct State {
    session: Rc<Session>,
    score: ScoreId,
    take: TakeId,
    page: adw::NavigationPage,
    toasts: adw::ToastOverlay,
    analyse_again: gtk::Button,
    analyse_action: gio::SimpleAction,
    outer: gtk::Stack,

    state_page: adw::StatusPage,
    progress: gtk::ProgressBar,
    prompt: RefCell<Option<adw::StatusPage>>,

    reference: gtk::Label,
    review: gtk::Label,
    rating: gtk::Label,
    unreviewed: adw::Banner,
    failure: adw::Banner,
    earlier: adw::Banner,
    view_stack: adw::ViewStack,

    outcome: adw::Banner,
    occurrence_row: gtk::Box,
    occurrence: gtk::DropDown,
    canvas: ScoreCanvas,
    details: gtk::ListBox,
    details_scroller: gtk::ScrolledWindow,
    details_hint: gtk::Label,
    table: NotesTable,
    summary: adw::PreferencesPage,
    summary_groups: RefCell<Vec<adw::PreferencesGroup>>,

    reports: RefCell<HashMap<ReportId, Rc<TakeReport>>>,
    shown: RefCell<Option<Rc<TakeReport>>>,
    viewing: RefCell<Option<ReportId>>,
    key: RefCell<Option<RenderKey>>,
    notation_set: Cell<bool>,
    choice: Cell<OccurrenceChoice>,
    choices: RefCell<Vec<OccurrenceChoice>>,
    updating: Cell<bool>,
    selected: RefCell<Option<String>>,
    rows: RefCell<Vec<DetailRow>>,
    sections: RefCell<Vec<SummarySection>>,
    announcements: RefCell<Vec<String>>,
    marks: Cell<usize>,
}

/// The page of one take, to push onto the navigation view. Clones share the widgets. The owner
/// calls [`TakePage::refresh`] on every session change.
#[derive(Clone)]
pub struct TakePage {
    state: Rc<State>,
}

impl TakePage {
    /// The page of `take` in `score`, already refreshed from the session.
    pub fn new(session: Rc<Session>, score: ScoreId, take: TakeId) -> TakePage {
        let canvas = ScoreCanvas::new();
        canvas.set_reserve_mark_room(true);
        // Inset inside the scroller; the clip keeps scrolled content out of the inset.
        canvas.set_margin_top(CANVAS_INSET);
        canvas.set_margin_bottom(CANVAS_INSET);
        canvas.set_margin_start(CANVAS_INSET);
        canvas.set_margin_end(CANVAS_INSET);
        canvas.set_overflow(gtk::Overflow::Hidden);
        let table = NotesTable::new();

        let analyse_again = gtk::Button::builder()
            .name(names::ANALYSE_AGAIN)
            .label(tr("Analyse Again"))
            .tooltip_text(tr("Analyse Again"))
            .can_shrink(true)
            .action_name(ANALYSE_AGAIN_ACTION)
            .build();
        let header = adw::HeaderBar::new();
        header.pack_end(&analyse_again);

        let progress = gtk::ProgressBar::builder()
            .visible(false)
            .halign(gtk::Align::Center)
            .width_request(240)
            .build();
        progress.update_property(&[gtk::accessible::Property::Label(&tr("Analysis progress"))]);
        let state_page = adw::StatusPage::builder()
            .name(names::STATE)
            .icon_name("audio-x-generic-symbolic")
            .child(&progress)
            .vexpand(true)
            .build();

        let (occurrence_row, occurrence) = occurrence_switcher();
        let outcome = adw::Banner::builder().name(names::OUTCOME_BANNER).build();
        let details = gtk::ListBox::builder()
            .name(names::DETAILS)
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .margin_start(12)
            .margin_end(12)
            .margin_top(6)
            .margin_bottom(12)
            .build();
        details.update_property(&[gtk::accessible::Property::Label(&tr("Note details"))]);
        let canvas_scroller = gtk::ScrolledWindow::builder()
            .child(&canvas)
            .vexpand(true)
            .min_content_height(CANVAS_MIN_HEIGHT)
            .build();
        let details_scroller = gtk::ScrolledWindow::builder()
            .child(&details)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(240)
            .visible(false)
            .build();
        // A blank card would cover the foot of the score, so until a note is selected a line of
        // text stands in for the list.
        let details_hint = gtk::Label::builder()
            .label(tr("Select a note to see its details"))
            .css_classes(["dim-label"])
            .margin_start(12)
            .margin_end(12)
            .margin_top(10)
            .margin_bottom(10)
            .wrap(true)
            .build();
        let notation = gtk::Box::new(gtk::Orientation::Vertical, 0);
        notation.append(&outcome);
        notation.append(&occurrence_row);
        notation.append(&canvas_scroller);
        notation.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        notation.append(&details_hint);
        notation.append(&details_scroller);

        let summary = adw::PreferencesPage::builder().name(names::SUMMARY).build();

        let view_stack = adw::ViewStack::builder()
            .name(names::VIEWS)
            .vexpand(true)
            .build();
        view_stack.add_titled_with_icon(
            &notation,
            Some(views::NOTATION),
            &tr("Notation"),
            "audio-x-generic-symbolic",
        );
        view_stack.add_titled_with_icon(
            &summary,
            Some(views::SUMMARY),
            &tr("Summary"),
            "view-list-symbolic",
        );
        view_stack.add_titled_with_icon(
            table.widget(),
            Some(views::NOTES),
            &tr("Notes"),
            "view-continuous-symbolic",
        );
        let switcher = adw::ViewSwitcherBar::builder()
            .stack(&view_stack)
            .reveal(true)
            .build();

        let reference = header_label();
        let review = header_label();
        let rating = header_label();
        rating.set_visible(false);
        let facts = gtk::Box::new(gtk::Orientation::Vertical, 2);
        facts.set_margin_start(12);
        facts.set_margin_end(12);
        facts.set_margin_top(6);
        facts.set_margin_bottom(6);
        for label in [&reference, &review, &rating] {
            facts.append(label);
        }
        let unreviewed = adw::Banner::builder()
            .name(names::UNREVIEWED_BANNER)
            .build();
        let failure = adw::Banner::builder().name(names::FAILURE_BANNER).build();
        let earlier = adw::Banner::builder()
            .name(names::EARLIER_BANNER)
            .button_label(tr("Show Latest Report"))
            .build();
        earlier.set_title(&tr("This is an earlier report of this take."));
        let report_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        for part in [
            facts.upcast_ref::<gtk::Widget>(),
            unreviewed.upcast_ref(),
            failure.upcast_ref(),
            earlier.upcast_ref(),
            view_stack.upcast_ref(),
            switcher.upcast_ref(),
        ] {
            report_box.append(part);
        }

        let outer = gtk::Stack::builder()
            .name(names::CONTENT)
            .vexpand(true)
            .build();
        outer.add_named(&state_page, Some(pages::STATE));
        outer.add_named(&report_box, Some(pages::REPORT));
        outer.set_visible_child_name(pages::STATE);

        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&outer));
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&toasts));

        let page = adw::NavigationPage::builder()
            .name(names::PAGE)
            .tag(take.as_str())
            .title(tr("Take"))
            .child(&toolbar)
            .build();

        let analyse_action = gio::SimpleAction::new("analyse-again", None);
        let group = gio::SimpleActionGroup::new();
        group.add_action(&analyse_action);
        page.insert_action_group("take", Some(&group));
        let shortcuts = gtk::ShortcutController::new();
        shortcuts.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<Control>r"),
            Some(gtk::NamedAction::new(ANALYSE_AGAIN_ACTION)),
        ));
        // Focus may still sit on the row of the score page below, so the key must not need it.
        shortcuts.set_scope(gtk::ShortcutScope::Global);
        page.add_controller(shortcuts);

        let state = Rc::new(State {
            session,
            score,
            take,
            page,
            toasts,
            analyse_again,
            analyse_action,
            outer,
            state_page,
            progress,
            prompt: RefCell::new(None),
            reference,
            review,
            rating,
            unreviewed,
            failure,
            earlier,
            view_stack,
            outcome,
            occurrence_row,
            occurrence,
            canvas,
            details,
            details_scroller,
            details_hint,
            table,
            summary,
            summary_groups: RefCell::new(Vec::new()),
            reports: RefCell::new(HashMap::new()),
            shown: RefCell::new(None),
            viewing: RefCell::new(None),
            key: RefCell::new(None),
            notation_set: Cell::new(false),
            choice: Cell::new(OccurrenceChoice::Latest),
            choices: RefCell::new(vec![OccurrenceChoice::Latest]),
            updating: Cell::new(false),
            selected: RefCell::new(None),
            rows: RefCell::new(Vec::new()),
            sections: RefCell::new(Vec::new()),
            announcements: RefCell::new(Vec::new()),
            marks: Cell::new(0),
        });
        let page = TakePage { state };
        page.connect_signals();
        page.refresh();
        page
    }

    /// Keeps the canvas, the Notes table and the details in step, and wires the buttons.
    fn connect_signals(&self) {
        let s = &self.state;
        let on = |f: fn(&TakePage)| -> Handler {
            let weak = Rc::downgrade(&self.state);
            Rc::new(move || {
                if let Some(state) = weak.upgrade() {
                    f(&TakePage { state });
                }
            })
        };

        let again = on(TakePage::analyse_again);
        s.analyse_action.connect_activate(move |_, _| again());
        let latest = on(TakePage::show_latest_report);
        s.earlier.connect_button_clicked(move |_| latest());

        let weak = self.weak();
        s.canvas.connect_note_selected(move |_, id| {
            if let Some(page) = Self::upgrade(&weak) {
                page.state.table.select_note(id);
                page.show_details(Some(id), true);
            }
        });
        let weak = self.weak();
        s.canvas.connect_selection_cleared(move |_| {
            if let Some(page) = Self::upgrade(&weak) {
                page.state.table.clear_selection();
                page.show_details(None, false);
            }
        });
        let weak = self.weak();
        s.canvas.connect_details_requested(move |_| {
            if let Some(page) = Self::upgrade(&weak) {
                page.state.details.grab_focus();
            }
        });
        let weak = self.weak();
        s.table.connect_note_selected(move |id| {
            if let Some(page) = Self::upgrade(&weak) {
                page.state.canvas.select_note(Some(id));
                page.show_details(Some(id), true);
            }
        });
        let weak = self.weak();
        s.occurrence.connect_selected_notify(move |drop_down| {
            let Some(page) = Self::upgrade(&weak) else {
                return;
            };
            if page.state.updating.get() {
                return;
            }
            let chosen = page
                .state
                .choices
                .borrow()
                .get(drop_down.selected() as usize)
                .copied();
            if let Some(choice) = chosen {
                page.state.choice.set(choice);
                page.apply_marks();
            }
        });
    }

    /// A handle for signal handlers, so they do not keep the page alive.
    fn weak(&self) -> Weak<State> {
        Rc::downgrade(&self.state)
    }

    /// The page behind a handle from [`weak`](TakePage::weak), unless it was dropped.
    fn upgrade(weak: &Weak<State>) -> Option<TakePage> {
        weak.upgrade().map(|state| TakePage { state })
    }

    /// The navigation page to push.
    pub fn page(&self) -> &adw::NavigationPage {
        &self.state.page
    }

    /// The Notation, Summary and Notes pages; the window switches between them with Alt+1 to 3.
    pub fn view_stack(&self) -> &adw::ViewStack {
        &self.state.view_stack
    }

    /// The canvas of the Notation view.
    pub fn canvas(&self) -> &ScoreCanvas {
        &self.state.canvas
    }

    /// The table of the Notes view.
    pub fn notes_table(&self) -> &NotesTable {
        &self.state.table
    }

    /// The **Analyse Again** button in the header.
    pub fn analyse_again_button(&self) -> &gtk::Button {
        &self.state.analyse_again
    }

    /// The page that states the take's status in words.
    pub fn status_page(&self) -> &adw::StatusPage {
        &self.state.state_page
    }

    /// The analysis progress bar of the status page.
    pub fn progress(&self) -> &gtk::ProgressBar {
        &self.state.progress
    }

    /// The banner that carries the engine's unreviewed-score notice.
    pub fn unreviewed_banner(&self) -> &adw::Banner {
        &self.state.unreviewed
    }

    /// The reason a take is low confidence or not analysable.
    pub fn outcome_banner(&self) -> &adw::Banner {
        &self.state.outcome
    }

    /// The reason a new analysis failed while the earlier report stays in view.
    pub fn failure_banner(&self) -> &adw::Banner {
        &self.state.failure
    }

    /// Shown while an earlier report is displayed; its button returns to the latest.
    pub fn earlier_banner(&self) -> &adw::Banner {
        &self.state.earlier
    }

    /// The drop-down that picks which occurrence of a repeated note carries the marks.
    pub fn occurrence_switcher(&self) -> &gtk::DropDown {
        &self.state.occurrence
    }

    /// Whether the occurrence switcher is shown, which it is only when a note was played twice.
    pub fn occurrence_switcher_visible(&self) -> bool {
        self.state.occurrence_row.is_visible()
    }

    /// The occurrence the marks are drawn for.
    pub fn occurrence(&self) -> OccurrenceChoice {
        self.state.choice.get()
    }

    /// The occurrences the switcher offers.
    pub fn occurrence_choices(&self) -> Vec<OccurrenceChoice> {
        self.state.choices.borrow().clone()
    }

    /// What the page shows now.
    pub fn content(&self) -> Content {
        match self.state.outer.visible_child_name().as_deref() {
            Some(pages::REPORT) => Content::Report,
            Some(pages::PROMPT) => Content::Prompt,
            _ => Content::State,
        }
    }

    /// The report on show; `None` while the page shows a state or the prompt.
    pub fn shown_report(&self) -> Option<Rc<TakeReport>> {
        self.state.shown.borrow().clone()
    }

    /// How many marks the canvas was given.
    pub fn mark_count(&self) -> usize {
        self.state.marks.get()
    }

    /// The rows of the note details panel.
    pub fn detail_rows(&self) -> Vec<DetailRow> {
        self.state.rows.borrow().clone()
    }

    /// The text of the note details panel.
    pub fn details_text(&self) -> String {
        details_text(&self.state.rows.borrow())
    }

    /// Everything announced to screen readers so far, oldest first.
    pub fn announcements(&self) -> Vec<String> {
        self.state.announcements.borrow().clone()
    }

    /// The sections of the Summary view.
    pub fn summary_sections(&self) -> Vec<SummarySection> {
        self.state.sections.borrow().clone()
    }

    /// Selects a note in the canvas, the Notes table and the details, as the player does.
    pub fn select_note(&self, note_id: &str) {
        let s = &self.state;
        s.canvas.select_note(Some(note_id));
        s.table.select_note(note_id);
        self.show_details(Some(note_id), true);
    }

    /// Starts a new analysis of the take.
    pub fn analyse_again(&self) {
        let s = &self.state;
        if let Err(sentence) = s.session.analyse_again(&s.take) {
            s.toasts.add_toast(adw::Toast::new(&sentence));
        }
        self.refresh();
    }

    /// Shows an earlier report of the take whole, from the Previous reports list.
    pub fn show_earlier_report(&self, id: &ReportId) {
        *self.state.viewing.borrow_mut() = Some(id.clone());
        self.refresh();
    }

    /// Goes back from an earlier report to the latest one.
    pub fn show_latest_report(&self) {
        *self.state.viewing.borrow_mut() = None;
        self.refresh();
    }

    /// Records the player's rating, which lets the gate show the report.
    fn rate(&self, rating: Rating) {
        let s = &self.state;
        let outcome = s
            .session
            .engine
            .set_rating(&s.take, rating.as_str())
            .and_then(|_| s.session.take_report(&s.take));
        if let Err(err) = outcome {
            let sentence = error_sentence(&err, &ErrorContext::default());
            s.toasts.add_toast(adw::Toast::new(&sentence));
        }
        self.refresh();
        // Other views of the take, such as its row, learn that the report is now shown.
        s.session.refresh();
    }

    /// Reads the take again and shows what the gate allows. The report is fetched only when the
    /// gate has let it through.
    pub fn refresh(&self) {
        let s = &self.state;
        let engine = &s.session.engine;
        let (Ok(take), Ok(settings)) = (engine.take(&s.take), engine.settings()) else {
            return;
        };
        let analyses = engine.analyses(&s.take).unwrap_or_default();
        let records = s.session.report_records(&s.take);
        let earlier = s.session.earlier_report(&s.take);
        let status = take_status(&take, analyses.last(), &settings, earlier.as_ref());

        s.page
            .set_title(&take.label.clone().unwrap_or_else(|| tr("Take")));
        s.analyse_action.set_enabled(matches!(
            status,
            TakeStatus::Analysed
                | TakeStatus::LowConfidence { .. }
                | TakeStatus::NotAnalysable { .. }
                | TakeStatus::AnalysisFailed { .. }
                | TakeStatus::AwaitingRating
                | TakeStatus::ReadyToAnalyse
        ));

        match gate(&settings, &take, !records.is_empty()) {
            Visibility::Hidden { prompt_rating } => {
                self.forget_report();
                if prompt_rating {
                    self.show_prompt();
                } else {
                    self.show_state(&status, &take);
                }
            }
            Visibility::Shown => self.refresh_shown(&take, &analyses, &status),
        }
    }

    /// Shows a report when the status has one, else the status in words.
    fn refresh_shown(&self, take: &Take, analyses: &[Analysis], status: &TakeStatus) {
        let report = match status {
            TakeStatus::CopyingMedia
            | TakeStatus::WaitingForMedia
            | TakeStatus::MediaRejected { .. }
            | TakeStatus::ReadyToAnalyse
            | TakeStatus::Queued
            | TakeStatus::Analysing { .. }
            | TakeStatus::AnalysisFailed {
                earlier_report: None,
                ..
            } => None,
            _ => self.report_to_show(take, analyses, status),
        };
        match report {
            Some(report) => self.show_report_page(&report, self.failure_sentence(status, take)),
            None => {
                self.forget_report();
                self.show_state(status, take);
            }
        }
    }

    /// The report with this id, read from the engine once.
    fn cached(&self, id: &ReportId) -> Option<Rc<TakeReport>> {
        let s = &self.state;
        if let Some(report) = s.reports.borrow().get(id) {
            return Some(report.clone());
        }
        let report = Rc::new(s.session.report_by_id(id).ok()?);
        s.reports.borrow_mut().insert(id.clone(), report.clone());
        Some(report)
    }

    /// The report for the page: the one the player chose from the list, else the latest. The
    /// engine is asked for a report only when the app holds none for the latest analysis, and
    /// only the session does that, behind the gate.
    fn report_to_show(
        &self,
        take: &Take,
        analyses: &[Analysis],
        status: &TakeStatus,
    ) -> Option<Rc<TakeReport>> {
        let s = &self.state;
        let records = s.session.report_records(&take.id);
        let chosen = s.viewing.borrow().clone();
        if let Some(id) = chosen {
            if records.iter().any(|r| r.report_id == id) {
                return self.cached(&id);
            }
            *s.viewing.borrow_mut() = None;
        }
        let latest_success = analyses
            .iter()
            .rev()
            .find(|a| a.state == AnalysisState::Succeeded);
        let up_to_date = matches!(status, TakeStatus::AnalysisFailed { .. })
            || matches!(
                (records.last(), latest_success),
                (Some(r), Some(a)) if r.analysis_id == a.id
            );
        if up_to_date {
            return self.cached(&records.last()?.report_id);
        }
        let report = Rc::new(s.session.take_report(&take.id).ok().flatten()?);
        s.reports
            .borrow_mut()
            .insert(report.common.id.clone(), report.clone());
        Some(report)
    }

    /// The reason a new analysis failed, when the status says it did.
    fn failure_sentence(&self, status: &TakeStatus, take: &Take) -> Option<String> {
        let TakeStatus::AnalysisFailed { reason, .. } = status else {
            return None;
        };
        let ctx = ErrorContext {
            file: take.label.as_deref(),
            ..ErrorContext::default()
        };
        Some(reason_sentence(&reason.code, &reason.message, &ctx)).filter(|s| !s.is_empty())
    }

    /// Shows the status in words, with no figure.
    fn show_state(&self, status: &TakeStatus, take: &Take) {
        let s = &self.state;
        self.drop_prompt();
        s.state_page.set_title(&status.words());
        let detail = match status {
            TakeStatus::MediaRejected { sentence, .. } => Some(
                s.session
                    .media_failure(&take.id)
                    .unwrap_or_else(|| sentence.clone()),
            ),
            other => self.failure_sentence(other, take),
        };
        s.state_page.set_description(detail.as_deref());
        match status.fraction() {
            Some(fraction) => {
                s.progress.set_fraction(fraction.clamp(0.0, 1.0));
                s.progress.set_visible(true);
            }
            None => s.progress.set_visible(false),
        }
        s.outer.set_visible_child_name(pages::STATE);
    }

    /// Shows the rating prompt in place of the whole page.
    fn show_prompt(&self) {
        let s = &self.state;
        if s.prompt.borrow().is_none() {
            let prompt = self.build_prompt();
            s.outer.add_named(&prompt, Some(pages::PROMPT));
            *s.prompt.borrow_mut() = Some(prompt);
        }
        s.outer.set_visible_child_name(pages::PROMPT);
    }

    /// The prompt with one button per rating.
    fn build_prompt(&self) -> adw::StatusPage {
        let buttons = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .halign(gtk::Align::Center)
            .css_classes(["linked"])
            .build();
        for (name, rating) in [
            (names::RATE_POOR, Rating::Poor),
            (names::RATE_AVERAGE, Rating::Average),
            (names::RATE_ABOVE_AVERAGE, Rating::AboveAverage),
        ] {
            let button = gtk::Button::builder()
                .name(name)
                .label(rating_text(rating))
                .build();
            let weak = self.weak();
            button.connect_clicked(move |_| {
                if let Some(page) = Self::upgrade(&weak) {
                    page.rate(rating);
                }
            });
            buttons.append(&button);
        }
        adw::StatusPage::builder()
            .name(names::PROMPT)
            .icon_name("starred-symbolic")
            .title(TakeStatus::AwaitingRating.words())
            .child(&buttons)
            .vexpand(true)
            .build()
    }

    /// Once rated the prompt is gone for good, so the rating cannot be given again.
    fn drop_prompt(&self) {
        let s = &self.state;
        let prompt = s.prompt.borrow_mut().take();
        if let Some(prompt) = prompt {
            s.outer.remove(&prompt);
        }
    }

    /// Removes everything derived from a report from the widgets, so a page the gate holds back
    /// carries none of it, not even in a hidden view.
    fn forget_report(&self) {
        let s = &self.state;
        if s.shown.borrow().is_none() && s.key.borrow().is_none() {
            return;
        }
        *s.shown.borrow_mut() = None;
        *s.key.borrow_mut() = None;
        *s.viewing.borrow_mut() = None;
        s.reports.borrow_mut().clear();
        s.canvas.select_note(None);
        s.canvas.set_marks(Vec::new());
        s.marks.set(0);
        s.table.clear();
        self.show_details(None, false);
        self.clear_summary();
        for label in [&s.reference, &s.review, &s.rating] {
            label.set_label("");
        }
        s.rating.set_visible(false);
        for banner in [&s.unreviewed, &s.outcome, &s.failure, &s.earlier] {
            banner.set_revealed(false);
        }
        s.unreviewed.set_title("");
        s.outcome.set_title("");
        s.failure.set_title("");
        s.state_page.set_description(None);
        self.set_occurrences(&[OccurrenceChoice::Latest]);
    }

    /// Shows the report page and renders `report` unless it is already rendered.
    fn show_report_page(&self, report: &Rc<TakeReport>, failure: Option<String>) {
        let s = &self.state;
        self.drop_prompt();
        s.outer.set_visible_child_name(pages::REPORT);
        s.failure.set_title(failure.as_deref().unwrap_or(""));
        s.failure.set_revealed(failure.is_some());
        s.earlier.set_revealed(s.viewing.borrow().is_some());

        let records = s.session.report_records(&s.take);
        let key = RenderKey {
            report: report.common.id.clone(),
            records: records.len(),
            viewing: s.viewing.borrow().clone(),
        };
        if s.key.borrow().as_ref() == Some(&key) {
            return;
        }
        *s.key.borrow_mut() = Some(key);
        *s.shown.borrow_mut() = Some(report.clone());
        self.render(report, &records);
    }

    /// Fills every view of the page from `report`.
    fn render(&self, report: &TakeReport, records: &[ReportRecord]) {
        let s = &self.state;
        let common = &report.common;
        s.reference.set_label(
            &tr("Reference: {name} (version {version})")
                .replace("{name}", &common.reference.name)
                .replace("{version}", &common.reference.version.to_string()),
        );
        s.review.set_label(
            &tr("Review status at report time: {status}")
                .replace("{status}", &review_status_text(common.score_review_status)),
        );
        match &report.rating {
            Some(rating) => {
                s.rating.set_label(
                    &tr("Your rating: {rating}").replace("{rating}", &rating_text(rating.value)),
                );
                s.rating.set_visible(true);
            }
            None => s.rating.set_visible(false),
        }
        match &common.unreviewed_notice {
            Some(notice) => {
                s.unreviewed.set_title(&unreviewed_notice_words(notice));
                s.unreviewed.set_revealed(true);
            }
            None => s.unreviewed.set_revealed(false),
        }
        match (&report.outcome, &report.outcome_reason) {
            (Outcome::Analysed, _) => s.outcome.set_revealed(false),
            (outcome, reason) => {
                let sentence = reason
                    .as_ref()
                    .map(|r| reason_sentence(&r.code, &r.message, &ErrorContext::default()))
                    .unwrap_or_default();
                s.outcome.set_title(
                    &tr("{status}: {reason}")
                        .replace("{status}", &outcome_words(*outcome))
                        .replace("{reason}", &sentence),
                );
                s.outcome.set_revealed(true);
            }
        }

        if !s.notation_set.get()
            && let Ok(notation) = s.session.notation(&s.score)
        {
            s.canvas.set_notation(Some((*notation).clone()));
            s.notation_set.set(true);
        }
        s.table.set_report(report);
        self.set_occurrences(&occurrence_options(report));
        self.apply_marks();
        self.rebuild_summary(report, records);

        let selected = s.selected.borrow().clone();
        self.show_details(selected.as_deref(), false);
    }

    /// Offers `options` in the switcher, keeping the current choice when it is still among them.
    fn set_occurrences(&self, options: &[OccurrenceChoice]) {
        let s = &self.state;
        let current = if options.contains(&s.choice.get()) {
            s.choice.get()
        } else {
            OccurrenceChoice::Latest
        };
        s.choice.set(current);
        *s.choices.borrow_mut() = options.to_vec();
        let labels: Vec<String> = options.iter().map(|c| occurrence_label(*c)).collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        s.updating.set(true);
        s.occurrence.set_model(Some(&gtk::StringList::new(&labels)));
        let index = options.iter().position(|c| *c == current).unwrap_or(0);
        s.occurrence.set_selected(index as u32);
        s.updating.set(false);
        s.occurrence_row.set_visible(options.len() > 1);
    }

    /// Gives the canvas the marks of the shown report for the chosen occurrence.
    fn apply_marks(&self) {
        let s = &self.state;
        let shown = s.shown.borrow().clone();
        let (Some(report), Ok(notation)) = (shown, s.session.notation(&s.score)) else {
            return;
        };
        let list = marks(&report, &notation, s.choice.get());
        s.marks.set(list.len());
        s.canvas.set_marks(list);
    }

    /// Fills the details panel for `note_id`, and announces the same text when asked. With no
    /// report on show the panel stays empty and nothing is announced.
    fn show_details(&self, note_id: Option<&str>, announce: bool) {
        let s = &self.state;
        *s.selected.borrow_mut() = note_id.map(str::to_owned);
        let shown = s.shown.borrow().clone();
        let rows = match (note_id, shown) {
            (Some(id), Some(report)) => note_detail_rows(&report, id),
            _ => Vec::new(),
        };
        s.details.remove_all();
        s.details_scroller.set_visible(!rows.is_empty());
        s.details_hint.set_visible(rows.is_empty());
        for r in &rows {
            let row = value_row(&r.label, &r.value);
            if r.value.is_empty() {
                row.add_css_class("heading");
            }
            s.details.append(&row);
        }
        let text = details_text(&rows);
        *s.rows.borrow_mut() = rows;
        if announce && !text.is_empty() {
            self.announce(&text);
        }
    }

    /// Announces `text` to screen readers from the widget the player is working in.
    fn announce(&self, text: &str) {
        let s = &self.state;
        s.announcements.borrow_mut().push(text.to_string());
        let priority = gtk::AccessibleAnnouncementPriority::Medium;
        if s.table.widget().is_mapped() {
            s.table.column_view().announce(text, priority);
        } else {
            s.canvas.announce(text, priority);
        }
    }

    /// Removes the Summary view's groups.
    fn clear_summary(&self) {
        let s = &self.state;
        for group in s.summary_groups.borrow_mut().drain(..) {
            s.summary.remove(&group);
        }
        s.sections.borrow_mut().clear();
    }

    /// Builds the Summary view: the report's sections, the comparison with the previous report
    /// and the list of earlier reports.
    fn rebuild_summary(&self, report: &TakeReport, records: &[ReportRecord]) {
        let s = &self.state;
        self.clear_summary();
        let mut sections = report_sections(report);
        let mut cards = None;

        if let [.., previous, latest] = records
            && let (Some(old), Some(new)) = (
                self.cached(&previous.report_id),
                self.cached(&latest.report_id),
            )
        {
            let comparison = compare(previous, &old, latest, &new);
            sections.insert(
                1,
                SummarySection {
                    title: tr("Compared with the previous report"),
                    rows: vec![row(comparison_line(&comparison), "")],
                    kind: SectionKind::Comparison,
                    targets: Vec::new(),
                },
            );
            cards = Some((
                report_card(&tr("Previous report"), previous, &old),
                report_card(&tr("Latest report"), latest, &new),
            ));
        }
        if let Some((_, earlier)) = records.split_last() {
            let mut rows = Vec::new();
            let mut targets = Vec::new();
            for (n, record) in earlier.iter().enumerate() {
                if let Some(old) = self.cached(&record.report_id) {
                    rows.push(row(
                        tr("Report {n}").replace("{n}", &(n + 1).to_string()),
                        version_line(&old, &record.versions),
                    ));
                    targets.push(record.report_id.clone());
                }
            }
            if !rows.is_empty() {
                sections.push(SummarySection {
                    title: tr("Previous reports"),
                    rows,
                    kind: SectionKind::History,
                    targets,
                });
            }
        }

        let mut groups = Vec::new();
        for section in &sections {
            let group = adw::PreferencesGroup::builder()
                .title(&section.title)
                .build();
            match section.kind {
                SectionKind::Plain => {
                    for (title, value) in &section.rows {
                        group.add(&value_row(title, value));
                    }
                }
                SectionKind::Comparison => {
                    for (line, _) in &section.rows {
                        group.add(&value_row(line, ""));
                    }
                    if let Some((previous, latest)) = cards.take() {
                        let flow = gtk::FlowBox::builder()
                            .selection_mode(gtk::SelectionMode::None)
                            .homogeneous(true)
                            .min_children_per_line(1)
                            .max_children_per_line(2)
                            .column_spacing(12)
                            .row_spacing(12)
                            .margin_top(12)
                            .build();
                        flow.append(&previous);
                        flow.append(&latest);
                        group.add(&flow);
                    }
                }
                SectionKind::History => {
                    for ((title, line), target) in section.rows.iter().zip(&section.targets) {
                        let row = adw::ActionRow::builder()
                            .title(title)
                            .subtitle(line)
                            .use_markup(false)
                            .activatable(true)
                            .build();
                        row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
                        let weak = self.weak();
                        let target = target.clone();
                        row.connect_activated(move |_| {
                            if let Some(page) = Self::upgrade(&weak) {
                                page.show_earlier_report(&target);
                            }
                        });
                        group.add(&row);
                    }
                }
            }
            s.summary.add(&group);
            groups.push(group);
        }
        *s.summary_groups.borrow_mut() = groups;
        *s.sections.borrow_mut() = sections;
    }
}

/// A caption label for the facts above the report.
fn header_label() -> gtk::Label {
    gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .css_classes(["caption"])
        .build()
}

/// The labelled drop-down row for choosing an occurrence, hidden until it is needed.
fn occurrence_switcher() -> (gtk::Box, gtk::DropDown) {
    let drop_down = gtk::DropDown::builder()
        .name(names::OCCURRENCE)
        .model(&gtk::StringList::new(&[]))
        .valign(gtk::Align::Center)
        .build();
    drop_down.update_property(&[gtk::accessible::Property::Label(&tr("Occurrence"))]);
    let label = gtk::Label::builder()
        .label(tr("Show"))
        .mnemonic_widget(&drop_down)
        .build();
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(12)
        .margin_start(12)
        .margin_end(12)
        .margin_top(6)
        .margin_bottom(6)
        .visible(false)
        .build();
    row.append(&label);
    row.append(&drop_down);
    (row, drop_down)
}
