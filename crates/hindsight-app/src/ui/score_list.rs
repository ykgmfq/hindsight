//! The sidebar list of scores: title, provenance, review status and an "inconsistent" badge.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4 as gtk;
use hindsight_core::{ProvenanceKind, ReviewStatus, ScoreId, ScoreSummary};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::ui::window::names;

/// The translated name of a review status.
pub fn review_status_words(status: ReviewStatus) -> String {
    match status {
        ReviewStatus::Unreviewed => tr("Unreviewed"),
        ReviewStatus::Checked => tr("Checked"),
        ReviewStatus::Corrected => tr("Corrected"),
    }
}

/// The translated name of a score's origin.
pub fn provenance_words(kind: ProvenanceKind) -> String {
    match kind {
        ProvenanceKind::HandAuthored => tr("Written by hand"),
        ProvenanceKind::PublisherMusicxml => tr("Publisher MusicXML"),
        ProvenanceKind::Omr => tr("Optical music recognition"),
    }
}

/// The translated label of a score that fails the time-signature check.
pub fn inconsistent_words() -> String {
    tr("Inconsistent")
}

/// A small label for a row; `css` picks its colour class.
fn badge(text: &str, css: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .valign(gtk::Align::Center)
        .css_classes(["caption-heading", css])
        .build()
}

/// What a row says, for its accessible description.
fn summary_words(score: &ScoreSummary) -> String {
    let mut parts = vec![
        score.title.clone(),
        provenance_words(score.provenance.kind),
        review_status_words(score.review_status),
    ];
    if !score.consistency.consistent {
        parts.push(inconsistent_words());
    }
    parts.join(", ")
}

/// The sidebar row of one score.
fn row_for(score: &ScoreSummary) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(glib::markup_escape_text(&score.title))
        .subtitle(provenance_words(score.provenance.kind))
        .title_lines(2)
        .activatable(true)
        .build();
    let css = match score.review_status {
        ReviewStatus::Unreviewed => "warning",
        ReviewStatus::Checked | ReviewStatus::Corrected => "success",
    };
    row.add_suffix(&badge(&review_status_words(score.review_status), css));
    if !score.consistency.consistent {
        row.add_suffix(&badge(&inconsistent_words(), "error"));
    }
    row.upcast_ref::<gtk::ListBoxRow>()
        .update_property(&[gtk::accessible::Property::Description(&summary_words(
            score,
        ))]);
    row
}

/// A callback of [`ScoreList::connect_selected`].
type Listener = Rc<dyn Fn(Option<ScoreId>)>;

/// The list widget and what the rows stand for, shared by every clone of [`ScoreList`].
struct State {
    list: gtk::ListBox,
    ids: RefCell<Vec<ScoreId>>,
    rebuilding: Cell<bool>,
    listeners: RefCell<Vec<Listener>>,
}

/// The list of scores. Clones share the widget.
#[derive(Clone)]
pub struct ScoreList {
    state: Rc<State>,
}

impl Default for ScoreList {
    fn default() -> Self {
        ScoreList::new()
    }
}

impl ScoreList {
    /// An empty list.
    pub fn new() -> ScoreList {
        let list = gtk::ListBox::builder()
            .name(names::SCORE_LIST)
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["navigation-sidebar"])
            .build();
        let state = Rc::new(State {
            list,
            ids: RefCell::new(Vec::new()),
            rebuilding: Cell::new(false),
            listeners: RefCell::new(Vec::new()),
        });
        let weak = Rc::downgrade(&state);
        state.list.connect_row_selected(move |_, row| {
            let Some(state) = weak.upgrade() else { return };
            if state.rebuilding.get() {
                return;
            }
            let selected = row.and_then(|r| state.ids.borrow().get(r.index() as usize).cloned());
            let listeners: Vec<_> = state.listeners.borrow().clone();
            for listener in listeners {
                listener(selected.clone());
            }
        });
        ScoreList { state }
    }

    /// The list box to put into a container.
    pub fn widget(&self) -> &gtk::ListBox {
        &self.state.list
    }

    /// Replaces the rows. The selected score stays selected if it is still there, and no
    /// selection is emitted for the rebuild.
    pub fn set_scores(&self, scores: &[ScoreSummary]) {
        let state = &self.state;
        let keep = self.selected();
        state.rebuilding.set(true);
        state.list.remove_all();
        for score in scores {
            state.list.append(&row_for(score));
        }
        *state.ids.borrow_mut() = scores.iter().map(|s| s.id.clone()).collect();
        if let Some(id) = keep {
            self.select_row(&id);
        }
        state.rebuilding.set(false);
    }

    /// The selected score, if any.
    pub fn selected(&self) -> Option<ScoreId> {
        let row = self.state.list.selected_row()?;
        self.state.ids.borrow().get(row.index() as usize).cloned()
    }

    /// Selects the score's row and emits the selection.
    pub fn select(&self, id: &ScoreId) {
        self.select_row(id);
    }

    /// Selects the score's row, if it is listed.
    fn select_row(&self, id: &ScoreId) {
        let index = self.state.ids.borrow().iter().position(|i| i == id);
        if let Some(row) = index.and_then(|i| self.state.list.row_at_index(i as i32)) {
            self.state.list.select_row(Some(&row));
        }
    }

    /// The number of listed scores.
    pub fn len(&self) -> usize {
        self.state.ids.borrow().len()
    }

    /// Whether no score is listed.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `callback` gets the selected score, or `None` when the selection is cleared.
    pub fn connect_selected(&self, callback: impl Fn(Option<ScoreId>) + 'static) {
        self.state.listeners.borrow_mut().push(Rc::new(callback));
    }
}
