//! The take page's side panel: three tiles, the small print, the About this analysis button and
//! a host for the selected note's details, plus the About dialog.
//!
//! Usage: add [`GlancePanel::widget`] as the sidebar of the page's split view, call
//! [`GlancePanel::update`] on every refresh with the [`Glance`] of the report and the
//! [`SmallPrint`] facts, put the note details ([`SlotStack`]) into [`GlancePanel::set_details`] and open
//! [`about_dialog`] from the handler given to [`GlancePanel::connect_about`]. The panel reads no
//! report itself, so the gate's verdict reaches it only through an empty [`Glance`].

use gtk4 as gtk;
use gtk4::prelude::*;
use hindsight_core::{ReportId, TakeReport, Versions};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::session::ReportRecord;
use crate::ui::scale_gauge::GaugeSize;
use crate::ui::symbol_icon::{CellKind, blank_cell, figure_cell};
use hindsight_app::present::compare::{ComparisonOutcome, ReportComparison};
use hindsight_app::present::format;
use hindsight_app::present::glance::Glance;
use hindsight_app::present::symbols::Cell as FigureCell;

/// Widget names, so tests can find widgets by name.
pub mod names {
    pub const PANEL: &str = "glance-panel";
    pub const TILE_PITCH: &str = "glance-tile-pitch";
    pub const TILE_TEMPO: &str = "glance-tile-tempo";
    pub const TILE_ACCURACY: &str = "glance-tile-accuracy";
    pub const STATUS: &str = "glance-status";
    pub const SMALL_PRINT: &str = "glance-small-print";
    pub const COMPARISON: &str = "glance-comparison";
    pub const ABOUT: &str = "glance-about";
    pub const DETAILS_HOST: &str = "glance-details-host";
    pub const DETAILS_PLACEHOLDER: &str = "glance-details-placeholder";
}

/// The facts beside the tiles that do not come from the glance. Every field is already in words;
/// `None` leaves the line out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SmallPrint {
    pub rating: Option<String>,
    /// The unreviewed-score notice.
    pub notice: Option<String>,
    /// The one-sentence comparison with the previous report.
    pub comparison: Option<String>,
}

/// One tile's widgets.
#[derive(Clone)]
struct Tile {
    root: gtk::Box,
    title: gtk::Label,
    figure: gtk::Label,
    phrase: gtk::Label,
    n: gtk::Label,
}

impl Tile {
    /// The pitch tile is larger because every mark is measured against it.
    fn new(name: &str, title: String, large: bool) -> Tile {
        let root = gtk::Box::builder()
            .name(name)
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .accessible_role(gtk::AccessibleRole::Group)
            .visible(false)
            .build();
        let inner = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .margin_start(12)
            .margin_end(12)
            .margin_top(10)
            .margin_bottom(10)
            .build();
        let heading = gtk::Label::builder()
            .label(&title)
            .xalign(0.0)
            .css_classes(["caption-heading", "dim-label"])
            .build();
        let figure = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes([if large { "title-1" } else { "title-2" }, "numeric"])
            .build();
        let phrase = gtk::Label::builder().xalign(0.0).wrap(true).build();
        let n = gtk::Label::builder()
            .xalign(0.0)
            .css_classes(["caption", "dim-label"])
            .build();
        for w in [&heading, &figure, &phrase, &n] {
            inner.append(w);
        }
        root.append(&inner);
        Tile {
            root,
            title: heading,
            figure,
            phrase,
            n,
        }
    }

    /// Shows the tile with `figure`, `phrase` and the number of notes behind it, or hides it.
    fn set(&self, content: Option<(&str, &str, usize)>) {
        let Some((figure, phrase, n)) = content else {
            self.root.set_visible(false);
            return;
        };
        self.figure.set_label(figure);
        self.phrase.set_label(phrase);
        self.n.set_label(&if n > 0 {
            format::n_label(n)
        } else {
            String::new()
        });
        self.n.set_visible(n > 0);
        let title = self.title.label();
        self.root
            .update_property(&[gtk::accessible::Property::Label(
                &tr("{title}: {figure}. {phrase}")
                    .replace("{title}", &title)
                    .replace("{figure}", figure)
                    .replace("{phrase}", phrase),
            )]);
        self.root.set_visible(true);
    }
}

