//! The page of the loaded score: a header with its title, review status, **Open Score…** and the
//! main menu, and an `AdwViewStack` with the Score, Takes and Overview pages.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gtk4 as gtk;
use hindsight_core::{
    ConsistencyIssue, Measure, ReportId, ReviewStatus, Score, ScoreId, ScoreSummary,
    SelectionReason, Settings, Take, TakeId,
};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{ntr, tr};
use crate::ui::dialogs;
use crate::ui::overview::Overview;
use crate::ui::recording_bar::RecordingView;
use crate::ui::score_canvas::{CANVAS_INSET, ScoreCanvas, scroll_within};
use crate::ui::score_words::{provenance_words, review_status_words};
use crate::ui::window::open_button;
use hindsight_app::present::errors::{ErrorContext, reason_sentence};
use hindsight_app::present::format;
use hindsight_app::present::gate::{Visibility, gate};
use hindsight_app::present::recording::RecordingPhase;
use hindsight_app::present::take_status::{TakeStatus, take_status};
use hindsight_app::session::{Session, takes_refusal};

/// Narrower than this the view switcher moves from the header to the bottom bar.
const SWITCHER_BAR_BELOW: &str = "max-width: 480sp";

/// Narrower than this the score facts overlay the notation instead of sitting beside it.
const FACTS_OVERLAY_BELOW: &str = "max-width: 720sp";

/// Widget names, so tests can find widgets by name.
pub mod names {
    pub const PAGE: &str = "score-page";
    pub const VIEW_STACK: &str = "score-view-stack";
    pub const VIEW_SWITCHER: &str = "score-view-switcher";
    pub const SWITCHER_BAR: &str = "score-switcher-bar";
    pub const HEADER_TITLE: &str = "score-title";
    pub const HEADER_BADGE: &str = "score-status-badge";
    pub const ADD_TAKES: &str = "add-takes";
    pub const OPEN_BUTTON: &str = "score-open-score";
    pub const FULL_SCREEN_BUTTON: &str = "score-full-screen";
    pub const RECORD_BUTTON: &str = "score-record";
    pub const CONSISTENCY_BANNER: &str = "consistency-banner";
    pub const ISSUE_LIST: &str = "consistency-issues";
    pub const ORIGIN_ROW: &str = "origin-row";
    pub const REVIEW_ROW: &str = "review-row";
    pub const PROOFREAD: &str = "mark-proofread";
    pub const STRUCTURE_ROW: &str = "written-structure-row";
    pub const ORDER_ROW: &str = "playing-order-row";
    pub const CANVAS: &str = "score-canvas";
    pub const SPLIT: &str = "score-split";
    pub const FACTS_TOGGLE: &str = "score-facts-toggle";
    pub const TAKE_LIST: &str = "take-list";
    pub const CONTENT: &str = "score-content";
}

/// Names of the pages of the view stack.
pub mod views {
    pub const SCORE: &str = "score";
    pub const TAKES: &str = "takes";
    pub const OVERVIEW: &str = "overview";
}

/// Page names of the stack that holds the views or the recording page.
mod content_pages {
    pub const VIEWS: &str = "views";
    pub const RECORDING: &str = "recording";
}

/// Page names of the Takes page's stack.
mod takes_pages {
    pub const EMPTY: &str = "empty";
    pub const LIST: &str = "list";
}

/// The colour class of a review status badge.
fn status_css(status: ReviewStatus) -> &'static str {
    match status {
        ReviewStatus::Unreviewed => "warning",
        ReviewStatus::Agent | ReviewStatus::Human => "success",
    }
}

/// `first–last`, or just `first` when both are the same.
fn en_dash_range(first: &str, last: &str) -> String {
    if first == last {
        first.to_string()
    } else {
        format!("{first}–{last}")
    }
}

/// The printed number of the measure at `index`, or its 1-based position when the score has none.
fn measure_number(measures: &[Measure], index: usize) -> String {
    measures
        .get(index)
        .map_or_else(|| (index + 1).to_string(), |m| m.number.clone())
}

/// Runs of consecutive written measures, in the order they are played, and whether that is the
/// written order. `None` without measures or an unfolded order.
fn playing_runs(score: &Score) -> Option<(String, bool)> {
    let measures = score.measures.as_deref()?;
    let order = &score.unfolded.as_ref()?.measure_order;
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for occurrence in order {
        let index = occurrence.measure_index;
        match runs.last_mut() {
            Some((_, last)) if *last + 1 == index => *last = index,
            _ => runs.push((index, index)),
        }
    }
    let as_written = runs.len() <= 1 && order.len() == measures.len();
    let text = runs
        .iter()
        .map(|(a, b)| en_dash_range(&measure_number(measures, *a), &measure_number(measures, *b)))
        .collect::<Vec<_>>()
        .join(", ");
    Some((text, as_written))
}

/// The Playing order row's text.
fn playing_order_words(score: &Score) -> String {
    let Some((runs, as_written)) = playing_runs(score) else {
        return tr("Not available");
    };
    let mut text = if as_written {
        tr("As written, with no repeats or jumps")
    } else {
        tr("Measures {runs}").replace("{runs}", &runs)
    };
    if score.unfolded.as_ref().is_some_and(|u| u.fallback) {
        text.push(' ');
        text.push_str(&tr(
            "The written order is used because the repeats could not be unfolded.",
        ));
    }
    text
}

/// The Written structure row's text: the measure count, with the sections when known.
fn written_structure_words(score: &Score) -> String {
    let count = score.summary.measure_count;
    let measures_text =
        ntr("{n} measure", "{n} measures", count as u32).replace("{n}", &count.to_string());
    let (Some(measures), Some(sections)) = (score.measures.as_deref(), score.sections.as_deref())
    else {
        return measures_text;
    };
    let parts: Vec<String> = sections
        .iter()
        .map(|s| {
            let range = en_dash_range(
                &measure_number(measures, s.first_measure_index),
                &measure_number(measures, s.last_measure_index),
            );
            tr("{label} (measures {range})")
                .replace("{label}", &s.label)
                .replace("{range}", &range)
        })
        .collect();
    if parts.is_empty() {
        measures_text
    } else {
        tr("{measures}: {sections}")
            .replace("{measures}", &measures_text)
            .replace("{sections}", &parts.join(", "))
    }
}

