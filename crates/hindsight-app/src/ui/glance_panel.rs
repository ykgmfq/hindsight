//! The take page's side panel: three tiles, the small print, the About this analysis button and
//! a host for the selected note's details, plus the About dialog.
//!
//! Usage: add [`GlancePanel::widget`] as the sidebar of the page's split view, call
//! [`GlancePanel::update`] on every refresh with the [`Glance`] of the report and the
//! [`SmallPrint`] facts, put the note details into [`GlancePanel::details_host`] and open
//! [`about_dialog`] from the handler given to [`GlancePanel::connect_about`]. The panel reads no
//! report itself, so the gate's verdict reaches it only through an empty [`Glance`].

use gtk4 as gtk;
use gtk4::prelude::*;
use hindsight_core::{ReportId, TakeReport, Versions};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::session::ReportRecord;
use hindsight_app::present::compare::{ComparisonOutcome, ReportComparison};
use hindsight_app::present::format;
use hindsight_app::present::glance::Glance;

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
    placeholder: gtk::Label,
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
        let placeholder = gtk::Label::builder()
            .name(names::DETAILS_PLACEHOLDER)
            .label(tr("Select a note to see its exact figures"))
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label"])
            .build();
        let details = gtk::Box::builder()
            .name(names::DETAILS_HOST)
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();
        details.append(&placeholder);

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
            placeholder,
        }
    }

    /// The widget to use as the split view's sidebar.
    pub fn widget(&self) -> &gtk::ScrolledWindow {
        &self.root
    }

    /// The box the take page puts the selected note's details into.
    pub fn details_host(&self) -> &gtk::Box {
        &self.details
    }

    /// Shows or hides "Select a note to see its exact figures", which stands where the details go
    /// while no note is selected.
    pub fn set_placeholder_visible(&self, visible: bool) {
        self.placeholder.set_visible(visible);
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
