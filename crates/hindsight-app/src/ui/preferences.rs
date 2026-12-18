//! The Preferences dialog. Both settings live in the session, so no GSettings schema is
//! involved and the dialog works while no score is loaded.

use std::cell::Cell;
use std::rc::Rc;

use gtk4 as gtk;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::session::Session;

/// Widget names, so tests can find widgets by name.
pub mod names {
    pub const DIALOG: &str = "preferences-dialog";
    pub const EAR_TRAINING: &str = "ear-training-switch";
    pub const MILLISECONDS: &str = "milliseconds-switch";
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
            "Add the onset in milliseconds under each fraction of a note.",
        ))
        .active(session.show_milliseconds())
        .build();
    {
        let session = session.clone();
        milliseconds.connect_active_notify(move |row| {
            session.set_show_milliseconds(row.is_active());
        });
    }

    let group = adw::PreferencesGroup::new();
    group.add(&switch);
    group.add(&milliseconds);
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
