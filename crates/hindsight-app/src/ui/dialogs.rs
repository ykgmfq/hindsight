//! The import and review dialogs. Each has a builder that returns the dialog with its controls,
//! and an async function that shows it and returns the player's choice.

use gtk4 as gtk;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::session::PartChoice;
use hindsight_app::present::loss::{LossSummary, replace_button, replace_heading};

const IMPORT: &str = "import";
const CANCEL: &str = "cancel";
const APPLY: &str = "apply";
const QUIT: &str = "quit";
const REPLACE: &str = "replace";
const CLOSE: &str = "close";
const KEEP: &str = "keep";
const DISCARD: &str = "discard";
const OK: &str = "ok";

/// The vertical box that holds a dialog's controls.
fn column() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .build()
}

/// Choose Part: a radio list of the parts the engine cannot choose between.
pub struct PartDialog {
    pub dialog: adw::AlertDialog,
    parts: Vec<(gtk::CheckButton, String)>,
}

impl PartDialog {
    /// The dialog for `parts`, with the first part chosen.
    pub fn new(parts: &[PartChoice]) -> PartDialog {
        let dialog = adw::AlertDialog::new(
            Some(&tr("Which part should be used?")),
            Some(&tr(
                "None of the parts in this score can be identified as the cello.",
            )),
        );
        dialog.add_response(CANCEL, &tr("Cancel"));
        dialog.add_response(IMPORT, &tr("Import"));
        dialog.set_response_appearance(IMPORT, adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some(IMPORT));
        dialog.set_close_response(CANCEL);

        let body = column();
        let mut buttons: Vec<(gtk::CheckButton, String)> = Vec::new();
        for part in parts {
            let button = gtk::CheckButton::with_label(&part.name);
            if let Some((first, _)) = buttons.first() {
                button.set_group(Some(first));
            } else {
                button.set_active(true);
            }
            body.append(&button);
            buttons.push((button, part.id.clone()));
        }
        dialog.set_extra_child(Some(&body));
        PartDialog {
            dialog,
            parts: buttons,
        }
    }

    /// The part radio buttons.
    pub fn buttons(&self) -> Vec<&gtk::CheckButton> {
        self.parts.iter().map(|(b, _)| b).collect()
    }

    /// The chosen part id for **Import**, `None` for anything else.
    pub fn answer(&self, response: &str) -> Option<String> {
        if response != IMPORT {
            return None;
        }
        self.parts
            .iter()
            .find(|(b, _)| b.is_active())
            .map(|(_, id)| id.clone())
    }
}

/// Shows Choose Part over `parent`; the id of the chosen part, or `None` for Cancel.
pub async fn choose_part(parent: &impl IsA<gtk::Widget>, parts: &[PartChoice]) -> Option<String> {
    let dialog = PartDialog::new(parts);
    let response = dialog.dialog.clone().choose_future(Some(parent)).await;
    dialog.answer(&response)
}

/// Quit?: names what quitting loses. **Cancel** is the default.
pub struct QuitDialog {
    pub dialog: adw::AlertDialog,
}

impl QuitDialog {
    /// The dialog naming what `loss` counts.
    pub fn new(loss: &LossSummary) -> QuitDialog {
        let dialog = adw::AlertDialog::new(Some(&tr("Quit?")), Some(&loss.sentence()));
        dialog.add_response(CANCEL, &tr("Cancel"));
        dialog.add_response(QUIT, &tr("Quit"));
        dialog.set_response_appearance(QUIT, adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some(CANCEL));
        dialog.set_close_response(CANCEL);
        QuitDialog { dialog }
    }

    /// True for **Quit**.
    pub fn answer(&self, response: &str) -> bool {
        response == QUIT
    }
}

/// Shows Quit? over `parent`; true when the player chose **Quit**.
pub async fn confirm_quit(parent: &impl IsA<gtk::Widget>, loss: &LossSummary) -> bool {
    let dialog = QuitDialog::new(loss);
    let response = dialog.dialog.clone().choose_future(Some(parent)).await;
    dialog.answer(&response)
}

/// Shows Replace Score? over `parent`; true when the player chose **Replace**. **Cancel** is the
/// default.
pub async fn confirm_replace(parent: &impl IsA<gtk::Widget>, loss: &LossSummary) -> bool {
    let dialog = adw::AlertDialog::new(Some(&replace_heading()), Some(&loss.sentence()));
    dialog.add_response(CANCEL, &tr("Cancel"));
    dialog.add_response(REPLACE, &replace_button());
    dialog.set_response_appearance(REPLACE, adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some(CANCEL));
    dialog.set_close_response(CANCEL);
    dialog.choose_future(Some(parent)).await == REPLACE
}

