//! The Notes table: every analysed note of a take report as one row per occurrence, with the
//! values the note details panel shows. It is the screen-reader equivalent of the canvas, and
//! its selection is kept in step with the canvas by the page that holds both.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;
use hindsight_core::{MatchStatus, ReportNote, TakeReport};

use crate::i18n::tr;
use hindsight_app::present::format;

/// Widget names, so tests can find widgets by name.
pub mod names {
    pub const TABLE: &str = "notes-table";
}

const MISSING: &str = "\u{2013}";

/// A deviation of a note that may have none.
fn or_missing(v: Option<f64>, f: fn(f64) -> String) -> String {
    v.map_or_else(|| MISSING.to_string(), f)
}

/// The translated match status of a note.
pub fn status_text(status: MatchStatus) -> String {
    match status {
        MatchStatus::Correct => tr("Correct"),
        MatchStatus::WrongPitch => tr("Wrong pitch"),
    }
}

/// Which pass and attempt a note was played in.
pub fn occurrence_text(note: &ReportNote) -> String {
    tr("Pass {pass} · Attempt {attempt}")
        .replace("{pass}", &note.pass.to_string())
        .replace("{attempt}", &note.attempt.to_string())
}

/// The pitch deviation as the details panel shows it.
pub fn cents_text(note: &ReportNote) -> String {
    or_missing(note.deviation_cents, format::cents)
}

/// The onset deviation as the details panel shows it.
pub fn ms_text(note: &ReportNote) -> String {
    or_missing(note.onset_deviation_ms, format::ms)
}

/// The cells of one row, in column order.
fn cells(note: &ReportNote) -> [String; COLUMNS.len()] {
    [
        note.pitch.clone(),
        note.measure_number.clone(),
        note.beat.to_string(),
        note.string
            .map_or_else(|| MISSING.to_string(), |s| s.to_string()),
        note.position
            .as_deref()
            .map_or_else(|| MISSING.to_string(), format::position_words),
        cents_text(note),
        ms_text(note),
        status_text(note.status),
        occurrence_text(note),
    ]
}

/// A column's title and whether its values are right-aligned numbers.
struct Column {
    title: fn() -> String,
    numeric: bool,
}

const COLUMNS: [Column; 9] = [
    Column {
        title: || tr("Pitch"),
        numeric: false,
    },
    Column {
        title: || tr("Measure"),
        numeric: true,
    },
    Column {
        title: || tr("Beat"),
        numeric: true,
    },
    Column {
        title: || tr("String"),
        numeric: true,
    },
    Column {
        title: || tr("Position"),
        numeric: false,
    },
    Column {
        title: || tr("Cents"),
        numeric: true,
    },
    Column {
        title: || tr("ms"),
        numeric: true,
    },
    Column {
        title: || tr("Status"),
        numeric: false,
    },
    Column {
        title: || tr("Occurrence"),
        numeric: false,
    },
];

/// One played occurrence of a note, with its cell texts.
struct Row {
    note_id: String,
    pass: usize,
    attempt: usize,
    cells: [String; COLUMNS.len()],
}

/// A callback that gets the id of the note the player selected.
type Handler = Box<dyn Fn(&str)>;

/// A `GtkColumnView` of a take report's notes. Clones share the widgets.
#[derive(Clone)]
pub struct NotesTable {
    scroller: gtk::ScrolledWindow,
    view: gtk::ColumnView,
    store: gtk::gio::ListStore,
    selection: gtk::SingleSelection,
    handlers: Rc<RefCell<Vec<Handler>>>,
    /// Set while the table changes its own selection, so only the player's choice is reported.
    quiet: Rc<Cell<bool>>,
}

impl Default for NotesTable {
    fn default() -> Self {
        NotesTable::new()
    }
}

impl NotesTable {
    /// An empty table.
    pub fn new() -> NotesTable {
        let store = gtk::gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::builder()
            .model(&store)
            .autoselect(false)
            .can_unselect(true)
            .build();
        let view = gtk::ColumnView::builder()
            .name(names::TABLE)
            .model(&selection)
            .reorderable(false)
            .show_row_separators(true)
            .build();
        view.update_property(&[
            gtk::accessible::Property::Label(&tr("Notes")),
            gtk::accessible::Property::Description(&tr(
                "Every analysed note with its deviations, as in the note details",
            )),
        ]);
        for (index, column) in COLUMNS.iter().enumerate() {
            view.append_column(&make_column(index, column));
        }
        shrink_titles(&view);

        let scroller = gtk::ScrolledWindow::builder()
            .child(&view)
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();

        let table = NotesTable {
            scroller,
            view,
            store,
            selection,
            handlers: Rc::default(),
            quiet: Rc::default(),
        };
        let weak = table.clone();
        table.selection.connect_selected_notify(move |_| {
            if !weak.quiet.get()
                && let Some(id) = weak.selected_note()
            {
                for handler in weak.handlers.borrow().iter() {
                    handler(&id);
                }
            }
        });
        table
    }

    /// The scrolled window to put into a container.
    pub fn widget(&self) -> &gtk::ScrolledWindow {
        &self.scroller
    }

