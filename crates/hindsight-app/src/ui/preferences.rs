//! The Preferences dialog. All settings live in the session, so no GSettings schema is
//! involved and the dialog works while no score is loaded.

use std::cell::Cell;
use std::rc::Rc;

use gtk4 as gtk;
use libadwaita as adw;
use libadwaita::prelude::*;

use hindsight_app::present::symbols::{CentsRange, OnsetRange};

use crate::i18n::tr;
use crate::session::Session;

/// Widget names, so tests can find widgets by name.
pub mod names {
    pub const DIALOG: &str = "preferences-dialog";
    pub const EAR_TRAINING: &str = "ear-training-switch";
    pub const MILLISECONDS: &str = "milliseconds-switch";
    pub const CENTS_RANGE: &str = "cents-range-row";
    pub const ONSET_RANGE: &str = "onset-range-row";
}

/// The cents ranges in the order the row offers them.
const CENTS_RANGES: [CentsRange; 3] = [CentsRange::Narrow, CentsRange::Normal, CentsRange::Wide];

/// The onset ranges in the order the row offers them; there is no wide one.
const ONSET_RANGES: [OnsetRange; 2] = [OnsetRange::Narrow, OnsetRange::Normal];

/// A combo row that offers `options` and starts at `selected`.
fn combo_row(
    name: &str,
    title: String,
    subtitle: String,
    options: &[String],
    selected: usize,
) -> adw::ComboRow {
    let options: Vec<&str> = options.iter().map(String::as_str).collect();
    adw::ComboRow::builder()
        .name(name)
        .title(title)
        .subtitle(subtitle)
        .model(&gtk::StringList::new(&options))
        .selected(selected as u32)
        .build()
}

/// The dialog, not yet shown. The switch starts at the session's current setting.
pub fn build(session: &Rc<Session>) -> adw::PreferencesDialog {
    build_with(session, || {})
}

/// Like [`build`]; `on_changed` runs after the session accepted a new setting.
pub fn build_with(
    session: &Rc<Session>,
    on_changed: impl Fn() + 'static,
) -> adw::PreferencesDialog {
    let current = session.ear_training();

    let switch = adw::SwitchRow::builder()
        .name(names::EAR_TRAINING)
        .title(tr("Rate takes before seeing the report"))
        .subtitle(tr(
            "Hide a take's report until you have rated your own playing.",
        ))
        .active(current)
        .build();

    let milliseconds = adw::SwitchRow::builder()
        .name(names::MILLISECONDS)
        .title(tr("Show milliseconds beside note fractions"))
        .subtitle(tr(
            "Add the milliseconds to each onset's tooltip and to the Overview.",
        ))
        .active(session.show_milliseconds())
        .build();
    {
        let session = session.clone();
        milliseconds.connect_active_notify(move |row| {
            session.set_show_milliseconds(row.is_active());
        });
    }

    let cents = combo_row(
        names::CENTS_RANGE,
        tr("Cents scale range"),
        tr("The outermost value of the scale: 25, 50 or 100 cents either way."),
        &[tr("Narrow"), tr("Normal"), tr("Wide")],
        CENTS_RANGES
            .iter()
            .position(|r| *r == session.cents_range())
            .unwrap_or(1),
    );
    {
        let session = session.clone();
        cents.connect_selected_notify(move |row| {
            if let Some(range) = CENTS_RANGES.get(row.selected() as usize) {
                session.set_cents_range(*range);
            }
        });
    }

    let onset = combo_row(
        names::ONSET_RANGE,
        tr("Onset scale range"),
        tr("The outermost value of the scale: 1/8 or 1/4 note either way."),
        &[tr("Narrow"), tr("Normal")],
        ONSET_RANGES
            .iter()
            .position(|r| *r == session.onset_range())
            .unwrap_or(1),
    );
    {
        let session = session.clone();
        onset.connect_selected_notify(move |row| {
            if let Some(range) = ONSET_RANGES.get(row.selected() as usize) {
                session.set_onset_range(*range);
            }
        });
    }

    let group = adw::PreferencesGroup::new();
    group.add(&switch);
    group.add(&milliseconds);
    group.add(&cents);
    group.add(&onset);
    let page = adw::PreferencesPage::new();
    page.add(&group);

    let dialog = adw::PreferencesDialog::builder()
        .name(names::DIALOG)
        .title(tr("Preferences"))
        .search_enabled(false)
        .build();
    dialog.add(&page);

    // Reverting a refused change must not apply it again.
    let reverting = Rc::new(Cell::new(false));
    let session = session.clone();
    let weak = dialog.downgrade();
    switch.connect_active_notify(move |switch| {
        if reverting.get() {
            return;
        }
        let wanted = switch.is_active();
        if session.set_ear_training(wanted).is_ok() {
            on_changed();
        } else {
            reverting.set(true);
            switch.set_active(!wanted);
            reverting.set(false);
            if let Some(dialog) = weak.upgrade() {
                dialog.add_toast(adw::Toast::new(&tr("The setting could not be changed.")));
            }
        }
    });
    dialog
}

/// Builds the dialog and shows it over `parent`.
pub fn present(parent: &impl IsA<gtk::Widget>, session: &Rc<Session>) -> adw::PreferencesDialog {
    present_with(parent, session, || {})
}

/// Like [`present`], with the callback of [`build_with`].
pub fn present_with(
    parent: &impl IsA<gtk::Widget>,
    session: &Rc<Session>,
    on_changed: impl Fn() + 'static,
) -> adw::PreferencesDialog {
    let dialog = build_with(session, on_changed);
    dialog.present(Some(parent));
    dialog
}