/// The side panel of the take page.
#[derive(Clone)]
pub struct GlancePanel {
    root: gtk::ScrolledWindow,
    pitch: Tile,
    tempo: Tile,
    accuracy: Tile,
    /// The one card that holds the tiles, with a rule between neighbours.
    tiles: gtk::Box,
    rules: [gtk::Separator; 2],
    status: gtk::Box,
    small_print: gtk::Box,
    about: gtk::Button,
    details: gtk::Box,
}

impl Default for GlancePanel {
    fn default() -> Self {
        Self::new()
    }
}

impl GlancePanel {
    pub fn new() -> GlancePanel {
        let pitch = Tile::new(names::TILE_PITCH, tr("Concert pitch"), true);
        let tempo = Tile::new(names::TILE_TEMPO, tr("Tempo"), false);
        let accuracy = Tile::new(names::TILE_ACCURACY, tr("Accuracy"), false);
        let status = gtk::Box::builder()
            .name(names::STATUS)
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .visible(false)
            .build();
        let small_print = gtk::Box::builder()
            .name(names::SMALL_PRINT)
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .build();
        let about = gtk::Button::builder()
            .name(names::ABOUT)
            .label(tr("About this analysis"))
            .halign(gtk::Align::Start)
            .valign(gtk::Align::End)
            .vexpand(true)
            .build();
        let details = gtk::Box::builder()
            .name(names::DETAILS_HOST)
            .orientation(gtk::Orientation::Vertical)
            .build();

        // One card for the three tiles, as in a boxed list, so the sidebar shows two surfaces
        // (the tiles and the note details) instead of one per tile.
        let rules = [
            gtk::Separator::new(gtk::Orientation::Horizontal),
            gtk::Separator::new(gtk::Orientation::Horizontal),
        ];
        let tiles = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["card"])
            .visible(false)
            .build();
        for w in [
            pitch.root.upcast_ref::<gtk::Widget>(),
            rules[0].upcast_ref(),
            tempo.root.upcast_ref(),
            rules[1].upcast_ref(),
            accuracy.root.upcast_ref(),
        ] {
            tiles.append(w);
        }
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(18)
            .margin_start(12)
            .margin_end(12)
            .margin_top(12)
            .margin_bottom(12)
            .build();
        // The tiles are plain text on the sidebar, so the one card is the note details. The
        // About button closes the panel at its bottom edge.
        for w in [
            status.upcast_ref::<gtk::Widget>(),
            tiles.upcast_ref(),
            small_print.upcast_ref(),
            details.upcast_ref(),
            about.upcast_ref(),
        ] {
            content.append(w);
        }
        let root = gtk::ScrolledWindow::builder()
            .name(names::PANEL)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&content)
            .build();
        GlancePanel {
            root,
            pitch,
            tempo,
            accuracy,
            tiles,
            rules,
            status,
            small_print,
            about,
            details,
        }
    }

    /// The widget to use as the split view's sidebar.
    pub fn widget(&self) -> &gtk::ScrolledWindow {
        &self.root
    }

    /// The box the note details live in; it holds the details of the shown report, if any.
    pub fn details_host(&self) -> &gtk::Box {
        &self.details
    }

    /// Replaces the details in the host with `stack`, or empties it.
    pub fn set_details(&self, stack: Option<&SlotStack>) {
        while let Some(child) = self.details.first_child() {
            self.details.remove(&child);
        }
        if let Some(stack) = stack {
            self.details.append(stack.widget());
        }
    }

    /// Runs `f` when the player presses **About this analysis**.
    pub fn connect_about(&self, f: impl Fn() + 'static) {
        self.about.connect_clicked(move |_| f());
    }

    /// The button that opens the About dialog.
    pub fn about_button(&self) -> &gtk::Button {
        &self.about
    }

    /// Shows the tiles of `glance` and the small print. An empty glance shows no tile and no
    /// figure: the About button and the details host stay.
    pub fn update(&self, glance: &Glance, small: &SmallPrint) {
        self.pitch.set(
            glance
                .pitch
                .as_ref()
                .map(|p| (p.headline.as_str(), p.note.as_str(), p.n)),
        );
        self.tempo.set(
            glance
                .tempo
                .as_ref()
                .map(|t| (t.word.as_str(), t.phrase.as_str(), t.n)),
        );
        self.accuracy.set(
            glance
                .accuracy
                .as_ref()
                .map(|a| (a.figure.as_str(), a.phrase.as_str(), a.n)),
        );

        let shown = [&self.pitch, &self.tempo, &self.accuracy].map(|t| t.root.is_visible());
        self.tiles.set_visible(shown.iter().any(|&v| v));
        self.rules[0].set_visible(shown[0] && shown[1]);
        self.rules[1].set_visible((shown[0] || shown[1]) && shown[2]);

        clear(&self.status);
        self.status.set_visible(glance.status.is_some());
        if let Some(line) = &glance.status {
            self.status.append(
                &gtk::Label::builder()
                    .label(&line.outcome)
                    .xalign(0.0)
                    .css_classes(["title-3"])
                    .build(),
            );
            if !line.reason.is_empty() {
                self.status.append(&wrapped(&line.reason, &[]));
            }
        }

        clear(&self.small_print);
        let lines = [
            (None, small.rating.as_deref()),
            (Some(names::COMPARISON), small.comparison.as_deref()),
            (None, small.notice.as_deref()),
        ];
        for (name, text) in lines {
            if let Some(text) = text {
                let label = wrapped(text, &["caption", "dim-label"]);
                if let Some(name) = name {
                    label.set_widget_name(name);
                }
                self.small_print.append(&label);
            }
        }
        self.small_print
            .set_visible(self.small_print.first_child().is_some());
    }
}

