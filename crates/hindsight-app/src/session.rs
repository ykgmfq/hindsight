//! The engine session: handle, attach queue, polling and report history.
//! GTK-free presentation logic, unit-tested without a display.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use hindsight_core::{AnalysisId, Engine, EngineConfig, ReportId, Result, TakeId, Versions};

/// A report the app has received for a take.
///
/// The engine returns only the latest report per take, so the app remembers the earlier ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportRecord {
    pub report_id: ReportId,
    pub analysis_id: AnalysisId,
    pub versions: Versions,
    /// Equal to the previous record's digest means the result did not change.
    pub result_digest: Option<String>,
}

/// A media file chosen for a take but not yet copied into the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingMedia {
    pub take_id: TakeId,
    pub path: PathBuf,
}

/// The one engine session of the process.
pub struct Session {
    pub engine: Engine,
    /// Oldest first.
    pub report_history: HashMap<TakeId, Vec<ReportRecord>>,
    pub attach_queue: VecDeque<PendingMedia>,
    /// Set only while some analysis is queued or running.
    pub polling: Option<glib::SourceId>,
}

impl Session {
    /// A session over a new engine with the default configuration.
    pub fn new() -> Result<Session> {
        Session::with_config(EngineConfig::default())
    }

    /// A session over a new engine with `config` (tests use a private work directory).
    pub fn with_config(config: EngineConfig) -> Result<Session> {
        Ok(Session {
            engine: Engine::new(config)?,
            report_history: HashMap::new(),
            attach_queue: VecDeque::new(),
            polling: None,
        })
    }

    /// Stops the engine and removes its work directory.
    pub fn shutdown(&self) {
        self.engine.shutdown();
    }
}