/// The Origin row's text, naming the OMR tool when there is one.
fn origin_words(summary: &ScoreSummary) -> String {
    let provenance = &summary.provenance;
    let mut text = provenance_words(provenance.kind);
    if let Some(tool) = &provenance.omr_tool {
        let tool = match &provenance.omr_tool_version {
            Some(version) => format!("{tool} {version}"),
            None => tool.clone(),
        };
        text = tr("{origin}: {tool}")
            .replace("{origin}", &text)
            .replace("{tool}", &tool);
    }
    text
}

/// The row for one failed time-signature check.
fn issue_row(issue: &ConsistencyIssue) -> adw::ActionRow {
    adw::ActionRow::builder()
        .use_markup(false)
        .title(
            tr("Measure {measure}, voice {voice}")
                .replace("{measure}", &issue.measure_number)
                .replace("{voice}", &issue.voice),
        )
        .subtitle(
            tr("Expected length {expected}, actual length {actual} (quarter notes)")
                .replace("{expected}", &issue.expected_length.to_string())
                .replace("{actual}", &issue.actual_length.to_string()),
        )
        .build()
}

/// An empty badge label; `css` picks its colour class.
fn badge(css: &str) -> gtk::Label {
    gtk::Label::builder()
        .valign(gtk::Align::Center)
        .css_classes(["caption-heading", css])
        .build()
}

/// A row of the score facts list, with its subtitle filled in later.
fn info_row(name: &str, title: String) -> adw::ActionRow {
    adw::ActionRow::builder()
        .name(name)
        .use_markup(false)
        .title(title)
        .subtitle_lines(0)
        .build()
}

/// One row of the Takes page. Clones share the widgets.
#[derive(Clone)]
pub struct TakeRow {
    id: TakeId,
    row: adw::ActionRow,
    spinner: gtk::Spinner,
    progress: gtk::ProgressBar,
    choose: gtk::Button,
}

impl TakeRow {
    /// A row for `take`, with its progress and file-choosing controls hidden.
    fn new(take: &Take) -> TakeRow {
        let label = take.label.clone().unwrap_or_else(|| tr("Take"));
        let row = adw::ActionRow::builder()
            .use_markup(false)
            .title(label)
            .title_lines(2)
            .subtitle_lines(0)
            .activatable(true)
            .build();
        let spinner = gtk::Spinner::builder()
            .valign(gtk::Align::Center)
            .visible(false)
            .build();
        spinner.update_property(&[gtk::accessible::Property::Label(&tr("Copying recording…"))]);
        row.add_prefix(&spinner);
        let progress = gtk::ProgressBar::builder()
            .valign(gtk::Align::Center)
            .width_request(120)
            .show_text(true)
            .visible(false)
            .build();
        progress.update_property(&[gtk::accessible::Property::Label(&tr("Analysis progress"))]);
        row.add_suffix(&progress);
        let choose = gtk::Button::builder()
            .label(tr("Choose Another File…"))
            .valign(gtk::Align::Center)
            .visible(false)
            .build();
        row.add_suffix(&choose);
        TakeRow {
            id: take.id.clone(),
            row,
            spinner,
            progress,
            choose,
        }
    }

    /// The take the row stands for.
    pub fn id(&self) -> &TakeId {
        &self.id
    }

    /// The row to put into the list.
    pub fn widget(&self) -> &adw::ActionRow {
        &self.row
    }

    /// The take's name.
    pub fn label(&self) -> String {
        self.row.title().to_string()
    }

    /// What the row says below its label: the state in words, then any detail lines.
    pub fn text(&self) -> String {
        self.row
            .subtitle()
            .map(|s| s.to_string())
            .unwrap_or_default()
    }

    /// Whether the copy spinner is running.
    pub fn is_copying(&self) -> bool {
        self.spinner.is_visible() && self.spinner.is_spinning()
    }

    /// Whether the analysis progress bar is shown.
    pub fn progress_visible(&self) -> bool {
        self.progress.is_visible()
    }

    /// The analysis progress, 0 to 1.
    pub fn progress_fraction(&self) -> f64 {
        self.progress.fraction()
    }

    /// The **Choose Another File…** button.
    pub fn choose_button(&self) -> &gtk::Button {
        &self.choose
    }

    /// Shows `lines` and the controls that fit `status`; `queued_for_copy` hides the choose
    /// button because a file is already on its way.
    fn update(&self, lines: &[String], status: &TakeStatus, queued_for_copy: bool) {
        self.row.set_subtitle(&lines.join("\n"));
        let copying = matches!(status, TakeStatus::CopyingMedia);
        self.spinner.set_visible(copying);
        self.spinner.set_spinning(copying);
        match status.fraction() {
            Some(fraction) => {
                self.progress.set_fraction(fraction);
                self.progress
                    .set_text(Some(&format::percent(fraction * 100.0)));
                self.progress.set_visible(true);
            }
            None => self.progress.set_visible(false),
        }
        self.choose
            .set_visible(matches!(status, TakeStatus::MediaRejected { .. }) && !queued_for_copy);
        self.row
            .upcast_ref::<gtk::ListBoxRow>()
            .update_property(&[gtk::accessible::Property::Description(&lines.join(". "))]);
    }
}