/// Removes every child of `container`.
fn clear(container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

/// A left-aligned label that wraps.
fn wrapped(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .css_classes(classes.to_vec())
        .build()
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

/// One report of the side-by-side comparison: a heading, its versions and a few figures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportCard {
    pub heading: String,
    pub versions: String,
    pub rows: Vec<(String, String)>,
}

impl ReportCard {
    pub fn new(heading: String, record: &ReportRecord, report: &TakeReport) -> ReportCard {
        let counts = &report.counts;
        let mut rows = Vec::new();
        if let Some(offset) = report.tuning_offset_cents {
            let mut value = format::cents_text(offset);
            if counts.matched > 0 {
                value = format!("{value} · {}", format::n_label(counts.matched));
            }
            rows.push((tr("Tuning offset"), value));
        }
        rows.push((tr("Correct notes"), counts.correct.to_string()));
        rows.push((tr("Wrong-pitch notes"), counts.wrong_pitch.to_string()));
        rows.push((tr("Extra notes"), counts.extra.to_string()));
        rows.push((tr("Missed notes"), counts.missed.to_string()));
        ReportCard {
            heading,
            versions: version_line(report, &record.versions),
            rows,
        }
    }
}

/// The comparison of the latest report with the one before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AboutComparison {
    pub line: String,
    pub previous: ReportCard,
    pub latest: ReportCard,
}

/// An earlier report the dialog can open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviousReport {
    pub title: String,
    pub line: String,
    pub id: ReportId,
}

/// What the About dialog shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AboutData {
    /// The versions behind the report shown, or empty.
    pub versions: String,
    /// What the marks are measured against, for example the reference's name and version; or empty.
    pub reference: String,
    /// The score's review status at report time; or empty.
    pub review: String,
    /// What the report left out and why.
    pub left_out: Option<String>,
    pub comparison: Option<AboutComparison>,
    /// Earlier reports, oldest first.
    pub previous: Vec<PreviousReport>,
}

