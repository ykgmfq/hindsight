//! The state of the Score Origin and Choose Part dialogs for one chosen score file.

use std::path::PathBuf;

use hindsight_core::{DeclaredProvenance, ErrorKind, ImportScore, ReviewStatus};

/// Where a chosen score file is on its way through the import dialogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportState {
    Chosen,
    /// The Score Origin dialog is open.
    Origin,
    Importing,
    /// The Choose Part dialog is open.
    NeedsPart,
    Imported,
    Duplicate,
    Failed,
    Cancelled,
}

/// How an engine import call ended; the error text goes through `present::errors`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportOutcome {
    Imported,
    Duplicate,
    NeedsPart,
    Failed,
}

impl ImportOutcome {
    /// The outcome an engine error stands for.
    pub fn from_error_kind(kind: ErrorKind) -> ImportOutcome {
        match kind {
            ErrorKind::AmbiguousPart => ImportOutcome::NeedsPart,
            ErrorKind::DuplicateScore => ImportOutcome::Duplicate,
            _ => ImportOutcome::Failed,
        }
    }
}

/// One chosen score file and the answers collected for it.
///
/// Transition methods return whether they applied; a call in the wrong state changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingImport {
    pub path: PathBuf,
    pub has_sidecar: bool,
    pub provenance: DeclaredProvenance,
    pub review_status: ReviewStatus,
    pub part_id: Option<String>,
    state: ImportState,
}

impl PendingImport {
    /// A freshly chosen file, defaulting to a hand-authored, unreviewed score.
    pub fn new(path: impl Into<PathBuf>, has_sidecar: bool) -> PendingImport {
        PendingImport {
            path: path.into(),
            has_sidecar,
            provenance: DeclaredProvenance::HandAuthored,
            review_status: ReviewStatus::Unreviewed,
            part_id: None,
            state: ImportState::Chosen,
        }
    }

    /// The current step.
    pub fn state(&self) -> ImportState {
        self.state
    }

    /// An OMR sidecar already declares the origin, so the dialog is for files without one.
    pub fn needs_origin(&self) -> bool {
        !self.has_sidecar
    }

    /// `Chosen` moves to the origin dialog, or straight to importing when a sidecar exists.
    pub fn start(&mut self) -> ImportState {
        if self.state == ImportState::Chosen {
            self.state = if self.needs_origin() {
                ImportState::Origin
            } else {
                ImportState::Importing
            };
        }
        self.state
    }

    /// Records the declared origin and moves from the origin dialog to importing.
    pub fn confirm_origin(
        &mut self,
        provenance: DeclaredProvenance,
        review_status: ReviewStatus,
    ) -> bool {
        if self.state != ImportState::Origin {
            return false;
        }
        self.provenance = provenance;
        self.review_status = review_status;
        self.state = ImportState::Importing;
        true
    }

    /// Leaves `Importing` for the state `outcome` stands for.
    pub fn finish(&mut self, outcome: ImportOutcome) -> bool {
        if self.state != ImportState::Importing {
            return false;
        }
        self.state = match outcome {
            ImportOutcome::Imported => ImportState::Imported,
            ImportOutcome::Duplicate => ImportState::Duplicate,
            ImportOutcome::NeedsPart => ImportState::NeedsPart,
            ImportOutcome::Failed => ImportState::Failed,
        };
        true
    }

    /// Records the chosen part and moves from the Choose Part dialog back to importing.
    pub fn choose_part(&mut self, part_id: impl Into<String>) -> bool {
        if self.state != ImportState::NeedsPart {
            return false;
        }
        self.part_id = Some(part_id.into());
        self.state = ImportState::Importing;
        true
    }

    /// Only an open dialog can be cancelled: a running import is committed.
    pub fn cancel(&mut self) -> bool {
        match self.state {
            ImportState::Chosen | ImportState::Origin | ImportState::NeedsPart => {
                self.state = ImportState::Cancelled;
                true
            }
            _ => false,
        }
    }

    /// The origin is declared only without a sidecar, which the engine would otherwise reject.
    pub fn request(&self) -> ImportScore {
        let mut req = ImportScore::new(self.path.clone());
        if !self.has_sidecar {
            req.provenance = Some(self.provenance);
            req.review_status = Some(self.review_status);
        }
        req.part_id = self.part_id.clone();
        req
    }
}
