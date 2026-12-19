//! The page of one take: its state while it is analysed, the rating prompt under ear training,
//! and its report as one view: the notation with a side panel of tiles and note details. Every
//! figure comes from a `TakeReport`, and the ear-training gate is asked before any report is
//! fetched or any figure is drawn.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use gtk4 as gtk;
use gtk4::prelude::*;
use hindsight_core::{
    Analysis, AnalysisState, Outcome, Rating, ReportId, ReportNote, ReviewStatus, ScoreId, Take,
    TakeId, TakeReport,
};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::session::{ReportRecord, Session};
use crate::ui::glance_panel::{
    AboutComparison, AboutData, GlancePanel, Playing, PreviousReport, ReportCard, SlotStack,
    SmallPrint, about_dialog, comparison_line, version_line, wrap_box,
};
use crate::ui::overview;
use crate::ui::score_canvas::{CANVAS_INSET, ScoreCanvas};
use hindsight_app::present::compare::compare;
use hindsight_app::present::errors::{
    ErrorContext, error_sentence, reason_sentence, unreviewed_notice_words,
};
use hindsight_app::present::gate::{Visibility, gate};
use hindsight_app::present::glance::{Glance, glance};
use hindsight_app::present::marks::{OccurrenceChoice, marks};
use hindsight_app::present::symbols::{self, Cell as FigureCell, CentsRange, OnsetRange};
use hindsight_app::present::take_status::{TakeStatus, take_status};

/// Widget names, so tests can find widgets by name.
pub mod names {
    pub const PAGE: &str = "take-page";
    pub const CONTENT: &str = "take-content";
    pub const SPLIT: &str = "take-split";
    pub const PANEL_TOGGLE: &str = "take-panel-toggle";
    pub const HEADER_TITLE: &str = "take-title";
    pub const DETAILS_LINE: &str = "take-details-line";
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
}

/// The action `Ctrl+R` and the header button run, in the `take` group of the page.
const ANALYSE_AGAIN_ACTION: &str = "take.analyse-again";
/// The action `F9` and the header toggle run: shows or hides the side panel.
const TOGGLE_PANEL_ACTION: &str = "take.toggle-panel";
/// Narrower than this the side panel starts hidden and opens over the notation.
const PANEL_OVERLAYS_BELOW: &str = "max-width: 720sp";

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

/// One labelled figure of the note details panel. A row without a cell heads the rows below it.
#[derive(Clone, Debug, PartialEq)]
pub struct DetailRow {
    pub label: String,
    pub cell: Option<FigureCell>,
}

impl DetailRow {
    /// A row with `label` and `cell`.
    fn new(label: String, cell: FigureCell) -> DetailRow {
        DetailRow {
            label,
            cell: Some(cell),
        }
    }

    /// A heading row.
    fn heading(label: String) -> DetailRow {
        DetailRow { label, cell: None }
    }
}

/// Which pass and attempt a note was played in.
pub fn occurrence_text(note: &ReportNote) -> String {
    tr("Pass {pass} · Attempt {attempt}")
        .replace("{pass}", &note.pass.to_string())
        .replace("{attempt}", &note.attempt.to_string())
}

/// The most playings, played plus missed, any one note of `report` has, at least 1. The details
/// are built with this many slots; a note shows as many as it has playings.
pub fn playing_slots(report: &TakeReport) -> usize {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for id in report
        .notes
        .iter()
        .map(|n| n.note_id.as_str())
        .chain(report.missed.iter().map(|m| m.note_id.as_str()))
    {
        *count.entry(id).or_default() += 1;
    }
    count.values().copied().max().unwrap_or(1).max(1)
}

/// Whether the report has more than one pass or attempt, counting the missed notes' passes.
fn has_several_passes(report: &TakeReport) -> bool {
    let passes = report
        .notes
        .iter()
        .map(|n| n.pass)
        .chain(report.missed.iter().map(|m| m.pass));
    let first = report.notes.first().map(|n| (n.pass, n.attempt));
    passes.clone().any(|p| Some(p) != first.map(|f| f.0))
        || report
            .notes
            .iter()
            .any(|n| Some(n.attempt) != first.map(|f| f.1))
}

/// The label of the cents row.
fn cents_label() -> String {
    tr("Deviation (cents)")
}