/// A row with a title and a right-aligned value.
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

fn card_widget(card: &ReportCard) -> gtk::Box {
    let widget = gtk::Box::new(gtk::Orientation::Vertical, 6);
    widget.append(&wrapped(&card.heading, &["heading"]));
    widget.append(&wrapped(&card.versions, &["caption", "dim-label"]));
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    for (title, value) in &card.rows {
        list.append(&value_row(title, value));
    }
    widget.append(&list);
    widget
}

/// The About this analysis dialog: versions, the comparison with the previous report and the
/// earlier reports. `open_report` runs with the id of the report the player picks; the dialog
/// closes first. Present it with `dialog.present(Some(&parent))`.
pub fn about_dialog(data: &AboutData, open_report: impl Fn(&ReportId) + 'static) -> adw::Dialog {
    let page = adw::PreferencesPage::new();
    let this_report: Vec<&str> = [
        data.versions.as_str(),
        data.reference.as_str(),
        data.review.as_str(),
        data.left_out.as_deref().unwrap_or_default(),
    ]
    .into_iter()
    .filter(|line| !line.is_empty())
    .collect();
    if !this_report.is_empty() {
        let group = adw::PreferencesGroup::builder()
            .title(tr("This report"))
            .build();
        for line in this_report {
            group.add(&value_row(line, ""));
        }
        page.add(&group);
    }
    if let Some(comparison) = &data.comparison {
        let group = adw::PreferencesGroup::builder()
            .title(tr("Compared with the previous report"))
            .build();
        group.add(&value_row(&comparison.line, ""));
        let flow = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .homogeneous(true)
            .min_children_per_line(1)
            .max_children_per_line(2)
            .column_spacing(12)
            .row_spacing(12)
            .margin_top(12)
            .build();
        flow.append(&card_widget(&comparison.previous));
        flow.append(&card_widget(&comparison.latest));
        group.add(&flow);
        page.add(&group);
    }

    let dialog = adw::Dialog::builder()
        .title(tr("About this analysis"))
        .content_width(560)
        .content_height(520)
        .build();
    if !data.previous.is_empty() {
        let group = adw::PreferencesGroup::builder()
            .title(tr("Previous reports"))
            .build();
        let open = std::rc::Rc::new(open_report);
        for report in &data.previous {
            let row = adw::ActionRow::builder()
                .title(&report.title)
                .subtitle(&report.line)
                .use_markup(false)
                .activatable(true)
                .build();
            row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
            let weak = dialog.downgrade();
            let (id, open) = (report.id.clone(), open.clone());
            row.connect_activated(move |_| {
                if let Some(dialog) = weak.upgrade() {
                    dialog.close();
                }
                open(&id);
            });
            group.add(&row);
        }
        page.add(&group);
    }
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&page));
    dialog.set_child(Some(&toolbar));
    dialog
}

/// The rows of one playing in the details, in order: the figure each shows.
const ROW_KINDS: [CellKind; 3] = [CellKind::Cents, CellKind::Onset, CellKind::Status];
/// The width in characters reserved for a playing's heading in the one-line version.
const HEADING_WIDTH_CHARS: i32 = 20;

/// One labelled figure: the label and the cell in a wrapping layout, so a narrow space puts the
/// label above the cell and the scale keeps its full length.
struct SlotRow {
    root: gtk::Box,
    label: gtk::Label,
    holder: gtk::Overlay,
    value: std::cell::RefCell<Option<gtk::Widget>>,
    size: GaugeSize,
}

