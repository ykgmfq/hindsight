//! The state of the import of one chosen score file.

use std::path::PathBuf;

use hindsight_core::{ErrorKind, ImportScore};

/// Where a chosen score file is on its way through the import.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportState {
    Chosen,
    Importing,
    /// The Choose Part dialog is open.
    NeedsPart,
    Imported,
    AlreadyLoaded,
    Failed,
    Cancelled,
}

/// How an engine import call ended; the error text goes through `present::errors`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportOutcome {
    Imported,
    AlreadyLoaded,
    NeedsPart,
    Failed,
}

impl ImportOutcome {
    /// The outcome an engine error stands for.
    pub fn from_error_kind(kind: ErrorKind) -> ImportOutcome {
        match kind {
            ErrorKind::AmbiguousPart => ImportOutcome::NeedsPart,
            _ => ImportOutcome::Failed,
        }
    }
}

/// One chosen score file and the part chosen for it.
///
/// Transition methods return whether they applied; a call in the wrong state changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingImport {
    pub path: PathBuf,
    pub part_id: Option<String>,
    state: ImportState,
}

impl PendingImport {
    /// A freshly chosen file.
    pub fn new(path: impl Into<PathBuf>) -> PendingImport {
        PendingImport {
            path: path.into(),
            part_id: None,
            state: ImportState::Chosen,
        }
    }

    /// The current step.
    pub fn state(&self) -> ImportState {
        self.state
    }

    /// `Chosen` moves to importing.
    pub fn start(&mut self) -> ImportState {
        if self.state == ImportState::Chosen {
            self.state = ImportState::Importing;
        }
        self.state
    }

    /// Leaves `Importing` for the state `outcome` stands for.
    pub fn finish(&mut self, outcome: ImportOutcome) -> bool {
        if self.state != ImportState::Importing {
            return false;
        }
        self.state = match outcome {
            ImportOutcome::Imported => ImportState::Imported,
            ImportOutcome::AlreadyLoaded => ImportState::AlreadyLoaded,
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
            ImportState::Chosen | ImportState::NeedsPart => {
                self.state = ImportState::Cancelled;
                true
            }
            _ => false,
        }
    }

    /// The engine reads everything else from the file.
    pub fn request(&self) -> ImportScore {
        let mut req = ImportScore::new(self.path.clone());
        req.part_id = self.part_id.clone();
        req
    }
}