/// Tells the player what went wrong, in a sentence. The dialog does not wait for an answer.
pub fn show_error(parent: &impl IsA<gtk::Widget>, heading: &str, sentence: &str) {
    let dialog = adw::AlertDialog::new(Some(heading), Some(sentence));
    dialog.add_response(CLOSE, &tr("Close"));
    dialog.set_default_response(Some(CLOSE));
    dialog.set_close_response(CLOSE);
    dialog.present(Some(parent));
}

/// Discard this recording?: **Keep** is the default and what closing the dialog means.
pub fn discard_recording_dialog() -> adw::AlertDialog {
    let dialog = adw::AlertDialog::new(
        Some(&tr("Discard this recording?")),
        Some(&tr("The recording will be lost.")),
    );
    dialog.add_response(KEEP, &tr("Keep"));
    dialog.add_response(DISCARD, &tr("Discard"));
    dialog.set_response_appearance(DISCARD, adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some(KEEP));
    dialog.set_close_response(KEEP);
    dialog
}

/// Shows Discard this recording? over `parent`; true when the player chose **Discard**.
pub async fn confirm_discard_recording(parent: &impl IsA<gtk::Widget>) -> bool {
    discard_recording_dialog().choose_future(Some(parent)).await == DISCARD
}

/// A heading and a sentence with one **OK**, shown over `parent`; resolves when it is dismissed.
pub async fn recording_notice(parent: &impl IsA<gtk::Widget>, heading: &str, sentence: &str) {
    let dialog = adw::AlertDialog::new(Some(heading), Some(sentence));
    dialog.add_response(OK, &tr("OK"));
    dialog.set_default_response(Some(OK));
    dialog.set_close_response(OK);
    dialog.choose_future(Some(parent)).await;
}

/// One row of the shortcuts window.
fn shortcut(title: &str, accelerator: &str) -> gtk::ShortcutsShortcut {
    gtk::ShortcutsShortcut::builder()
        .title(title)
        .accelerator(accelerator)
        .build()
}

/// A titled group of `(name, accelerator)` rows.
fn shortcut_group(title: &str, rows: &[(String, &str)]) -> gtk::ShortcutsGroup {
    let group = gtk::ShortcutsGroup::builder().title(title).build();
    for (name, keys) in rows {
        group.add_shortcut(&shortcut(name, keys));
    }
    group
}

/// The Keyboard Shortcuts window.
pub fn shortcuts_window(parent: &impl IsA<gtk::Window>) -> gtk::ShortcutsWindow {
    let general = shortcut_group(
        &tr("General"),
        &[
            (tr("Open Score… (replaces the loaded score)"), "<Control>o"),
            (tr("Add Takes…"), "<Control><Shift>o"),
            (tr("Analyse Again"), "<Control>r"),
            (tr("Preferences"), "<Control>comma"),
            (tr("Keyboard Shortcuts"), "<Control>question"),
            (tr("Close Window"), "<Control>w"),
            (tr("Quit"), "<Control>q"),
            (tr("Main Menu"), "F10"),
            (tr("Enter or leave the full-screen score"), "F11"),
            (tr("Show the first view of a score"), "<Alt>1"),
            (tr("Show the second view of a score"), "<Alt>2"),
            (tr("Show the third view of a score"), "<Alt>3"),
        ],
    );
    let recording = shortcut_group(
        &tr("Recording"),
        &[
            (
                tr("Record (Score view of a loaded score)"),
                "<Control><Shift>r",
            ),
            (tr("Stop recording and save"), "<Control><Shift>s"),
            (tr("Discard the recording"), "<Control><Shift>d"),
        ],
    );
    let canvas = shortcut_group(
        &tr("Score"),
        &[
            (tr("Previous note"), "Left"),
            (tr("Next note"), "Right"),
            (tr("Previous system"), "Up"),
            (tr("Next system"), "Down"),
            (tr("First note"), "Home"),
            (tr("Last note"), "End"),
            (tr("Scroll up by a screen"), "Page_Up"),
            (tr("Scroll down by a screen"), "Page_Down"),
            (
                tr("Show the side panel and move focus to the note details"),
                "Return",
            ),
            (tr("Show or hide the side panel"), "F9"),
            (tr("Clear the selection"), "Escape"),
        ],
    );
    let pages = shortcut_group(
        &tr("Full-Screen Score"),
        &[
            (tr("Next page"), "Right Page_Down space"),
            (tr("Previous page"), "Left Page_Up"),
            (tr("First page"), "Home"),
            (tr("Last page"), "End"),
            (tr("Leave the full-screen score"), "Escape"),
        ],
    );
    let section = gtk::ShortcutsSection::builder()
        .section_name("shortcuts")
        .title(tr("Shortcuts"))
        .build();
    section.add_group(&general);
    section.add_group(&recording);
    section.add_group(&canvas);
    section.add_group(&pages);
    let window = gtk::ShortcutsWindow::builder()
        .transient_for(parent)
        .modal(true)
        .build();
    window.add_section(&section);
    window
}