impl SlotRow {
    fn new(label: &str, kind: CellKind, size: GaugeSize, labels: &gtk::SizeGroup) -> SlotRow {
        let label = gtk::Label::builder().label(label).xalign(0.0).build();
        labels.add_widget(&label);
        // The blank cell is the main child, so the holder is as large as the largest cell and
        // never changes size when a value comes or goes.
        let holder = gtk::Overlay::builder()
            .child(&blank_cell(kind, size))
            .halign(gtk::Align::Start)
            .valign(gtk::Align::Center)
            .build();
        let root = wrap_box(12, 2);
        root.set_halign(gtk::Align::Start);
        root.add_css_class(ROW_CLASS);
        root.append(&label);
        root.append(&holder);
        SlotRow {
            root,
            label,
            holder,
            value: std::cell::RefCell::new(None),
            size,
        }
    }

    /// Shows `cell`, or blanks the row: the cell and the label fade, nothing is announced and
    /// nothing takes focus.
    fn set(&self, cell: Option<&FigureCell>) {
        if let Some(old) = self.value.take() {
            self.holder.remove_overlay(&old);
        }
        let shown = cell.is_some();
        if let Some(cell) = cell {
            let widget = figure_cell(cell, self.size);
            widget.set_halign(gtk::Align::Start);
            self.holder.add_overlay(&widget);
            *self.value.borrow_mut() = Some(widget);
        }
        self.label.set_opacity(if shown { 1.0 } else { 0.0 });
        self.label
            .update_state(&[gtk::accessible::State::Hidden(!shown)]);
    }
}

/// One playing of a note: a heading and the cents, onset and status rows.
struct Slot {
    heading: Option<gtk::Label>,
    rows: [SlotRow; 3],
}

/// The note details, built once per take from the most playings any note has. Selecting a note
/// only fills the values of its slots and blanks the rest, so no widget changes size or place.
#[derive(Clone)]
pub struct SlotStack {
    inner: std::rc::Rc<StackInner>,
}

struct StackInner {
    root: gtk::Widget,
    slots: Vec<Slot>,
    placeholder: Option<gtk::Label>,
}