    /// The column view inside the scrolled window.
    pub fn column_view(&self) -> &gtk::ColumnView {
        &self.view
    }

    /// Replaces the rows with the notes of `report`, one per occurrence in report order. The
    /// selected note stays selected when the new report has it. This does not call the handlers.
    pub fn set_report(&self, report: &TakeReport) {
        let keep = self.selected_note();
        let rows: Vec<glib::BoxedAnyObject> = report
            .notes
            .iter()
            .map(|n| {
                glib::BoxedAnyObject::new(Row {
                    note_id: n.note_id.clone(),
                    pass: n.pass,
                    attempt: n.attempt,
                    cells: cells(n),
                })
            })
            .collect();
        self.quiet.set(true);
        self.store.splice(0, self.store.n_items(), &rows);
        self.quiet.set(false);
        if let Some(id) = keep {
            self.select_note(&id);
        }
    }

    /// Removes every row without calling the handlers.
    pub fn clear(&self) {
        self.quiet.set(true);
        self.store.remove_all();
        self.quiet.set(false);
    }

    /// The number of rows.
    pub fn n_rows(&self) -> u32 {
        self.store.n_items()
    }

    /// The text of every cell of a row, in column order.
    pub fn row_cells(&self, position: u32) -> Option<Vec<String>> {
        let item = self
            .store
            .item(position)?
            .downcast::<glib::BoxedAnyObject>()
            .ok()?;
        Some(item.borrow::<Row>().cells.to_vec())
    }

    /// The column titles in order.
    pub fn column_titles() -> Vec<String> {
        COLUMNS.iter().map(|c| (c.title)()).collect()
    }

    /// Selects and scrolls to the latest occurrence of `note_id`, as the canvas shows by
    /// default. False when the report has no such note. This does not call the handlers.
    pub fn select_note(&self, note_id: &str) -> bool {
        let latest = (0..self.store.n_items())
            .filter_map(|i| {
                Some((
                    i,
                    self.store
                        .item(i)?
                        .downcast::<glib::BoxedAnyObject>()
                        .ok()?,
                ))
            })
            .filter(|(_, row)| row.borrow::<Row>().note_id == note_id)
            .max_by_key(|(_, row)| {
                let row = row.borrow::<Row>();
                (row.pass, row.attempt)
            })
            .map(|(i, _)| i);
        let Some(position) = latest else {
            return false;
        };
        self.quiet.set(true);
        self.selection.set_selected(position);
        self.quiet.set(false);
        self.view
            .scroll_to(position, None, gtk::ListScrollFlags::NONE, None);
        true
    }

    /// Clears the selection without calling the handlers.
    pub fn clear_selection(&self) {
        self.quiet.set(true);
        self.selection.unselect_all();
        self.quiet.set(false);
    }

    /// The note id of the selected row.
    pub fn selected_note(&self) -> Option<String> {
        let item = self.selection.selected_item()?;
        let row = item.downcast::<glib::BoxedAnyObject>().ok()?;
        Some(row.borrow::<Row>().note_id.clone())
    }

    /// Calls `f` with the note id when the player selects a row. Not called for changes made
    /// through this API.
    pub fn connect_note_selected(&self, f: impl Fn(&str) + 'static) {
        self.handlers.borrow_mut().push(Box::new(f));
    }
}

/// The view column that shows cell `index` of every row.
fn make_column(index: usize, column: &Column) -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    let numeric = column.numeric;
    factory.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let label = gtk::Label::builder()
            .xalign(if numeric { 1.0 } else { 0.0 })
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        if numeric {
            label.add_css_class("numeric");
        }
        item.set_child(Some(&label));
    });
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let (Some(label), Some(row)) = (
            item.child().and_downcast::<gtk::Label>(),
            item.item().and_downcast::<glib::BoxedAnyObject>(),
        ) else {
            return;
        };
        let text = &row.borrow::<Row>().cells[index];
        label.set_label(text);
        // A narrow window gives a column a few characters.
        label.set_tooltip_text(Some(text));
    });

    let result = gtk::ColumnViewColumn::new(Some(&(column.title)()), Some(factory));
    result.set_expand(true);
    result.set_resizable(true);
    result
}

/// Column titles keep their full width by default, which makes the table wider than a narrow
/// window; cut them instead and keep the full title as the tooltip.
fn shrink_titles(view: &gtk::ColumnView) {
    let mut pending = vec![view.clone().upcast::<gtk::Widget>()];
    while let Some(widget) = pending.pop() {
        if let Some(label) = widget.downcast_ref::<gtk::Label>()
            && widget.ancestor(gtk::ListView::static_type()).is_none()
            && widget.parent().is_some_and(|p| {
                p.parent()
                    .is_some_and(|t| t.type_().name() == "GtkColumnViewTitle")
            })
        {
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label.set_tooltip_text(Some(&label.label()));
        }
        let mut child = widget.first_child();
        while let Some(c) = child {
            pending.push(c.clone());
            child = c.next_sibling();
        }
    }
}