/// The label of the onset row.
fn onset_label() -> String {
    tr("Onset")
}

/// The label of the status row.
fn status_label() -> String {
    tr("Status")
}

/// The pitch deviation as the details show it.
pub fn cents_cell(note: &ReportNote, range: CentsRange) -> FigureCell {
    symbols::cents_cell(note.deviation_cents, range)
}

/// The onset deviation as the details show it: a scale, with the milliseconds in its words when
/// `milliseconds` is on, or a dash where the engine gave none.
pub fn onset_cell(note: &ReportNote, range: OnsetRange, milliseconds: bool) -> FigureCell {
    symbols::onset_cell(
        note.onset_deviation_beats,
        range,
        note.onset_deviation_ms.filter(|_| milliseconds),
    )
}

/// How the details are shown: the two scale ranges and whether the onset words carry
/// milliseconds. All three are the player's settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DetailStyle {
    pub cents: CentsRange,
    pub onset: OnsetRange,
    pub milliseconds: bool,
}

impl DetailStyle {
    /// The session's settings.
    pub fn of(session: &Session) -> DetailStyle {
        DetailStyle {
            cents: session.cents_range(),
            onset: session.onset_range(),
            milliseconds: session.show_milliseconds(),
        }
    }
}

/// The rows of the details panel for `note_id`: every occurrence with its cents, onset and
/// status. Empty when the report knows no such note.
pub fn note_detail_rows(report: &TakeReport, note_id: &str, style: DetailStyle) -> Vec<DetailRow> {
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
    // A take with several passes or attempts names the pass on every note, so a note played
    // once does not look like one without a pass.
    let several = played.len() + missed.len() > 1 || has_several_passes(report);
    for n in &played {
        if several {
            rows.push(DetailRow::heading(occurrence_text(n)));
        }
        rows.push(DetailRow::new(cents_label(), cents_cell(n, style.cents)));
        rows.push(DetailRow::new(
            onset_label(),
            onset_cell(n, style.onset, style.milliseconds),
        ));
        rows.push(DetailRow::new(
            status_label(),
            symbols::status_cell(n.status),
        ));
    }
    for m in &missed {
        if several {
            rows.push(DetailRow::heading(
                tr("Pass {pass}").replace("{pass}", &m.pass.to_string()),
            ));
        }
        rows.push(DetailRow::new(status_label(), symbols::missed_cell()));
    }
    rows
}

/// The slots' content for `rows`: one playing per heading, or all rows as one playing when the
/// note was played once. A playing with one row is a missed note, which has only a status.
fn playings(rows: &[DetailRow]) -> Vec<Playing> {
    let mut out: Vec<Playing> = Vec::new();
    let mut group: Vec<&FigureCell> = Vec::new();
    let mut heading = String::new();
    for row in rows {
        match &row.cell {
            None => {
                push_playing(&mut out, std::mem::take(&mut heading), &mut group);
                heading = row.label.clone();
            }
            Some(cell) => group.push(cell),
        }
    }
    push_playing(&mut out, heading, &mut group);
    out
}

/// Ends the playing of `heading` and `group`, if it has anything. The cells fill the rows from the
/// end, so a lone status lands in the status row.
fn push_playing(out: &mut Vec<Playing>, heading: String, group: &mut Vec<&FigureCell>) {
    if group.is_empty() && heading.is_empty() {
        return;
    }
    let mut cells: [Option<FigureCell>; 3] = [None, None, None];
    let offset = 3 - group.len().min(3);
    for (i, cell) in group.drain(..).take(3).enumerate() {
        cells[offset + i] = Some(cell.clone());
    }
    out.push(Playing { heading, cells });
}