impl SlotStack {
    /// The details of the side panel: `slots` playings, `visible_slots` of them in view before it
    /// scrolls. `labels` name the cents, onset and status rows.
    pub fn new_panel(slots: usize, visible_slots: usize, labels: &[String; 3]) -> SlotStack {
        let size_group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        let card = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["card"])
            .build();
        let built: Vec<Slot> = (0..slots.max(1))
            .map(|n| {
                if n > 0 {
                    card.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
                }
                let column = gtk::Box::builder()
                    .orientation(gtk::Orientation::Vertical)
                    .spacing(6)
                    .margin_start(12)
                    .margin_end(12)
                    .margin_top(10)
                    .margin_bottom(10)
                    .build();
                let slot = Slot::new(slots > 1, GaugeSize::Regular, labels, &size_group);
                if let Some(heading) = &slot.heading {
                    column.append(heading);
                }
                for row in &slot.rows {
                    column.append(&row.root);
                }
                card.append(&column);
                slot
            })
            .collect();
        let body: gtk::Widget = if built.len() > visible_slots.max(1) {
            // Past the cap the card scrolls inside the height of `visible_slots` playings.
            let scroller = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .propagate_natural_height(false)
                .child(&card)
                .build();
            let first = card.first_child();
            let rows = visible_slots.max(1) as i32;
            scroller.connect_map(move |scroller| {
                if let Some(first) = &first {
                    let (_, natural, _, _) = first.measure(gtk::Orientation::Vertical, -1);
                    scroller.set_min_content_height(natural * rows);
                    scroller.set_max_content_height(natural * rows);
                }
            });
            scroller.upcast()
        } else {
            card.clone().upcast()
        };
        let placeholder = gtk::Label::builder()
            .name(names::DETAILS_PLACEHOLDER)
            .label(tr("Select a note to see how it was played"))
            .wrap(true)
            .justify(gtk::Justification::Center)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .margin_start(18)
            .margin_end(18)
            .css_classes(["dim-label"])
            .can_target(false)
            .build();
        let overlay = gtk::Overlay::builder()
            .child(&body)
            .accessible_role(gtk::AccessibleRole::Group)
            .focusable(true)
            .build();
        overlay.add_overlay(&placeholder);
        SlotStack {
            inner: std::rc::Rc::new(StackInner {
                root: overlay.upcast(),
                slots: built,
                placeholder: Some(placeholder),
            }),
        }
    }

    /// The details of the one-line version: the same slots as the children of `line`, a
    /// [`wrap_box`] that wraps when the window is narrow.
    pub fn new_line(line: &gtk::Box, slots: usize, labels: &[String; 3]) -> SlotStack {
        let size_group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        while let Some(child) = line.first_child() {
            line.remove(&child);
        }
        let built: Vec<Slot> = (0..slots.max(1))
            .map(|_| {
                let slot = Slot::new(slots > 1, GaugeSize::Small, labels, &size_group);
                if let Some(heading) = &slot.heading {
                    heading.set_width_chars(HEADING_WIDTH_CHARS);
                    line.append(heading);
                }
                for row in &slot.rows {
                    line.append(&row.root);
                }
                slot
            })
            .collect();
        SlotStack {
            inner: std::rc::Rc::new(StackInner {
                root: line.clone().upcast(),
                slots: built,
                placeholder: None,
            }),
        }
    }

    /// The widget to put on the page.
    pub fn widget(&self) -> &gtk::Widget {
        &self.inner.root
    }

    /// How many playings the stack holds.
    pub fn slots(&self) -> usize {
        self.inner.slots.len()
    }

    /// Fills the slots with `playings`, each a heading and the cells of its cents, onset and
    /// status rows (none for a row that note has no figure for), and blanks the other slots.
    pub fn fill(&self, playings: &[Playing]) {
        for (n, slot) in self.inner.slots.iter().enumerate() {
            let playing = playings.get(n);
            if let Some(heading) = &slot.heading {
                heading.set_label(playing.map_or("", |p| p.heading.as_str()));
            }
            for (row, cell) in slot.rows.iter().zip([
                playing.and_then(|p| p.cells[0].as_ref()),
                playing.and_then(|p| p.cells[1].as_ref()),
                playing.and_then(|p| p.cells[2].as_ref()),
            ]) {
                row.set(cell);
            }
        }
        if let Some(placeholder) = &self.inner.placeholder {
            placeholder.set_visible(playings.is_empty());
        }
    }
}

/// What one slot shows: a heading (empty when the note was played once) and the cents, onset and
/// status cells.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playing {
    pub heading: String,
    pub cells: [Option<FigureCell>; 3],
}

impl Slot {
    fn new(headed: bool, size: GaugeSize, labels: &[String; 3], group: &gtk::SizeGroup) -> Slot {
        let heading = headed.then(|| {
            gtk::Label::builder()
                .xalign(0.0)
                .css_classes(["heading"])
                .build()
        });
        let rows = [0, 1, 2].map(|i| SlotRow::new(&labels[i], ROW_KINDS[i], size, group));
        Slot { heading, rows }
    }
}

/// The CSS class of a row's wrapping box, so tests and styles can find the rows.
pub const ROW_CLASS: &str = "figure-row";

/// A box that puts its children side by side and wraps the rest onto the next line when the width
/// runs out. No child is shortened before it wraps. Unlike a flow box it is no focus stop of its
/// own, so Tab goes straight to the figures.
pub fn wrap_box(column_spacing: i32, row_spacing: i32) -> gtk::Box {
    let container = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    use gtk4::subclass::prelude::ObjectSubclassIsExt;
    let layout: WrapLayout = glib::Object::new();
    layout.imp().column.set(column_spacing);
    layout.imp().row.set(row_spacing);
    container.set_layout_manager(Some(layout));
    container
}

glib::wrapper! {
    /// The layout of a [`wrap_box`].
    pub struct WrapLayout(ObjectSubclass<wrap_imp::WrapLayout>)
        @extends gtk::LayoutManager;
}