/// The line naming the audio track the analysis used, when the take has media.
fn audio_track_line(take: &Take) -> Option<String> {
    let track = take.media.as_ref()?.audio_track.as_ref()?;
    let reason = match track.selection_reason {
        SelectionReason::DefaultDisposition => tr("it is marked as the default track"),
        SelectionReason::FirstAudioStream => tr("it is the first audio track"),
    };
    let mut name = track.codec.clone();
    if let Some(title) = track.title.as_deref().filter(|t| !t.is_empty()) {
        name = format!("{name}, “{title}”");
    }
    Some(
        tr("Audio track used: stream {index} ({name}), because {reason}.")
            .replace("{index}", &track.stream_index.to_string())
            .replace("{name}", &name)
            .replace("{reason}", &reason),
    )
}

/// A callback that gets the take a row stands for.
type TakeListener = Rc<dyn Fn(TakeId)>;

/// The page's widgets and state, shared by every clone of [`ScorePage`].
struct Inner {
    session: Rc<Session>,
    page: adw::NavigationPage,
    title: gtk::Label,
    badge: gtk::Label,
    add_takes: gtk::Button,
    record: gtk::Button,
    open_button: gtk::Button,
    full_screen: gtk::Button,
    facts_toggle: gtk::ToggleButton,
    score_scroller: gtk::ScrolledWindow,
    score_column: gtk::Box,
    stack: adw::ViewStack,
    switcher: adw::ViewSwitcher,
    switcher_bar: adw::ViewSwitcherBar,
    content: gtk::Stack,
    bin: adw::BreakpointBin,
    narrow: adw::Breakpoint,
    recording_bar: RecordingView,
    recording_page: RecordingView,
    recording: Cell<bool>,
    announcements: RefCell<Vec<String>>,

    consistency: adw::Banner,
    issues: gtk::ListBox,
    issues_box: gtk::Box,
    origin_row: adw::ActionRow,
    review_row: adw::ActionRow,
    review_badge: gtk::Label,
    proofread: gtk::Button,
    structure_row: adw::ActionRow,
    order_row: adw::ActionRow,
    canvas: ScoreCanvas,

    takes_stack: gtk::Stack,
    takes_empty: adw::StatusPage,
    takes_list: gtk::ListBox,
    take_rows: RefCell<Vec<TakeRow>>,

    overview: Overview,

    score: RefCell<Option<ScoreId>>,
    notation_of: RefCell<Option<ScoreId>>,
    overview_report: RefCell<Option<(ReportId, bool)>>,
    refusal: RefCell<Option<String>>,
    on_take: RefCell<Vec<TakeListener>>,
    on_choose: RefCell<Vec<TakeListener>>,
}

/// The page of the loaded score. Clones share the widgets.
#[derive(Clone)]
pub struct ScorePage {
    inner: Rc<Inner>,
}

