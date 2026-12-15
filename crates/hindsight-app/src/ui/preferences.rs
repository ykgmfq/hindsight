//! The Preferences dialog. The one setting lives in the engine for the session, so no GSettings
//! schema is involved.

use std::cell::Cell;
use std::rc::Rc;

use gtk4 as gtk;
use hindsight_core::{Engine, SettingsUpdate};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;

/// Widget names, so tests can find widgets by name.
pub mod names {
    pub const DIALOG: &str = "preferences-dialog";
    pub const EAR_TRAINING: &str = "ear-training-switch";
}

/// The dialog, not yet shown. The switch starts at the engine's current setting.
pub fn build(engine: &Engine) -> adw::PreferencesDialog {
    build_with(engine, || {})
}

/// Like [`build`]; `on_changed` runs after the engine accepted a new setting.
pub fn build_with(engine: &Engine, on_changed: impl Fn() + 'static) -> adw::PreferencesDialog {
    let current = engine
        .settings()
        .map(|s| s.ear_training_enabled)
        .unwrap_or(false);

    let switch = adw::SwitchRow::builder()
        .name(names::EAR_TRAINING)
        .title(tr("Rate takes before seeing the report"))
        .subtitle(tr(
            "Hide a take's report until you have rated your own playing.",
        ))
        .active(current)
        .build();

    let group = adw::PreferencesGroup::new();
    group.add(&switch);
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
    let engine = engine.clone();
    let weak = dialog.downgrade();
    switch.connect_active_notify(move |switch| {
        if reverting.get() {
            return;
        }
        let wanted = switch.is_active();
        let update = SettingsUpdate {
            ear_training_enabled: Some(wanted),
        };
        if engine.set_settings(update).is_ok() {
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
pub fn present(parent: &impl IsA<gtk::Widget>, engine: &Engine) -> adw::PreferencesDialog {
    present_with(parent, engine, || {})
}

/// Like [`present`], with the callback of [`build_with`].
pub fn present_with(
    parent: &impl IsA<gtk::Widget>,
    engine: &Engine,
    on_changed: impl Fn() + 'static,
) -> adw::PreferencesDialog {
    let dialog = build_with(engine, on_changed);
    dialog.present(Some(parent));
    dialog
}
