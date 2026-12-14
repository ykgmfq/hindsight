//! The in-memory registry (ADR 0008) and the private work directory.
//!
//! Every method takes a short-lived lock and never holds it across a file or CPU-heavy call, so
//! other threads are never blocked behind a long job (FR-022).

use crate::error::{Error, ErrorKind, Result};
use crate::score::model::{ScoreStructure, Warning};
use crate::score::notation::Notation;
use crate::types::{Analysis, AnalysisId, Report, ReportId, ScoreId, ScoreSummary, Take, TakeId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

/// A stored score: its summary, structure and the takes recorded against it.
#[derive(Debug, Clone)]
pub(crate) struct ScoreRecord {
    pub summary: ScoreSummary,
    pub structure: Arc<ScoreStructure>,
    pub notation: Arc<Notation>,
    pub take_ids: Vec<TakeId>,
}

/// Storage operations the engine needs.
pub(crate) trait Store: Send + Sync {
    /// Insert a score, enforcing the duplicate rules. Returns the stored summary (which may
    /// carry a `name_conflict` warning).
    fn insert_score(&self, rec: ScoreRecord) -> Result<ScoreSummary>;
    /// All scores, in import order.
    fn scores(&self) -> Vec<ScoreSummary>;
    /// One score with its structure.
    fn score(&self, id: &ScoreId) -> Option<(ScoreSummary, Arc<ScoreStructure>)>;
    /// The written notation of a score.
    fn notation(&self, id: &ScoreId) -> Option<Arc<Notation>>;
    /// Update a score in place; `None` when it does not exist.
    fn update_score(
        &self,
        id: &ScoreId,
        f: &mut dyn FnMut(&mut ScoreRecord),
    ) -> Option<ScoreSummary>;

    /// Insert a take and register it with its score.
    fn insert_take(&self, take: Take) -> Result<Take>;
    /// One take.
    fn take(&self, id: &TakeId) -> Option<Take>;
    /// The takes of a score, oldest first.
    fn takes_of(&self, score: &ScoreId) -> Vec<Take>;
    /// Atomically update a take; the closure may fail, which leaves the take unchanged.
    fn update_take(&self, id: &TakeId, f: &mut dyn FnMut(&mut Take) -> Result<()>) -> Result<Take>;

    /// Insert an analysis.
    fn insert_analysis(&self, analysis: Analysis);
    /// One analysis.
    fn analysis(&self, id: &AnalysisId) -> Option<Analysis>;
    /// The analyses of a take, oldest first.
    fn analyses_of(&self, take: &TakeId) -> Vec<Analysis>;
    /// Update an analysis in place; `None` when it does not exist.
    fn update_analysis(
        &self,
        id: &AnalysisId,
        f: &mut dyn FnMut(&mut Analysis),
    ) -> Option<Analysis>;

    /// Insert a report. A `cache_key` makes it findable by [`report_by_key`](Store::report_by_key).
    fn insert_report(&self, report: Report, cache_key: Option<String>);
    /// One report.
    fn report(&self, id: &ReportId) -> Option<Report>;
    /// The report stored under `key`, if any.
    fn report_by_key(&self, key: &str) -> Option<Report>;
}

/// Everything the in-memory store holds.
#[derive(Default)]
struct State {
    scores: HashMap<ScoreId, ScoreRecord>,
    score_order: Vec<ScoreId>,
    takes: HashMap<TakeId, Take>,
    analyses: HashMap<AnalysisId, Analysis>,
    reports: HashMap<ReportId, Report>,
    report_keys: HashMap<String, ReportId>,
}

/// The one in-memory implementation.
#[derive(Default)]
pub(crate) struct MemoryStore {
    state: RwLock<State>,
}

impl MemoryStore {
    /// An empty store.
    pub fn new() -> MemoryStore {
        MemoryStore::default()
    }

    /// Read access to the state; a poisoned lock is still usable.
    fn read(&self) -> std::sync::RwLockReadGuard<'_, State> {
        self.state.read().unwrap_or_else(|p| p.into_inner())
    }

    /// Write access to the state; a poisoned lock is still usable.
    fn write(&self) -> std::sync::RwLockWriteGuard<'_, State> {
        self.state.write().unwrap_or_else(|p| p.into_inner())
    }
}

/// The score's summary with its current take count.
fn summary_of(rec: &ScoreRecord) -> ScoreSummary {
    let mut s = rec.summary.clone();
    s.take_count = rec.take_ids.len();
    s
}

impl Store for MemoryStore {
    fn insert_score(&self, mut rec: ScoreRecord) -> Result<ScoreSummary> {
        let mut st = self.write();
        let mut same_title = Vec::new();
        for id in &st.score_order {
            let existing = &st.scores[id];
            if existing.summary.source.sha256 == rec.summary.source.sha256 {
                return Err(Error::with_detail(
                    ErrorKind::DuplicateScore,
                    format!(
                        "{} is identical to score {} ({:?}), which is already imported",
                        rec.summary.source.path, existing.summary.id, existing.summary.title
                    ),
                    serde_json::json!({ "existing_score_id": existing.summary.id }),
                ));
            }
            if existing.summary.title == rec.summary.title {
                same_title.push(existing.summary.id.clone());
            }
        }
        if !same_title.is_empty() {
            let ids: Vec<String> = same_title.iter().map(|i| i.to_string()).collect();
            let mut w = Warning::new(
                "name_conflict",
                format!(
                    "a score titled {:?} is already imported with different content ({})",
                    rec.summary.title,
                    ids.join(", ")
                ),
            );
            w.detail = Some(serde_json::json!({ "existing_score_ids": ids }));
            rec.summary.warnings.push(w);
        }
        let id = rec.summary.id.clone();
        let out = summary_of(&rec);
        st.score_order.push(id.clone());
        st.scores.insert(id, rec);
        Ok(out)
    }

