//! The recording bar under the Score view and the recording page that replaces the views in a
//! narrow window. They show the word, the elapsed time, the limit stated once, **Stop** and
//! **Discard**, and nothing derived from the audio (FR-003).

use std::cell::Cell;
use std::rc::Rc;

use gtk4 as gtk;
use libadwaita::prelude::*;

use crate::i18n::tr;
use hindsight_app::present::recording::{
    RecordingPhase, bar_word, discard_label, elapsed_text, limit_text, state_sentence, stop_label,
};

/// Widget names, so tests can find widgets by name.
pub mod names {
    pub const BAR: &str = "recording-bar";
    pub const PAGE: &str = "recording-page";
    pub const WORD: &str = "recording-word";
    pub const ELAPSED: &str = "recording-elapsed";
    pub const LIMIT: &str = "recording-limit";
    pub const STOP: &str = "recording-stop";
    pub const DISCARD: &str = "recording-discard";
}

/// Which of the two presentations a view is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    Bar,
    Page,
}

struct Inner {
    root: gtk::Box,
    word: gtk::Label,
    elapsed: gtk::Label,
    limit: gtk::Label,
    stop: gtk::Button,
    discard: gtk::Button,
    phase: Cell<RecordingPhase>,
    limit_seconds: Cell<u32>,
}

/// The bar or the page. Clones share the widgets.
#[derive(Clone)]
pub struct RecordingView {
    inner: Rc<Inner>,
}

impl RecordingView {
    /// The bottom bar of a wide window, in the Recording phase at 0:00.
    pub fn bar() -> RecordingView {
        RecordingView::new(Layout::Bar)
    }

    /// The page of a narrow window, in the Recording phase at 0:00.
    pub fn page() -> RecordingView {
        RecordingView::new(Layout::Page)
    }

    fn new(layout: Layout) -> RecordingView {
        let page = layout == Layout::Page;
        let word = gtk::Label::builder()
            .name(names::WORD)
            .css_classes([if page { "title-2" } else { "heading" }])
            .build();
        // The time is read when the player looks at it; nothing announces it as it changes.
        let elapsed = gtk::Label::builder()
            .name(names::ELAPSED)
            .css_classes([if page { "title-1" } else { "heading" }, "numeric"])
            .build();
        let limit = gtk::Label::builder()
            .name(names::LIMIT)
            .css_classes(["dim-label"])
            .build();
        let stop = gtk::Button::builder()
            .name(names::STOP)
            .label(stop_label())
            .css_classes(["suggested-action"])
            .build();
        let discard = gtk::Button::builder()
            .name(names::DISCARD)
            .label(discard_label())
            .build();
        stop.update_property(&[gtk::accessible::Property::Description(&tr(
            "Stops the recording and asks where to save it",
        ))]);
        discard.update_property(&[gtk::accessible::Property::Description(&tr(
            "Throws the recording away after asking",
        ))]);
        let root = if page {
            let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            buttons.set_halign(gtk::Align::Center);
            for button in [&discard, &stop] {
                button.add_css_class("pill");
                buttons.append(button);
            }
            let root = gtk::Box::builder()
                .name(names::PAGE)
                .orientation(gtk::Orientation::Vertical)
                .spacing(12)
                .valign(gtk::Align::Center)
                .halign(gtk::Align::Center)
                .accessible_role(gtk::AccessibleRole::Group)
                .build();
            for child in [
                word.upcast_ref::<gtk::Widget>(),
                elapsed.upcast_ref(),
                limit.upcast_ref(),
                buttons.upcast_ref(),
            ] {
                root.append(child);
            }
            root
        } else {
            let spacer = gtk::Box::builder().hexpand(true).build();
            let root = gtk::Box::builder()
                .name(names::BAR)
                .orientation(gtk::Orientation::Horizontal)
                .spacing(12)
                .margin_top(6)
                .margin_bottom(6)
                .margin_start(12)
                .margin_end(12)
                .accessible_role(gtk::AccessibleRole::Group)
                .build();
            for child in [
                word.upcast_ref::<gtk::Widget>(),
                elapsed.upcast_ref(),
                limit.upcast_ref(),
                spacer.upcast_ref(),
                discard.upcast_ref(),
                stop.upcast_ref(),
            ] {
                root.append(child);
            }
            root
        };
        let view = RecordingView {
            inner: Rc::new(Inner {
                root,
                word,
                elapsed,
                limit,
                stop,
                discard,
                phase: Cell::new(RecordingPhase::Recording),
                limit_seconds: Cell::new(0),
            }),
        };
        view.set_elapsed(0);
        view.apply_phase();
        view
    }

    /// The widget to put in a container.
    pub fn widget(&self) -> &gtk::Box {
        &self.inner.root
    }

    /// The word, the buttons and the accessible description follow `phase`. Only a change of
    /// phase touches the accessible description, never the passing seconds (FR-030).
    pub fn set_phase(&self, phase: RecordingPhase) {
        if self.inner.phase.replace(phase) != phase {
            self.apply_phase();
        }
    }

    pub fn phase(&self) -> RecordingPhase {
        self.inner.phase.get()
    }

    fn apply_phase(&self) {
        let inner = &self.inner;
        let phase = inner.phase.get();
        inner.word.set_label(&bar_word(phase));
        inner.stop.set_sensitive(phase == RecordingPhase::Recording);
        inner.discard.set_sensitive(matches!(
            phase,
            RecordingPhase::Recording | RecordingPhase::Stopped | RecordingPhase::LimitReached
        ));
        inner.root.update_property(&[
            gtk::accessible::Property::Label(&bar_word(phase)),
            gtk::accessible::Property::Description(&state_sentence(
                phase,
                inner.limit_seconds.get(),
            )),
        ]);
    }

    /// Shows whole elapsed seconds as `m:ss`.
    pub fn set_elapsed(&self, seconds: u64) {
        let text = elapsed_text(seconds);
        if self.inner.elapsed.label() != text {
            self.inner.elapsed.set_label(&text);
        }
    }

    /// States the limit once, as "up to 30 minutes".
    pub fn set_limit(&self, seconds: u32) {
        let inner = &self.inner;
        if inner.limit_seconds.replace(seconds) != seconds {
            inner.limit.set_label(&limit_text(seconds));
            self.apply_phase();
        }
    }

    /// Runs `f` when **Stop** is pressed.
    pub fn connect_stop(&self, f: impl Fn() + 'static) {
        self.inner.stop.connect_clicked(move |_| f());
    }

    /// Runs `f` when **Discard** is pressed.
    pub fn connect_discard(&self, f: impl Fn() + 'static) {
        self.inner.discard.connect_clicked(move |_| f());
    }

    pub fn stop_button(&self) -> &gtk::Button {
        &self.inner.stop
    }

    pub fn discard_button(&self) -> &gtk::Button {
        &self.inner.discard
    }

    pub fn word_label(&self) -> &gtk::Label {
        &self.inner.word
    }

    pub fn elapsed_label(&self) -> &gtk::Label {
        &self.inner.elapsed
    }

    pub fn limit_label(&self) -> &gtk::Label {
        &self.inner.limit
    }
}