impl ScorePage {
    /// An empty page over `session`; call [`set_score`](ScorePage::set_score) to fill it.
    /// `menu_button` is the main menu in the page's header.
    pub fn new(session: Rc<Session>, menu_button: &gtk::MenuButton) -> ScorePage {
        let stack = adw::ViewStack::builder().name(names::VIEW_STACK).build();
        let switcher = adw::ViewSwitcher::builder()
            .name(names::VIEW_SWITCHER)
            .policy(adw::ViewSwitcherPolicy::Wide)
            .stack(&stack)
            .build();
        let switcher_bar = adw::ViewSwitcherBar::builder()
            .name(names::SWITCHER_BAR)
            .stack(&stack)
            .build();

        let title = gtk::Label::builder()
            .name(names::HEADER_TITLE)
            .css_classes(["heading"])
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(28)
            .build();
        let header_badge = badge("warning");
        header_badge.set_widget_name(names::HEADER_BADGE);
        let title_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        title_box.append(&title);
        title_box.append(&header_badge);
        let add_takes = gtk::Button::builder()
            .name(names::ADD_TAKES)
            .label(tr("Add Takes…"))
            .tooltip_text(tr("Add Takes…"))
            .can_shrink(true)
            .action_name("win.add-takes")
            .build();
        add_takes.update_property(&[gtk::accessible::Property::Label(&tr("Add Takes…"))]);
        let record = gtk::Button::builder()
            .name(names::RECORD_BUTTON)
            .icon_name("media-record-symbolic")
            .tooltip_text(tr("Record (Ctrl+Shift+R)"))
            .action_name("win.record")
            .visible(false)
            .build();
        record.update_property(&[gtk::accessible::Property::Label(&tr("Record"))]);
        // The header is too narrow for the label, which would shrink to an ellipsis.
        let open_button = open_button(names::OPEN_BUTTON);
        open_button.set_icon_name("document-open-symbolic");
        open_button.update_property(&[gtk::accessible::Property::Label(&tr("Open Score…"))]);
        let full_screen = gtk::Button::builder()
            .name(names::FULL_SCREEN_BUTTON)
            .icon_name("view-fullscreen-symbolic")
            .tooltip_text(tr("Full Screen (F11)"))
            .action_name("win.fullscreen-score")
            .visible(false)
            .build();
        full_screen.update_property(&[gtk::accessible::Property::Label(&tr("Full Screen"))]);
        let facts_toggle = gtk::ToggleButton::builder()
            .name(names::FACTS_TOGGLE)
            .icon_name("sidebar-show-symbolic")
            .tooltip_text(tr("Show or Hide the Score Details"))
            .visible(false)
            .build();
        facts_toggle.update_property(&[gtk::accessible::Property::Label(&tr(
            "Show or Hide the Score Details",
        ))]);
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&switcher));
        header.pack_start(&open_button);
        header.pack_start(&facts_toggle);
        header.pack_start(&title_box);
        header.pack_end(menu_button);
        header.pack_end(&add_takes);
        header.pack_end(&record);
        // In its own box, so the narrow layout can drop it whatever the view says: the header
        // has no room for it at the minimum width, and F11 still works.
        let full_screen_slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        full_screen_slot.append(&full_screen);
        header.pack_end(&full_screen_slot);

        let consistency = adw::Banner::builder()
            .name(names::CONSISTENCY_BANNER)
            .use_markup(false)
            .build();
        let issues = gtk::ListBox::builder()
            .name(names::ISSUE_LIST)
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        let issues_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        issues_box.append(&consistency);
        issues_box.append(&issues);
        issues_box.set_visible(false);

        let origin_row = info_row(names::ORIGIN_ROW, tr("Origin"));
        let review_row = info_row(names::REVIEW_ROW, tr("Review status"));
        let review_badge = badge("warning");
        review_row.add_suffix(&review_badge);
        let proofread = gtk::Button::builder()
            .name(names::PROOFREAD)
            .label(tr("Mark as Proofread"))
            .valign(gtk::Align::Center)
            .build();
        review_row.add_suffix(&proofread);
        let structure_row = info_row(names::STRUCTURE_ROW, tr("Written structure"));
        let order_row = info_row(names::ORDER_ROW, tr("Playing order"));
        let facts = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        for row in [&origin_row, &review_row, &structure_row, &order_row] {
            facts.append(row);
        }

        let canvas = ScoreCanvas::new();
        canvas.set_widget_name(names::CANVAS);
        canvas.set_reserve_mark_room(false);
        // Inset inside the card; the clip keeps scrolled content out of the inset.
        canvas.set_margin_top(CANVAS_INSET);
        canvas.set_margin_bottom(CANVAS_INSET);
        canvas.set_margin_start(CANVAS_INSET);
        canvas.set_margin_end(CANVAS_INSET);
        canvas.set_overflow(gtk::Overflow::Hidden);
        let canvas_scroller = gtk::ScrolledWindow::builder()
            .child(&canvas)
            .min_content_height(300)
            .propagate_natural_height(true)
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .css_classes(["card"])
            .build();

        // The facts sit in a sidebar, so the notation gets the width and the height.
        let facts_column = gtk::Box::new(gtk::Orientation::Vertical, 12);
        facts_column.set_margin_top(12);
        facts_column.set_margin_bottom(12);
        facts_column.set_margin_start(12);
        facts_column.set_margin_end(12);
        facts_column.append(&issues_box);
        facts_column.append(&facts);
        let facts_sidebar = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&facts_column)
            .build();
        let score_column = gtk::Box::new(gtk::Orientation::Vertical, 12);
        score_column.set_margin_top(12);
        score_column.set_margin_bottom(12);
        score_column.set_margin_start(12);
        score_column.set_margin_end(12);
        score_column.append(&canvas_scroller);
        // The viewport allocates the natural height, so the canvas card shows the whole layout and
        // the page, not the card, scrolls.
        let score_viewport = gtk::Viewport::builder()
            .vscroll_policy(gtk::ScrollablePolicy::Natural)
            .child(&score_column)
            .build();
        let score_scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&score_viewport)
            .build();
        let score_scroller_handle = score_scroller.clone();
        let score_column_handle = score_column.clone();
        let split = adw::OverlaySplitView::builder()
            .name(names::SPLIT)
            .sidebar_position(gtk::PackType::Start)
            .min_sidebar_width(280.0)
            .max_sidebar_width(380.0)
            .sidebar(&facts_sidebar)
            .content(&score_scroller)
            .build();
        let score_tab = split.clone();
        split
            .bind_property("show-sidebar", &facts_toggle, "active")
            .bidirectional()
            .sync_create()
            .build();
        // The toggle only matters while the facts overlay the notation on the Score view.
        let sync_toggle = {
            let (split, stack, toggle) = (split.clone(), stack.clone(), facts_toggle.clone());
            move || {
                toggle.set_visible(
                    split.is_collapsed()
                        && stack.visible_child_name().as_deref() == Some(views::SCORE),
                );
            }
        };
        {
            let sync = sync_toggle.clone();
            split.connect_collapsed_notify(move |_| sync());
            stack.connect_visible_child_name_notify(move |_| sync_toggle());
        }
        // Only the Score view can record.
        {
            let button = record.clone();
            let sync = move |stack: &adw::ViewStack| {
                button.set_visible(stack.visible_child_name().as_deref() == Some(views::SCORE));
            };
            sync(&stack);
            stack.connect_visible_child_name_notify(sync);
        }
        // Only the Score view can go full screen.
        {
            let button = full_screen.clone();
            let sync = move |stack: &adw::ViewStack| {
                button.set_visible(stack.visible_child_name().as_deref() == Some(views::SCORE));
            };
            sync(&stack);
            stack.connect_visible_child_name_notify(sync);
        }

        let takes_list = gtk::ListBox::builder()
            .name(names::TAKE_LIST)
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .valign(gtk::Align::Start)
            .build();
        let takes_empty = adw::StatusPage::builder()
            .icon_name("audio-x-generic-symbolic")
            .title(tr("No takes yet"))
            .build();
        let takes_stack = gtk::Stack::new();
        takes_stack.add_named(&takes_empty, Some(takes_pages::EMPTY));
        takes_stack.add_named(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&takes_list)
                .build(),
            Some(takes_pages::LIST),
        );

        let overview = Overview::new();

        stack.add_titled_with_icon(
            &score_tab,
            Some(views::SCORE),
            &tr("Score"),
            "view-paged-symbolic",
        );
        stack.add_titled_with_icon(
            &takes_stack,
            Some(views::TAKES),
            &tr("Takes"),
            "audio-x-generic-symbolic",
        );
        stack.add_titled_with_icon(
            overview.widget(),
            Some(views::OVERVIEW),
            &tr("Overview"),
            "view-list-symbolic",
        );

        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        // Shows the views, or the recording page in a narrow window; sized by the visible child
        // only, so the views keep their place.
        let content = gtk::Stack::builder()
            .name(names::CONTENT)
            .hhomogeneous(false)
            .vhomogeneous(false)
            .build();
        let recording_bar = RecordingView::bar();
        let recording_page = RecordingView::page();
        content.add_named(&stack, Some(content_pages::VIEWS));
        content.add_named(recording_page.widget(), Some(content_pages::RECORDING));
        recording_bar.widget().set_visible(false);
        toolbar.set_content(Some(&content));
        toolbar.add_bottom_bar(recording_bar.widget());
        toolbar.add_bottom_bar(&switcher_bar);

        let bin = adw::BreakpointBin::builder()
            .width_request(280)
            .height_request(300)
            .child(&toolbar)
            .build();
        // Only the last matching breakpoint applies, so the narrower one comes last and repeats
        // the setters of the wider one.
        let overlay = adw::Breakpoint::new(
            adw::BreakpointCondition::parse(FACTS_OVERLAY_BELOW)
                .expect("valid breakpoint condition"),
        );
        overlay.add_setter(&split, "collapsed", Some(&true.to_value()));
        overlay.add_setter(&split, "show-sidebar", Some(&false.to_value()));
        bin.add_breakpoint(overlay);
        let breakpoint = adw::Breakpoint::new(
            adw::BreakpointCondition::parse(SWITCHER_BAR_BELOW)
                .expect("valid breakpoint condition"),
        );
        breakpoint.add_setter(&split, "collapsed", Some(&true.to_value()));
        breakpoint.add_setter(&split, "show-sidebar", Some(&false.to_value()));
        breakpoint.add_setter(&switcher_bar, "reveal", Some(&true.to_value()));
        breakpoint.add_setter(&switcher, "visible", Some(&false.to_value()));
        breakpoint.add_setter(&full_screen_slot, "visible", Some(&false.to_value()));
        // The badge cannot shrink and the header has no room left for it once the window
        // controls or the theme take more; the review row and the banners still say it.
        breakpoint.add_setter(&header_badge, "visible", Some(&false.to_value()));
        // With a minimize and a maximize button beside close, and Record, the title would
        // squeeze the header past the minimum width; at that width it is only an ellipsis anyway.
        breakpoint.add_setter(&title_box, "visible", Some(&false.to_value()));
        bin.add_breakpoint(breakpoint.clone());

        let page = adw::NavigationPage::builder()
            .name(names::PAGE)
            .title(tr("Score"))
            .child(&bin)
            .build();

        let inner = Rc::new(Inner {
            session,
            page,
            title,
            badge: header_badge,
            add_takes,
            record,
            open_button,
            full_screen,
            facts_toggle,
            score_scroller: score_scroller_handle,
            score_column: score_column_handle,
            stack,
            switcher,
            switcher_bar,
            content,
            bin,
            narrow: breakpoint,
            recording_bar,
            recording_page,
            recording: Cell::new(false),
            announcements: RefCell::new(Vec::new()),
            consistency,
            issues,
            issues_box,
            origin_row,
            review_row,
            review_badge,
            proofread,
            structure_row,
            order_row,
            canvas,
            takes_stack,
            takes_empty,
            takes_list,
            take_rows: RefCell::new(Vec::new()),
            overview,
            score: RefCell::new(None),
            notation_of: RefCell::new(None),
            overview_report: RefCell::new(None),
            refusal: RefCell::new(None),
            on_take: RefCell::new(Vec::new()),
            on_choose: RefCell::new(Vec::new()),
        });
        let page = ScorePage { inner };
        page.connect_proofread();
        page.connect_narrow();
        page
    }

    /// A handle for signal handlers, so they do not keep the page alive.
    fn weak(&self) -> Weak<Inner> {
        Rc::downgrade(&self.inner)
    }

    /// Records the player's proofread when the button is pressed.
    fn connect_proofread(&self) {
        let weak = self.weak();
        self.inner.proofread.connect_clicked(move |_| {
            if let Some(inner) = weak.upgrade() {
                ScorePage { inner }.mark_proofread();
            }
        });
    }

    /// Swaps the bar and the page when the window crosses the width of the switcher bar.
    fn connect_narrow(&self) {
        let weak = self.weak();
        self.inner.bin.connect_current_breakpoint_notify(move |_| {
            if let Some(inner) = weak.upgrade() {
                let page = ScorePage { inner };
                page.sync_recording();
                page.sync_add_takes();
            }
        });
    }

    /// Shows Add Takes as an icon in a narrow window, where the header has no room for its label.
    fn sync_add_takes(&self) {
        let inner = &self.inner;
        let narrow = inner.bin.current_breakpoint().as_ref() == Some(&inner.narrow);
        if narrow && inner.add_takes.icon_name().is_none() {
            inner.add_takes.set_icon_name("list-add-symbolic");
        } else if !narrow && inner.add_takes.label().is_none() {
            inner.add_takes.set_label(&tr("Add Takes…"));
        }
    }

    /// Shows the bar under the views in a wide window and the page in place of them in a narrow
    /// one, while a recording is on; neither otherwise.
    fn sync_recording(&self) {
        let inner = &self.inner;
        let recording = inner.recording.get();
        let narrow = inner.bin.current_breakpoint().as_ref() == Some(&inner.narrow);
        inner
            .recording_bar
            .widget()
            .set_visible(recording && !narrow);
        inner
            .content
            .set_visible_child_name(if recording && narrow {
                content_pages::RECORDING
            } else {
                content_pages::VIEWS
            });
    }

    /// Marks the score as reviewed by a person, or shows why that failed.
    fn mark_proofread(&self) {
        let inner = &self.inner;
        let Some(id) = self.score() else { return };
        if let Err(err) = inner.session.set_review_status(&id, ReviewStatus::Human) {
            dialogs::show_error(
                &inner.page,
                &tr("The review status could not be changed"),
                &err.message,
            );
        }
    }

    /// The navigation page to push.
    pub fn page(&self) -> &adw::NavigationPage {
        &self.inner.page
    }

    /// The stack of the Score, Takes and Overview views.
    pub fn view_stack(&self) -> &adw::ViewStack {
        &self.inner.stack
    }

    /// The view switcher in the header.
    pub fn view_switcher(&self) -> &adw::ViewSwitcher {
        &self.inner.switcher
    }

    /// The view switcher bar at the bottom, for narrow windows.
    pub fn switcher_bar(&self) -> &adw::ViewSwitcherBar {
        &self.inner.switcher_bar
    }

    /// The **Full Screen** button of the header.
    pub fn full_screen_button(&self) -> &gtk::Button {
        &self.inner.full_screen
    }

    /// The header toggle that shows the score facts while they overlay the notation.
    pub fn facts_toggle(&self) -> &gtk::ToggleButton {
        &self.inner.facts_toggle
    }

    /// The scrolled window that moves the Score view's notation.
    pub fn score_scroller(&self) -> &gtk::ScrolledWindow {
        &self.inner.score_scroller
    }

    /// Where the canvas starts in the scrolled content, vertically.
    fn canvas_top(&self) -> f64 {
        let inner = &self.inner;
        inner
            .canvas
            .compute_point(&inner.score_column, &gtk::graphene::Point::new(0.0, 0.0))
            .map_or(0.0, |p| f64::from(p.y()))
    }

    /// The first measure of the first system whose bottom is below the top edge of what the
    /// Score view shows, 0 without a layout. The card may scroll inside the page, the page may
    /// scroll past the card, or both.
    pub fn first_visible_measure(&self) -> usize {
        let inner = &self.inner;
        let past_card = (inner.score_scroller.vadjustment().value() - self.canvas_top()).max(0.0);
        inner
            .canvas
            .measure_below(inner.canvas.vertical_offset() + past_card)
    }

    /// Scrolls the Score view so the system that holds `measure` is at the top, within what the
    /// card and the page can scroll.
    pub fn scroll_to_measure(&self, measure: usize) {
        let inner = &self.inner;
        let Some(top) = inner.canvas.system_top(measure) else {
            return;
        };
        inner.canvas.scroll_to_measure(measure);
        scroll_within(
            &inner.score_scroller.vadjustment(),
            self.canvas_top() + top - inner.canvas.vertical_offset(),
        );
    }

    /// Shows the recording bar, or the recording page in a narrow window, or neither.
    pub fn show_recording(&self, shown: bool) {
        self.inner.recording.set(shown);
        self.sync_recording();
    }

    /// Whether the recording bar or page is shown.
    pub fn recording_shown(&self) -> bool {
        self.inner.recording.get()
    }

    /// Sets the phase on the bar and the page.
    pub fn set_recording_phase(&self, phase: RecordingPhase) {
        self.inner.recording_bar.set_phase(phase);
        self.inner.recording_page.set_phase(phase);
    }

    /// Sets the elapsed whole seconds on the bar and the page.
    pub fn set_recording_elapsed(&self, seconds: u64) {
        self.inner.recording_bar.set_elapsed(seconds);
        self.inner.recording_page.set_elapsed(seconds);
    }

    /// Sets the limit, in seconds, that the bar and the page state once.
    pub fn set_recording_limit(&self, seconds: u32) {
        self.inner.recording_bar.set_limit(seconds);
        self.inner.recording_page.set_limit(seconds);
    }

    /// Runs `f` when **Stop** is pressed on the bar or the page.
    pub fn connect_recording_stop(&self, f: impl Fn() + 'static) {
        let f = Rc::new(f);
        for view in [&self.inner.recording_bar, &self.inner.recording_page] {
            let f = f.clone();
            view.connect_stop(move || f());
        }
    }

    /// Runs `f` when **Discard** is pressed on the bar or the page.
    pub fn connect_recording_discard(&self, f: impl Fn() + 'static) {
        let f = Rc::new(f);
        for view in [&self.inner.recording_bar, &self.inner.recording_page] {
            let f = f.clone();
            view.connect_discard(move || f());
        }
    }

    /// The bar under the views.
    pub fn recording_bar(&self) -> &RecordingView {
        &self.inner.recording_bar
    }

    /// The page that replaces the views in a narrow window.
    pub fn recording_page(&self) -> &RecordingView {
        &self.inner.recording_page
    }

    /// Announces "Recording started" to screen readers.
    pub fn announce_recording_started(&self) {
        self.announce(&hindsight_app::present::recording::announcement_started());
    }

    /// Announces "Recording stopped" to screen readers.
    pub fn announce_recording_stopped(&self) {
        self.announce(&hindsight_app::present::recording::announcement_stopped());
    }

    fn announce(&self, text: &str) {
        self.inner.announcements.borrow_mut().push(text.to_string());
        self.inner
            .content
            .announce(text, gtk::AccessibleAnnouncementPriority::Medium);
    }

    /// Everything announced to screen readers so far, oldest first.
    pub fn announcements(&self) -> Vec<String> {
        self.inner.announcements.borrow().clone()
    }

    /// The name of the visible page of the view stack.
    pub fn visible_view(&self) -> Option<String> {
        self.inner.stack.visible_child_name().map(|n| n.to_string())
    }

    /// Shows the view named in [`views`].
    pub fn show_view(&self, name: &str) {
        self.inner.stack.set_visible_child_name(name);
    }

    /// The score the page shows.
    pub fn score(&self) -> Option<ScoreId> {
        self.inner.score.borrow().clone()
    }

    /// Shows `score`, or nothing. The view stays on the page the player chose.
    pub fn set_score(&self, score: Option<ScoreId>) {
        let changed = *self.inner.score.borrow() != score;
        if changed {
            *self.inner.score.borrow_mut() = score;
            self.inner.notation_of.borrow_mut().take();
            self.inner.overview_report.borrow_mut().take();
            self.inner.overview.clear();
            self.inner.take_rows.borrow_mut().clear();
            self.inner.takes_list.remove_all();
        }
        self.refresh();
    }

    /// Why takes cannot be added to the shown score, as a sentence; `None` when they can.
    pub fn add_takes_refusal(&self) -> Option<String> {
        self.inner.refusal.borrow().clone()
    }

    /// Whether a score that accepts takes is shown.
    pub fn accepts_takes(&self) -> bool {
        self.score().is_some() && self.inner.refusal.borrow().is_none()
    }

    /// The **Record** button in the header.
    pub fn record_button(&self) -> &gtk::Button {
        &self.inner.record
    }

    /// Makes the controls that leave the Score view or open something insensitive while a
    /// recording exists. The score itself stays scrollable.
    pub fn set_recording_locked(&self, locked: bool) {
        let inner = &self.inner;
        inner.switcher.set_sensitive(!locked);
        inner.switcher_bar.set_sensitive(!locked);
        inner.takes_list.set_sensitive(!locked);
        inner.review_row.set_sensitive(!locked);
    }

    /// The **Add Takes…** button in the header.
    pub fn add_takes_button(&self) -> &gtk::Button {
        &self.inner.add_takes
    }

    /// The score title in the header.
    pub fn header_title(&self) -> &gtk::Label {
        &self.inner.title
    }

    /// The review status badge in the header.
    pub fn header_badge(&self) -> &gtk::Label {
        &self.inner.badge
    }

    /// The **Open Score…** button in the header.
    pub fn open_button(&self) -> &gtk::Button {
        &self.inner.open_button
    }

    /// The banner that says the score failed the time-signature check.
    pub fn consistency_banner(&self) -> &adw::Banner {
        &self.inner.consistency
    }

    /// The rows that list the consistency issues.
    pub fn issue_rows(&self) -> Vec<adw::ActionRow> {
        let mut rows = Vec::new();
        let mut child = self.inner.issues.first_child();
        while let Some(widget) = child {
            if let Ok(row) = widget.clone().downcast::<adw::ActionRow>() {
                rows.push(row);
            }
            child = widget.next_sibling();
        }
        rows
    }

    /// The Origin row.
    pub fn origin_row(&self) -> &adw::ActionRow {
        &self.inner.origin_row
    }

    /// The Review status row, which opens the review dialog.
    pub fn review_row(&self) -> &adw::ActionRow {
        &self.inner.review_row
    }

    /// The button that records the player's proofread.
    pub fn proofread_button(&self) -> &gtk::Button {
        &self.inner.proofread
    }

    /// The review status badge in the Review status row.
    pub fn review_badge(&self) -> &gtk::Label {
        &self.inner.review_badge
    }

    /// The Written structure row.
    pub fn structure_row(&self) -> &adw::ActionRow {
        &self.inner.structure_row
    }

    /// The Playing order row.
    pub fn playing_order_row(&self) -> &adw::ActionRow {
        &self.inner.order_row
    }

    /// The canvas that shows the written notation.
    pub fn canvas(&self) -> &ScoreCanvas {
        &self.inner.canvas
    }

    /// The rows of the Takes page, in take order.
    pub fn take_rows(&self) -> Vec<TakeRow> {
        self.inner.take_rows.borrow().clone()
    }

    /// The text of the empty Takes page, which carries the reason takes cannot be added.
    pub fn takes_empty_text(&self) -> String {
        self.inner
            .takes_empty
            .description()
            .unwrap_or_default()
            .to_string()
    }

    /// The Overview view.
    pub fn overview(&self) -> &Overview {
        &self.inner.overview
    }

    /// `callback` runs when a take row is activated. The take page is pushed by the window.
    pub fn connect_take_activated(&self, callback: impl Fn(TakeId) + 'static) {
        self.inner.on_take.borrow_mut().push(Rc::new(callback));
    }

    /// `callback` runs when **Choose Another File…** is pressed on a rejected take.
    pub fn connect_choose_another(&self, callback: impl Fn(TakeId) + 'static) {
        self.inner.on_choose.borrow_mut().push(Rc::new(callback));
    }

    /// Brings everything the page shows up to date with the session.
    pub fn refresh(&self) {
        let inner = &self.inner;
        let Some(id) = self.score() else { return };
        let Ok(summary) = inner.session.summary(&id) else {
            return;
        };
        self.show_summary(&summary);
        self.show_structure(&id);
        self.show_notation(&id);
        self.refresh_takes(&summary);
        self.refresh_overview(&summary);
    }

    /// Shows the title, badges, banners and facts that come from the score summary.
    fn show_summary(&self, summary: &ScoreSummary) {
        let inner = &self.inner;
        inner.title.set_label(&summary.title);
        inner.page.set_title(&summary.title);
        let words = review_status_words(summary.review_status);
        for label in [&inner.badge, &inner.review_badge] {
            label.set_label(&words);
            label.set_css_classes(&["caption-heading", status_css(summary.review_status)]);
        }
        inner.review_row.set_subtitle(&words);
        inner
            .proofread
            .set_visible(summary.review_status != ReviewStatus::Human);
        inner.origin_row.set_subtitle(&origin_words(summary));

        let refusal = takes_refusal(summary);
        match &refusal {
            Some(reason) => {
                inner.consistency.set_title(
                    &tr("This score is inconsistent. {reason}").replace("{reason}", reason),
                );
                inner.consistency.set_revealed(true);
                inner.issues.remove_all();
                for issue in &summary.consistency.issues {
                    inner.issues.append(&issue_row(issue));
                }
                inner.issues_box.set_visible(true);
                inner.add_takes.set_tooltip_text(Some(reason));
                inner.record.set_tooltip_text(Some(reason));
            }
            None => {
                inner.consistency.set_revealed(false);
                inner.issues.remove_all();
                inner.issues_box.set_visible(false);
                inner.add_takes.set_tooltip_text(Some(&tr(
                    "Add recordings of your playing as takes of this score",
                )));
                inner
                    .record
                    .set_tooltip_text(Some(&tr("Record (Ctrl+Shift+R)")));
            }
        }
        inner.takes_empty.set_description(Some(
            &refusal
                .clone()
                .unwrap_or_else(|| tr("Use Add Takes… to add a recording of your playing.")),
        ));
        *inner.refusal.borrow_mut() = refusal;
    }

    /// Fills the Written structure and Playing order rows.
    fn show_structure(&self, id: &ScoreId) {
        let inner = &self.inner;
        let Ok(score) = inner.session.score(id) else {
            return;
        };
        inner
            .structure_row
            .set_subtitle(&written_structure_words(&score));
        inner.order_row.set_subtitle(&playing_order_words(&score));
    }

    /// Gives the canvas the notation, once per score.
    fn show_notation(&self, id: &ScoreId) {
        let inner = &self.inner;
        if inner.notation_of.borrow().as_ref() == Some(id) {
            return;
        }
        match inner.session.notation(id) {
            Ok(notation) => inner.canvas.set_notation(Some((*notation).clone())),
            Err(_) => inner.canvas.set_notation(None),
        }
        *inner.notation_of.borrow_mut() = Some(id.clone());
    }

    /// Rebuilds the take rows when the takes changed, then updates each row.
    fn refresh_takes(&self, summary: &ScoreSummary) {
        let inner = &self.inner;
        let Ok(engine) = inner.session.engine() else {
            return;
        };
        let takes = engine.takes(&summary.id).unwrap_or_default();
        let settings = inner.session.settings();

        let same = {
            let rows = inner.take_rows.borrow();
            rows.len() == takes.len() && rows.iter().zip(&takes).all(|(r, t)| r.id == t.id)
        };
        if !same {
            inner.takes_list.remove_all();
            let rows: Vec<TakeRow> = takes.iter().map(TakeRow::new).collect();
            for row in &rows {
                self.connect_row(row);
                inner.takes_list.append(&row.row);
            }
            *inner.take_rows.borrow_mut() = rows;
        }
        for (row, take) in inner.take_rows.borrow().iter().zip(&takes) {
            self.update_row(row, take, &settings);
        }
        inner
            .takes_stack
            .set_visible_child_name(if takes.is_empty() {
                takes_pages::EMPTY
            } else {
                takes_pages::LIST
            });
    }

    /// Reports activation of the row and its choose button to the listeners.
    fn connect_row(&self, row: &TakeRow) {
        let weak = self.weak();
        let id = row.id.clone();
        row.row.connect_activated(move |_| {
            if let Some(inner) = weak.upgrade() {
                notify(&inner.on_take, &id);
            }
        });
        let weak = self.weak();
        let id = row.id.clone();
        row.choose.connect_clicked(move |_| {
            if let Some(inner) = weak.upgrade() {
                notify(&inner.on_choose, &id);
            }
        });
    }

    /// Shows a take's status and the detail lines under it.
    fn update_row(&self, row: &TakeRow, take: &Take, settings: &Settings) {
        let session = &self.inner.session;
        let analyses = session
            .engine()
            .and_then(|e| e.analyses(&take.id))
            .unwrap_or_default();
        let earlier = session.earlier_report(&take.id);
        let visibility = gate(settings, take, !session.report_records(&take.id).is_empty());
        // A report that was returned stays shown after ear training is switched on.
        let status_settings = Settings {
            ear_training_enabled: settings.ear_training_enabled
                && !matches!(visibility, Visibility::Shown),
        };
        let status = take_status(take, analyses.last(), &status_settings, earlier.as_ref());
        if matches!(
            visibility,
            Visibility::Hidden {
                prompt_rating: true
            }
        ) {
            row.update(
                &[TakeStatus::AwaitingRating.words()],
                &TakeStatus::AwaitingRating,
                false,
            );
            return;
        }

        // The engine records a rejection a moment before the session has the sentence for it.
        let queued_for_copy = session.media_failure(&take.id).is_none()
            && (session.attaching()
                || session
                    .attach_queue
                    .borrow()
                    .iter()
                    .any(|m| m.take_id == take.id));
        let words = if queued_for_copy && matches!(status, TakeStatus::MediaRejected { .. }) {
            TakeStatus::WaitingForMedia.words()
        } else {
            status.words()
        };
        let file = take.label.clone().unwrap_or_default();
        let ctx = ErrorContext {
            file: Some(&file),
            ..ErrorContext::default()
        };
        let mut lines = vec![words];
        match &status {
            TakeStatus::MediaRejected { sentence, .. } if !queued_for_copy => {
                lines.push(
                    session
                        .media_failure(&take.id)
                        .unwrap_or_else(|| sentence.clone()),
                );
            }
            TakeStatus::AnalysisFailed { reason, .. }
            | TakeStatus::LowConfidence { reason }
            | TakeStatus::NotAnalysable { reason } => {
                let sentence = reason_sentence(&reason.code, &reason.message, &ctx);
                if !sentence.is_empty() {
                    lines.push(sentence);
                }
            }
            _ => {}
        }
        if let Some(media) = &take.media {
            lines.extend(audio_track_line(take));
            if media.has_video {
                lines.push(tr("Only the audio of this video was used."));
            }
        }
        row.update(&lines, &status, queued_for_copy);
    }

    /// Shows the aggregate report when the score has takes, and only when it changed.
    fn refresh_overview(&self, summary: &ScoreSummary) {
        let inner = &self.inner;
        let report = (summary.take_count > 0)
            .then(|| {
                inner
                    .session
                    .engine()
                    .ok()?
                    .aggregate_report(&summary.id)
                    .ok()
            })
            .flatten();
        match report {
            Some(report) => {
                let shown = (report.common.id.clone(), inner.session.show_milliseconds());
                if inner.overview_report.borrow().as_ref() != Some(&shown) {
                    inner.overview.set_show_milliseconds(shown.1);
                    inner.overview.set_aggregate(&report);
                    *inner.overview_report.borrow_mut() = Some(shown);
                }
            }
            None => {
                if inner.overview_report.borrow_mut().take().is_some() {
                    inner.overview.clear();
                }
            }
        }
    }
}

/// Calls every listener with `id`.
fn notify(listeners: &RefCell<Vec<TakeListener>>, id: &TakeId) {
    let listeners: Vec<_> = listeners.borrow().clone();
    for listener in listeners {
        listener(id.clone());
    }
}