    fn scores(&self) -> Vec<ScoreSummary> {
        let st = self.read();
        st.score_order
            .iter()
            .map(|id| summary_of(&st.scores[id]))
            .collect()
    }

    fn score(&self, id: &ScoreId) -> Option<(ScoreSummary, Arc<ScoreStructure>)> {
        let st = self.read();
        st.scores
            .get(id)
            .map(|r| (summary_of(r), Arc::clone(&r.structure)))
    }

    fn notation(&self, id: &ScoreId) -> Option<Arc<Notation>> {
        self.read().scores.get(id).map(|r| Arc::clone(&r.notation))
    }

    fn update_score(
        &self,
        id: &ScoreId,
        f: &mut dyn FnMut(&mut ScoreRecord),
    ) -> Option<ScoreSummary> {
        let mut st = self.write();
        let rec = st.scores.get_mut(id)?;
        f(rec);
        Some(summary_of(rec))
    }

    fn insert_take(&self, take: Take) -> Result<Take> {
        let mut st = self.write();
        let Some(rec) = st.scores.get_mut(&take.score_id) else {
            return Err(Error::not_found("score", &take.score_id));
        };
        rec.take_ids.push(take.id.clone());
        st.takes.insert(take.id.clone(), take.clone());
        Ok(take)
    }

    fn take(&self, id: &TakeId) -> Option<Take> {
        self.read().takes.get(id).cloned()
    }

    fn takes_of(&self, score: &ScoreId) -> Vec<Take> {
        let st = self.read();
        match st.scores.get(score) {
            Some(rec) => rec
                .take_ids
                .iter()
                .filter_map(|t| st.takes.get(t).cloned())
                .collect(),
            None => Vec::new(),
        }
    }

    fn update_take(&self, id: &TakeId, f: &mut dyn FnMut(&mut Take) -> Result<()>) -> Result<Take> {
        let mut st = self.write();
        let take = st
            .takes
            .get_mut(id)
            .ok_or_else(|| Error::not_found("take", id))?;
        let mut working = take.clone();
        f(&mut working)?;
        *take = working.clone();
        Ok(working)
    }

    fn insert_analysis(&self, analysis: Analysis) {
        self.write().analyses.insert(analysis.id.clone(), analysis);
    }

    fn analysis(&self, id: &AnalysisId) -> Option<Analysis> {
        self.read().analyses.get(id).cloned()
    }

    fn analyses_of(&self, take: &TakeId) -> Vec<Analysis> {
        let st = self.read();
        match st.takes.get(take) {
            Some(t) => t
                .analysis_ids
                .iter()
                .filter_map(|a| st.analyses.get(a).cloned())
                .collect(),
            None => Vec::new(),
        }
    }

    fn update_analysis(
        &self,
        id: &AnalysisId,
        f: &mut dyn FnMut(&mut Analysis),
    ) -> Option<Analysis> {
        let mut st = self.write();
        let a = st.analyses.get_mut(id)?;
        f(a);
        Some(a.clone())
    }

    fn insert_report(&self, report: Report, cache_key: Option<String>) {
        let id = report.common().id.clone();
        let mut st = self.write();
        if let Some(k) = cache_key {
            st.report_keys.insert(k, id.clone());
        }
        st.reports.insert(id, report);
    }

    fn report(&self, id: &ReportId) -> Option<Report> {
        self.read().reports.get(id).cloned()
    }

    fn report_by_key(&self, key: &str) -> Option<Report> {
        let st = self.read();
        st.report_keys
            .get(key)
            .and_then(|id| st.reports.get(id))
            .cloned()
    }
}

/// A private work directory (0700) holding copies of take media. Removed on shutdown.
pub(crate) struct WorkDir {
    dir: Option<tempfile::TempDir>,
    path: PathBuf,
}

impl WorkDir {
    /// Create a fresh directory under `parent` (or the system temp directory).
    pub fn create(parent: Option<&Path>) -> Result<WorkDir> {
        let mut b = tempfile::Builder::new();
        b.prefix("hindsight-");
        let dir = match parent {
            Some(p) => {
                std::fs::create_dir_all(p).map_err(|e| {
                    Error::internal(format!("cannot create work directory {}: {e}", p.display()))
                })?;
                b.tempdir_in(p)
            }
            None => b.tempdir(),
        }
        .map_err(|e| Error::internal(format!("cannot create work directory: {e}")))?;
        let path = dir.path().to_path_buf();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).map_err(
                |e| {
                    Error::internal(format!(
                        "cannot restrict work directory {}: {e}",
                        path.display()
                    ))
                },
            )?;
        }
        Ok(WorkDir {
            dir: Some(dir),
            path,
        })
    }

    /// The directory's path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Delete the directory and everything in it.
    pub fn remove(&mut self) {
        if let Some(d) = self.dir.take() {
            let _ = d.close();
        }
        // The copies are read-only files inside a writable directory, so removal succeeds; this
        // is a safety net.
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        self.remove();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_dir_is_private_and_removed() {
        use std::os::unix::fs::PermissionsExt;
        let mut w = WorkDir::create(None).unwrap();
        let p = w.path().to_path_buf();
        let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        let f = p.join("x.bin");
        std::fs::write(&f, b"x").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o400)).unwrap();
        w.remove();
        assert!(!p.exists());
    }
}