/// The text of the details panel, which is also what is announced. It is made of the labels and
/// the words of the cells, never of the symbols.
pub fn details_text(rows: &[DetailRow]) -> String {
    rows.iter()
        .map(|r| match &r.cell {
            None => r.label.clone(),
            Some(cell) => format!("{}: {}", r.label, cell.spoken()),
        })
        .collect::<Vec<_>>()
        .join(". ")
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
    title: adw::WindowTitle,
    toasts: adw::ToastOverlay,
    analyse_again: gtk::Button,
    analyse_action: gio::SimpleAction,
    panel_toggle: gtk::ToggleButton,
    outer: gtk::Stack,

    state_page: adw::StatusPage,
    progress: gtk::ProgressBar,
    prompt: RefCell<Option<adw::StatusPage>>,

    unreviewed: adw::Banner,
    failure: adw::Banner,
    earlier: adw::Banner,
    split: adw::OverlaySplitView,
    panel: GlancePanel,

    outcome: adw::Banner,
    occurrence_row: gtk::Box,
    occurrence: gtk::DropDown,
    canvas: ScoreCanvas,
    details_line: gtk::Box,
    /// The slots of the panel and of the one-line version, built once per shown report.
    slots: RefCell<Option<(SlotStack, SlotStack)>>,
    /// The settings the shown details were last drawn for.
    style: Cell<Option<DetailStyle>>,

    reports: RefCell<HashMap<ReportId, Rc<TakeReport>>>,
    shown: RefCell<Option<Rc<TakeReport>>>,
    glance: RefCell<Glance>,
    about: RefCell<AboutData>,
    viewing: RefCell<Option<ReportId>>,
    key: RefCell<Option<RenderKey>>,
    notation_set: Cell<bool>,
    choice: Cell<OccurrenceChoice>,
    choices: RefCell<Vec<OccurrenceChoice>>,
    updating: Cell<bool>,
    selected: RefCell<Option<String>>,
    rows: RefCell<Vec<DetailRow>>,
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

        let analyse_again = gtk::Button::builder()
            .name(names::ANALYSE_AGAIN)
            .label(tr("Analyse Again"))
            .tooltip_text(tr("Analyse Again"))
            .can_shrink(true)
            .action_name(ANALYSE_AGAIN_ACTION)
            .build();
        let panel_toggle = gtk::ToggleButton::builder()
            .name(names::PANEL_TOGGLE)
            .icon_name("sidebar-show-symbolic")
            .tooltip_text(tr("Show or Hide the Side Panel"))
            .visible(false)
            .build();
        panel_toggle.update_property(&[gtk::accessible::Property::Label(&tr(
            "Show or Hide the Side Panel",
        ))]);
        let title = adw::WindowTitle::builder()
            .name(names::HEADER_TITLE)
            .build();
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&title));
        header.pack_start(&panel_toggle);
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
        let panel = GlancePanel::new();
        let canvas_scroller = gtk::ScrolledWindow::builder()
            .child(&canvas)
            .vexpand(true)
            .min_content_height(CANVAS_MIN_HEIGHT)
            .build();
        // With the panel hidden, a selected note's details take one line under the notation.
        let details_line = wrap_box(18, 4);
        details_line.set_widget_name(names::DETAILS_LINE);
        details_line.set_halign(gtk::Align::Start);
        details_line.set_accessible_role(gtk::AccessibleRole::Group);
        details_line.set_margin_start(12);
        details_line.set_margin_end(12);
        details_line.set_margin_top(8);
        details_line.set_margin_bottom(8);
        details_line.set_visible(false);

        let unreviewed = adw::Banner::builder()
            .name(names::UNREVIEWED_BANNER)
            .build();
        let failure = adw::Banner::builder().name(names::FAILURE_BANNER).build();
        let earlier = adw::Banner::builder()
            .name(names::EARLIER_BANNER)
            .button_label(tr("Show Latest Report"))
            .build();
        earlier.set_title(&tr("This is an earlier report of this take."));
        let notation = gtk::Box::new(gtk::Orientation::Vertical, 0);
        for part in [
            unreviewed.upcast_ref::<gtk::Widget>(),
            failure.upcast_ref(),
            earlier.upcast_ref(),
            outcome.upcast_ref(),
            occurrence_row.upcast_ref(),
            canvas_scroller.upcast_ref(),
            details_line.upcast_ref(),
        ] {
            notation.append(part);
        }

        let split = adw::OverlaySplitView::builder()
            .name(names::SPLIT)
            .sidebar_position(gtk::PackType::Start)
            .sidebar(panel.widget())
            .content(&notation)
            .build();
        // A bin, because the page is created after the window and a window breakpoint cannot
        // name a widget that does not exist yet.
        let bin = adw::BreakpointBin::builder()
            .width_request(280)
            .height_request(200)
            .child(&split)
            .build();
        let breakpoint = adw::Breakpoint::new(
            adw::BreakpointCondition::parse(PANEL_OVERLAYS_BELOW)
                .expect("valid breakpoint condition"),
        );
        breakpoint.add_setter(&split, "collapsed", Some(&true.to_value()));
        breakpoint.add_setter(&split, "show-sidebar", Some(&false.to_value()));
        bin.add_breakpoint(breakpoint);
        split
            .bind_property("show-sidebar", &panel_toggle, "active")
            .bidirectional()
            .sync_create()
            .build();

        let outer = gtk::Stack::builder()
            .name(names::CONTENT)
            .vexpand(true)
            .build();
        outer.add_named(&state_page, Some(pages::STATE));
        outer.add_named(&bin, Some(pages::REPORT));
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
        let toggle_action = gio::SimpleAction::new("toggle-panel", None);
        let group = gio::SimpleActionGroup::new();
        group.add_action(&analyse_action);
        group.add_action(&toggle_action);
        page.insert_action_group("take", Some(&group));
        let shortcuts = gtk::ShortcutController::new();
        shortcuts.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<Control>r"),
            Some(gtk::NamedAction::new(ANALYSE_AGAIN_ACTION)),
        ));
        shortcuts.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("F9"),
            Some(gtk::NamedAction::new(TOGGLE_PANEL_ACTION)),
        ));
        // Focus may still sit on the row of the score page below, so the keys must not need it.
        shortcuts.set_scope(gtk::ShortcutScope::Global);
        page.add_controller(shortcuts);
        let toggled = split.clone();
        toggle_action.connect_activate(move |_, _| {
            toggled.set_show_sidebar(!toggled.shows_sidebar());
        });

        let state = Rc::new(State {
            session,
            score,
            take,
            page,
            title,
            toasts,
            analyse_again,
            analyse_action,
            panel_toggle,
            outer,
            state_page,
            progress,
            prompt: RefCell::new(None),
            unreviewed,
            failure,
            earlier,
            split,
            panel,
            outcome,
            occurrence_row,
            occurrence,
            canvas,
            details_line,
            slots: RefCell::new(None),
            style: Cell::new(None),
            reports: RefCell::new(HashMap::new()),
            shown: RefCell::new(None),
            glance: RefCell::new(Glance::default()),
            about: RefCell::new(AboutData::default()),
            viewing: RefCell::new(None),
            key: RefCell::new(None),
            notation_set: Cell::new(false),
            choice: Cell::new(OccurrenceChoice::Latest),
            choices: RefCell::new(vec![OccurrenceChoice::Latest]),
            updating: Cell::new(false),
            selected: RefCell::new(None),
            rows: RefCell::new(Vec::new()),
            announcements: RefCell::new(Vec::new()),
            marks: Cell::new(0),
        });
        let page = TakePage { state };
        page.connect_signals();
        page.refresh();
        page
    }

    /// Keeps the canvas, the details and the header in step, and wires the buttons.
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
        let about = on(TakePage::show_about);
        s.panel.connect_about(move || about());
        let chrome = on(TakePage::update_chrome);
        s.split.connect_show_sidebar_notify(move |_| chrome());

        let weak = self.weak();
        s.canvas.connect_note_selected(move |_, id| {
            if let Some(page) = Self::upgrade(&weak) {
                page.show_details(Some(id), true);
            }
        });
        let weak = self.weak();
        s.canvas.connect_selection_cleared(move |_| {
            if let Some(page) = Self::upgrade(&weak) {
                page.show_details(None, false);
            }
        });
        let weak = self.weak();
        s.canvas.connect_details_requested(move |_| {
            if let Some(page) = Self::upgrade(&weak) {
                page.focus_details();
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

    /// Shows the panel when it is hidden and moves focus to the note details.
    fn focus_details(&self) {
        let s = &self.state;
        s.split.set_show_sidebar(true);
        let weak = self.weak();
        let focus = move || {
            if let Some(page) = Self::upgrade(&weak)
                && let Some((panel, _)) = &*page.state.slots.borrow()
            {
                panel.widget().grab_focus();
            }
        };
        focus();
        glib::idle_add_local_once(focus);
    }

    /// The header's concert pitch and the one-line details, which stand in for the panel while it
    /// is hidden, and the panel toggle, which is useful only beside a report.
    fn update_chrome(&self) {
        let s = &self.state;
        let hidden = !s.split.shows_sidebar();
        let reporting = self.content() == Content::Report;
        s.panel_toggle.set_visible(reporting);
        let pitch = s
            .glance
            .borrow()
            .pitch
            .as_ref()
            .map(|p| p.headline.clone())
            .filter(|_| hidden && reporting);
        s.title.set_subtitle(pitch.as_deref().unwrap_or(""));
        let line = details_text(&s.rows.borrow());
        s.details_line
            .update_property(&[gtk::accessible::Property::Label(&line)]);
        s.details_line
            .set_visible(hidden && reporting && !line.is_empty());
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

    /// The canvas that shows the notation and the marks.
    pub fn canvas(&self) -> &ScoreCanvas {
        &self.state.canvas
    }

    /// The split view of the side panel and the notation.
    pub fn split_view(&self) -> &adw::OverlaySplitView {
        &self.state.split
    }

    /// The side panel: the tiles, the small print and the note details.
    pub fn panel(&self) -> &GlancePanel {
        &self.state.panel
    }

    /// The header toggle that shows and hides the side panel.
    pub fn panel_toggle(&self) -> &gtk::ToggleButton {
        &self.state.panel_toggle
    }

    /// The header's title; its subtitle is the concert pitch while the panel is hidden.
    pub fn header_title(&self) -> &adw::WindowTitle {
        &self.state.title
    }

    /// The one line of note details under the notation, shown while the panel is hidden.
    pub fn details_line(&self) -> &gtk::Box {
        &self.state.details_line
    }

    /// What the tiles show for the report on show; empty while the gate holds the take back.
    pub fn glance(&self) -> Glance {
        self.state.glance.borrow().clone()
    }

    /// What the About this analysis dialog shows.
    pub fn about_data(&self) -> AboutData {
        self.state.about.borrow().clone()
    }

    /// Opens the About this analysis dialog.
    pub fn show_about(&self) {
        let s = &self.state;
        let weak = self.weak();
        let dialog = about_dialog(&s.about.borrow(), move |id| {
            if let Some(page) = Self::upgrade(&weak) {
                page.show_earlier_report(id);
            }
        });
        dialog.present(Some(&s.page));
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

    /// Selects a note in the canvas and the details, as the player does.
    pub fn select_note(&self, note_id: &str) {
        self.state.canvas.select_note(Some(note_id));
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
            .engine()
            .and_then(|engine| engine.set_rating(&s.take, rating.as_str()))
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
        let Ok(engine) = s.session.engine() else {
            return;
        };
        let settings = s.session.settings();
        let Ok(take) = engine.take(&s.take) else {
            return;
        };
        let analyses = engine.analyses(&s.take).unwrap_or_default();
        let records = s.session.report_records(&s.take);
        let earlier = s.session.earlier_report(&s.take);
        let status = take_status(&take, analyses.last(), &settings, earlier.as_ref());

        let label = take.label.clone().unwrap_or_else(|| tr("Take"));
        s.page.set_title(&label);
        s.title.set_title(&label);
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
        self.update_chrome();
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
        self.drop_slots();
        s.canvas.select_note(None);
        s.canvas.set_marks(Vec::new());
        s.marks.set(0);
        self.show_details(None, false);
        *s.glance.borrow_mut() = Glance::default();
        *s.about.borrow_mut() = AboutData::default();
        s.panel.update(&Glance::default(), &SmallPrint::default());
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
            // Only the way the figures are drawn may have changed: fill the slots again.
            if s.style.get() != Some(DetailStyle::of(&s.session)) {
                let selected = s.selected.borrow().clone();
                self.show_details(selected.as_deref(), false);
            }
            return;
        }
        *s.key.borrow_mut() = Some(key);
        *s.shown.borrow_mut() = Some(report.clone());
        self.render(report, &records);
    }

    /// Fills the panel, the banners and the canvas from `report`.
    fn render(&self, report: &TakeReport, records: &[ReportRecord]) {
        let s = &self.state;
        let common = &report.common;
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
        self.set_occurrences(&occurrence_options(report));
        self.apply_marks();
        self.rebuild_panel(report, records);
        self.build_slots(report);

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

    /// Builds the slots of the details for `report`, once: their count is the most playings any
    /// note has; a note shows as many as it has playings.
    fn build_slots(&self, report: &TakeReport) {
        let s = &self.state;
        let slots = playing_slots(report);
        let labels = [cents_label(), onset_label(), status_label()];
        let panel = SlotStack::new_panel(slots, &labels);
        panel.widget().set_widget_name(names::DETAILS);
        panel
            .widget()
            .update_property(&[gtk::accessible::Property::Label(&tr("Note details"))]);
        let line = SlotStack::new_line(&s.details_line, slots, &labels);
        panel.fill(&[]);
        line.fill(&[]);
        s.panel.set_details(Some(&panel));
        *s.slots.borrow_mut() = Some((panel, line));
        s.style.set(None);
    }

    /// Removes the slots, so a take the gate holds back has no part of the details.
    fn drop_slots(&self) {
        let s = &self.state;
        s.panel.set_details(None);
        while let Some(child) = s.details_line.first_child() {
            s.details_line.remove(&child);
        }
        *s.slots.borrow_mut() = None;
        s.style.set(None);
    }

    /// Fills the details for `note_id`, and announces the same text when asked. With no report on
    /// show the details stay empty and nothing is announced.
    fn show_details(&self, note_id: Option<&str>, announce: bool) {
        let s = &self.state;
        *s.selected.borrow_mut() = note_id.map(str::to_owned);
        let shown = s.shown.borrow().clone();
        let style = DetailStyle::of(&s.session);
        let rows = match (note_id, shown) {
            (Some(id), Some(report)) => note_detail_rows(&report, id, style),
            _ => Vec::new(),
        };
        if let Some((panel, line)) = &*s.slots.borrow() {
            let playings = playings(&rows);
            panel.fill(&playings);
            line.fill(&playings);
            s.style.set(Some(style));
        }
        let text = details_text(&rows);
        *s.rows.borrow_mut() = rows;
        self.update_chrome();
        if announce && !text.is_empty() {
            self.announce(&text);
        }
    }

    /// Announces `text` to screen readers from the canvas, where the player is working.
    fn announce(&self, text: &str) {
        let s = &self.state;
        s.announcements.borrow_mut().push(text.to_string());
        s.canvas
            .announce(text, gtk::AccessibleAnnouncementPriority::Medium);
    }

    /// Fills the tiles, the small print and the data of the About dialog from `report`.
    fn rebuild_panel(&self, report: &TakeReport, records: &[ReportRecord]) {
        let s = &self.state;
        let common = &report.common;
        let mut small = SmallPrint {
            rating: report
                .rating
                .as_ref()
                .map(|r| tr("Your rating: {rating}").replace("{rating}", &rating_text(r.value))),
            ..SmallPrint::default()
        };
        let tiles = glance(report, Visibility::Shown);
        let mut about = AboutData {
            reference: tr("Reference: {name} (version {version})")
                .replace("{name}", &common.reference.name)
                .replace("{version}", &common.reference.version.to_string()),
            review: tr("Review status at report time: {status}")
                .replace("{status}", &review_status_text(common.score_review_status)),
            left_out: tiles.left_out.clone(),
            versions: records
                .iter()
                .find(|r| r.report_id == common.id)
                .or(records.last())
                .map(|r| version_line(report, &r.versions))
                .unwrap_or_default(),
            ..AboutData::default()
        };

        if let [.., previous, latest] = records
            && let (Some(old), Some(new)) = (
                self.cached(&previous.report_id),
                self.cached(&latest.report_id),
            )
        {
            let comparison = comparison_line(&compare(previous, &old, latest, &new));
            small.comparison = Some(comparison.clone());
            about.comparison = Some(AboutComparison {
                line: comparison,
                previous: ReportCard::new(tr("Previous report"), previous, &old),
                latest: ReportCard::new(tr("Latest report"), latest, &new),
            });
        }
        if let Some((_, earlier)) = records.split_last() {
            for (n, record) in earlier.iter().enumerate() {
                if let Some(old) = self.cached(&record.report_id) {
                    about.previous.push(PreviousReport {
                        title: tr("Report {n}").replace("{n}", &(n + 1).to_string()),
                        line: version_line(&old, &record.versions),
                        id: record.report_id.clone(),
                    });
                }
            }
        }

        s.panel.update(&tiles, &small);
        *s.glance.borrow_mut() = tiles;
        *s.about.borrow_mut() = about;
    }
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