mod wrap_imp {
    use std::cell::Cell;

    use gtk4 as gtk;
    use gtk4::glib;
    use gtk4::prelude::*;
    use gtk4::subclass::prelude::*;

    use super::{wrap_items, wrap_lines};

    #[derive(Default)]
    pub struct WrapLayout {
        pub column: Cell<i32>,
        pub row: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for WrapLayout {
        const NAME: &'static str = "HindsightWrapLayout";
        type Type = super::WrapLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for WrapLayout {}

    impl LayoutManagerImpl for WrapLayout {
        fn request_mode(&self, _widget: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let (column, row) = (self.column.get(), self.row.get());
            let items = wrap_items(widget);
            if orientation == gtk::Orientation::Horizontal {
                let least = items.iter().map(|i| i.least).max().unwrap_or(0);
                let gaps = column * items.len().saturating_sub(1) as i32;
                let wanted = items.iter().map(|i| i.wanted).sum::<i32>() + gaps;
                return (least, wanted.max(least), -1, -1);
            }
            let width = if for_size < 0 { i32::MAX } else { for_size };
            let height: i32 = wrap_lines(&items, width, column)
                .iter()
                .map(|line| line.iter().map(|i| i.height_at(width)).max().unwrap_or(0))
                .enumerate()
                .map(|(n, h)| h + if n > 0 { row } else { 0 })
                .sum();
            (height, height, -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, _height: i32, _baseline: i32) {
            let (column, row) = (self.column.get(), self.row.get());
            let items = wrap_items(widget);
            let mut y = 0;
            for (n, line) in wrap_lines(&items, width, column).iter().enumerate() {
                let line_height = line.iter().map(|i| i.height_at(width)).max().unwrap_or(0);
                if n > 0 {
                    y += row;
                }
                let mut x = 0;
                for item in line {
                    let w = item.width_in(width);
                    let h = item.child.measure(gtk::Orientation::Vertical, w).1;
                    let at =
                        gtk::graphene::Point::new(x as f32, (y + (line_height - h) / 2) as f32);
                    item.child
                        .allocate(w, h, -1, Some(gtk::gsk::Transform::new().translate(&at)));
                    x += w + column;
                }
                y += line_height;
            }
        }
    }
}

/// A child of a [`wrap_box`] with the widths it asks for.
struct WrapItem {
    pub child: gtk::Widget,
    pub least: i32,
    pub wanted: i32,
}

impl WrapItem {
    /// The width the child gets in a line `width` wide: what it asks for, but never less than
    /// its least and never more than the line.
    pub fn width_in(&self, width: i32) -> i32 {
        self.wanted.min(width).max(self.least)
    }

    pub fn height_at(&self, width: i32) -> i32 {
        self.child
            .measure(gtk::Orientation::Vertical, self.width_in(width))
            .1
    }
}

fn wrap_items(widget: &gtk::Widget) -> Vec<WrapItem> {
    let mut items = Vec::new();
    let mut child = widget.first_child();
    while let Some(c) = child {
        if c.should_layout() {
            let (least, wanted, _, _) = c.measure(gtk::Orientation::Horizontal, -1);
            items.push(WrapItem {
                child: c.clone(),
                least,
                wanted,
            });
        }
        child = c.next_sibling();
    }
    items
}

/// The items split into lines of at most `width`, a line taking at least one item.
fn wrap_lines(items: &[WrapItem], width: i32, column_spacing: i32) -> Vec<Vec<&WrapItem>> {
    let mut lines: Vec<Vec<&WrapItem>> = Vec::new();
    let mut used = 0;
    for item in items {
        let w = item.width_in(width);
        match lines.last_mut() {
            Some(line) if used + column_spacing + w <= width => {
                line.push(item);
                used += column_spacing + w;
            }
            _ => {
                lines.push(vec![item]);
                used = w;
            }
        }
    }
    lines
}
