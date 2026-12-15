//! The import and review dialogs. Each has a builder that returns the dialog with its controls,
//! and an async function that shows it and returns the player's choice.

use std::path::Path;

use gtk4 as gtk;
use hindsight_core::{DeclaredProvenance, ReviewStatus};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::tr;
use crate::session::PartChoice;
use crate::ui::score_list::review_status_words;

const IMPORT: &str = "import";
const CANCEL: &str = "cancel";
const SIDECAR: &str = "sidecar";
const APPLY: &str = "apply";

const STATUSES: [ReviewStatus; 3] = [
    ReviewStatus::Unreviewed,
    ReviewStatus::Checked,
    ReviewStatus::Corrected,
];

/// What the player decided in the Score Origin dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginAnswer {
    Import {
        provenance: DeclaredProvenance,
        review_status: ReviewStatus,
    },
    /// The player wants to pick an OMR sidecar file instead.
    AddSidecar,
    Cancel,
}

/// A group of radio buttons; the first is active.
struct Choices<T: Copy> {
    buttons: Vec<(gtk::CheckButton, T)>,
}

impl<T: Copy + PartialEq> Choices<T> {
    fn new(options: &[(String, T)], selected: T) -> Choices<T> {
        let mut buttons: Vec<(gtk::CheckButton, T)> = Vec::new();
        for (label, value) in options {
            let button = gtk::CheckButton::with_label(label);
            if let Some((first, _)) = buttons.first() {
                button.set_group(Some(first));
            }
            button.set_active(*value == selected);
            buttons.push((button, *value));
        }
        Choices { buttons }
    }

    fn selected(&self) -> T {
        self.buttons
            .iter()
            .find(|(b, _)| b.is_active())
            .map_or(self.buttons[0].1, |(_, v)| *v)
    }

    fn pack(&self, container: &gtk::Box, heading: &str) {
        let label = gtk::Label::builder()
            .label(heading)
            .xalign(0.0)
            .css_classes(["heading"])
            .build();
        container.append(&label);
        for (button, _) in &self.buttons {
            container.append(button);
        }
    }
}

fn column() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .build()
}

fn status_options() -> Vec<(String, ReviewStatus)> {
    STATUSES
        .iter()
        .map(|s| (review_status_words(*s), *s))
        .collect()
}

/// Score Origin: asks where a score without an OMR sidecar comes from.
pub struct OriginDialog {
    pub dialog: adw::AlertDialog,
    origin: Choices<DeclaredProvenance>,
    status: Choices<ReviewStatus>,
}

impl OriginDialog {
    /// Defaults come from `provenance` and `review_status`. `offer_sidecar` adds
    /// **Add OMR sidecar…** for when the app cannot tell whether a sidecar exists.
    pub fn new(
        file: &Path,
        provenance: DeclaredProvenance,
        review_status: ReviewStatus,
        offer_sidecar: bool,
    ) -> OriginDialog {
        let name = file.file_name().map_or_else(
            || file.display().to_string(),
            |n| n.to_string_lossy().into(),
        );
        let dialog = adw::AlertDialog::new(
            Some(&tr("Where does this score come from?")),
            Some(
                &tr("“{file}” has no OMR sidecar, so the origin is yours to state.")
                    .replace("{file}", &name),
            ),
        );
        dialog.add_response(CANCEL, &tr("Cancel"));
        if offer_sidecar {
            dialog.add_response(SIDECAR, &tr("Add OMR sidecar…"));
        }
        dialog.add_response(IMPORT, &tr("Import"));
        dialog.set_response_appearance(IMPORT, adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some(IMPORT));
        dialog.set_close_response(CANCEL);

        let origin = Choices::new(
            &[
                (tr("Written by hand"), DeclaredProvenance::HandAuthored),
                (
                    tr("Publisher MusicXML"),
                    DeclaredProvenance::PublisherMusicXml,
                ),
            ],
            provenance,
        );
        let status = Choices::new(&status_options(), review_status);
        let body = column();
        origin.pack(&body, &tr("Origin"));
        status.pack(&body, &tr("Review status"));
        dialog.set_extra_child(Some(&body));
        OriginDialog {
            dialog,
            origin,
            status,
        }
    }

    pub fn provenance_buttons(&self) -> Vec<&gtk::CheckButton> {
        self.origin.buttons.iter().map(|(b, _)| b).collect()
    }

    pub fn status_buttons(&self) -> Vec<&gtk::CheckButton> {
        self.status.buttons.iter().map(|(b, _)| b).collect()
    }

    /// The answer a response id of the dialog stands for, with the controls as they are now.
    pub fn answer(&self, response: &str) -> OriginAnswer {
        match response {
            IMPORT => OriginAnswer::Import {
                provenance: self.origin.selected(),
                review_status: self.status.selected(),
            },
            SIDECAR => OriginAnswer::AddSidecar,
            _ => OriginAnswer::Cancel,
        }
    }
}

/// Shows Score Origin over `parent`.
pub async fn score_origin(
    parent: &impl IsA<gtk::Widget>,
    file: &Path,
    provenance: DeclaredProvenance,
    review_status: ReviewStatus,
    offer_sidecar: bool,
) -> OriginAnswer {
    let origin = OriginDialog::new(file, provenance, review_status, offer_sidecar);
    let response = origin.dialog.clone().choose_future(Some(parent)).await;
    origin.answer(&response)
}

/// Choose Part: a radio list of the parts the engine cannot choose between.
pub struct PartDialog {
    pub dialog: adw::AlertDialog,
    parts: Vec<(gtk::CheckButton, String)>,
}

impl PartDialog {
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

/// Change Review Status: Unreviewed, Checked or Corrected.
pub struct ReviewDialog {
    pub dialog: adw::AlertDialog,
    status: Choices<ReviewStatus>,
}

impl ReviewDialog {
    pub fn new(current: ReviewStatus) -> ReviewDialog {
        let dialog = adw::AlertDialog::new(
            Some(&tr("Change Review Status")),
            Some(&tr(
                "Earlier reports keep the review status they were made with.",
            )),
        );
        dialog.add_response(CANCEL, &tr("Cancel"));
        dialog.add_response(APPLY, &tr("Change"));
        dialog.set_response_appearance(APPLY, adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some(APPLY));
        dialog.set_close_response(CANCEL);

        let status = Choices::new(&status_options(), current);
        let body = column();
        for (button, _) in &status.buttons {
            body.append(button);
        }
        dialog.set_extra_child(Some(&body));
        ReviewDialog { dialog, status }
    }

    pub fn buttons(&self) -> Vec<&gtk::CheckButton> {
        self.status.buttons.iter().map(|(b, _)| b).collect()
    }

    pub fn answer(&self, response: &str) -> Option<ReviewStatus> {
        (response == APPLY).then(|| self.status.selected())
    }
}

/// Shows Change Review Status over `parent`; the new status, or `None` for Cancel.
pub async fn change_review_status(
    parent: &impl IsA<gtk::Widget>,
    current: ReviewStatus,
) -> Option<ReviewStatus> {
    let dialog = ReviewDialog::new(current);
    let response = dialog.dialog.clone().choose_future(Some(parent)).await;
    dialog.answer(&response)
}
