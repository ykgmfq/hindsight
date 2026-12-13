//! # hindsight-core
//!
//! The Hindsight engine: score import, take storage, offline analysis and reports. It is a plain
//! Rust library with no user interface, no sockets and no async runtime. A GUI embeds it in the
//! same process, and `hindsight-cli` is a thin command-line layer over it. The signatures in
//! this crate are the contract in `specs/001-headless-backend/contracts/engine-api.md`, and
//! `tests/api_snapshot.rs` fails if the two drift apart.
//!
//! ## Workflow
//!
//! 1. [`Engine::new`] creates an engine, with its own worker thread and private work directory.
//! 2. [`Engine::import_score`] reads a MusicXML or MXL score (and its OMR sidecar, if any).
//! 3. [`Engine::create_take`] makes an empty take, and [`Engine::attach_media`] hands over a
//!    finished recording. Only then is the take `complete`.
//! 4. [`Engine::start_analysis`] queues a job. Poll [`Engine::analysis`] for its state.
//! 5. [`Engine::take_report`] and [`Engine::aggregate_report`] build reports from the finished
//!    analyses. [`Engine::report`] returns any earlier report unchanged.
//!
//! ```no_run
//! use hindsight_core::{Engine, EngineConfig, ImportScore, DeclaredProvenance};
//! use std::path::PathBuf;
//!
//! # fn main() -> hindsight_core::Result<()> {
//! let engine = Engine::new(EngineConfig::default())?;
//! let score = engine.import_score(ImportScore {
//!     path: PathBuf::from("/music/suite.musicxml"),
//!     sidecar_path: None,
//!     detect_sidecar: true,
//!     provenance: Some(DeclaredProvenance::HandAuthored),
//!     review_status: None,
//!     part_id: None,
//! })?;
//! let take = engine.create_take(&score.id, None)?;
//! engine.attach_media(&take.id, "/music/take1.wav".as_ref())?;
//! let analysis = engine.start_analysis(&take.id)?;
//! // ... poll `engine.analysis(&analysis.id)` until it has succeeded, then:
//! let report = engine.take_report(&take.id)?;
//! # let _ = report;
//! # Ok(())
//! # }
//! ```
//!
//! ## Threading (FR-022)
//!
//! [`Engine`] is cheap to clone and `Send + Sync`. Every method takes `&self` and may be called
//! from any thread at the same time.
//!
//! - **Blocking**: [`Engine::import_score`] (reads and parses a file) and [`Engine::attach_media`]
//!   (copies and probes a file). They hold no engine-wide lock while working, so a GUI calls them
//!   off its UI thread.
//! - **Non-blocking**: every other method returns within milliseconds, whatever jobs are running.
//!   [`Engine::start_analysis`] only queues a job: the job belongs to the engine, so ending the
//!   calling thread or dropping values does not cancel it, and its state and progress stay
//!   visible through [`Engine::analysis`] until the engine shuts down.
//!
//! There is no global state: several engines in one process are independent.
//!
//! ## The silence rule (Principle I)
//!
//! - Media is accepted only as a finished file. There is no streaming input, callback, event or
//!   observer anywhere in the API.
//! - Until a take is complete, every call that could expose pitch, timing, position or
//!   correctness (such as [`Engine::start_analysis`] and [`Engine::take_report`]) returns
//!   [`ErrorKind::TakeNotComplete`], and `Take::media` is `None`. This holds while
//!   [`Engine::attach_media`] is still running on another thread.
//! - `Analysis::progress` holds only a stage name and a fraction, never performance data.
//!
//! ## Errors and stability
//!
//! Every fallible method returns [`Result`], whose [`Error`] carries a stable [`ErrorKind`], a
//! specific message and a JSON `detail`. After [`Engine::shutdown`] every method returns
//! [`ErrorKind::Internal`]. The crate follows semver: within 1.x changes are additive only
//! (see [`API_VERSION`]). Results are versioned separately, by `analysis_version` and the
//! reference `{id, version}` in [`SystemInfo`].

#![warn(missing_docs)]

pub mod analysis;
pub mod error;
pub(crate) mod media;
pub(crate) mod paths;
pub mod report;
pub mod score;
pub(crate) mod store;
pub mod types;
pub(crate) mod worker;

pub use error::{Error, ErrorKind, Result};
pub use score::model::*;
pub use types::*;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use store::{MemoryStore, Store, WorkDir};

/// The version of this API and its JSON types (semver; additive within 1.x).
pub const API_VERSION: &str = "1.0.0";

/// Configuration of an [`Engine`].
#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// Ear training on at start (default false).
    pub ear_training_enabled: bool,
    /// Largest accepted media file (default 4 GiB).
    pub max_media_bytes: u64,
    /// Longest accepted media duration (default 1800 s).
    pub max_media_seconds: u32,
    /// Parent of the private work directory. Default: the system temp directory.
    pub work_dir: Option<PathBuf>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        EngineConfig {
            ear_training_enabled: false,
            max_media_bytes: 4 * 1024 * 1024 * 1024,
            max_media_seconds: 1800,
            work_dir: None,
        }
    }
}

struct Inner {
    config: EngineConfig,
    store: Arc<dyn Store>,
    settings: Mutex<Settings>,
    worker: worker::Worker,
    work_dir: Mutex<Option<WorkDir>>,
    work_path: PathBuf,
    /// Serialises building and storing reports, so a report is built once per set of inputs.
    reports: Mutex<()>,
    alive: AtomicBool,
    #[cfg(feature = "test-hooks")]
    copy_throttle: Mutex<std::time::Duration>,
}

impl Inner {
    fn shutdown(&self) {
        self.alive.store(false, Ordering::SeqCst);
        self.worker.shutdown();
        if let Some(mut w) = self
            .work_dir
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            w.remove();
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Releases a take's `media_in_progress` flag if `attach_media` leaves by an unexpected path
/// (a panic), so the take can never be stuck.
struct MediaClaim<'a> {
    store: &'a dyn Store,
    take: &'a TakeId,
    released: bool,
}

impl Drop for MediaClaim<'_> {
    fn drop(&mut self) {
        if !self.released {
            let _ = self.store.update_take(self.take, &mut |t| {
                t.media_in_progress = false;
                Ok(())
            });
        }
    }
}

/// `AnalysisNotReady` for a take with no successful analysis: `latest` is its newest analysis
/// (queued, running or failed), or `None` when it was never analysed. Carries only state and
/// progress, never performance data.
fn analysis_not_ready(take: &TakeId, latest: Option<&Analysis>) -> Error {
    let (message, detail) = match latest {
        None => (
            format!("take {take} has no analysis yet: call start_analysis first"),
            serde_json::json!({
                "take_id": take.to_string(),
                "analysis_id": null,
                "state": null,
                "progress": null,
            }),
        ),
        Some(a) => {
            let state = serde_json::to_value(a.state).unwrap_or_default();
            let what = match a.state {
                AnalysisState::Failed => "failed".to_string(),
                _ => format!(
                    "is {} ({:.0} % done)",
                    state.as_str().unwrap_or("not finished"),
                    a.progress.fraction * 100.0
                ),
            };
            (
                format!("the latest analysis of take {take} {what}, so there is no report yet"),
                serde_json::json!({
                    "take_id": take.to_string(),
                    "analysis_id": a.id.to_string(),
                    "state": state,
                    "progress": a.progress,
                }),
            )
        }
    };
    Error::with_detail(ErrorKind::AnalysisNotReady, message, detail)
}

/// The Hindsight engine. Cloning is cheap (an `Arc`).
#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("work_path", &self.inner.work_path)
            .finish()
    }
}

impl Engine {
    /// Create an engine with its own worker thread and private work directory.
    pub fn new(config: EngineConfig) -> Result<Engine> {
        media::init();
        let work_dir = WorkDir::create(config.work_dir.as_deref())?;
        let work_path = work_dir.path().to_path_buf();
        let store: Arc<dyn Store> = Arc::new(MemoryStore::new());
        let worker = analysis::pipeline::spawn_worker(Arc::clone(&store));
        let settings = Settings {
            ear_training_enabled: config.ear_training_enabled,
        };
        Ok(Engine {
            inner: Arc::new(Inner {
                config,
                store,
                settings: Mutex::new(settings),
                worker,
                work_dir: Mutex::new(Some(work_dir)),
                work_path,
                reports: Mutex::new(()),
                alive: AtomicBool::new(true),
                #[cfg(feature = "test-hooks")]
                copy_throttle: Mutex::new(std::time::Duration::ZERO),
            }),
        })
    }

    /// Cancel queued jobs, stop the running job at its next stage boundary, join the worker and
    /// delete the work directory. Also runs when the last handle drops. After this every method
    /// returns [`ErrorKind::Internal`] ("engine shut down").
    pub fn shutdown(&self) {
        self.inner.shutdown();
    }

    /// Versions of the API, the analysis, the reference and the decoder.
    pub fn info(&self) -> SystemInfo {
        SystemInfo {
            api_version: API_VERSION.to_string(),
            analysis_version: analysis::pipeline::ANALYSIS_VERSION.to_string(),
            reference: Reference::melodic_pythagorean_a(),
            decoder: media::decoder_versions(),
        }
    }

    fn guard(&self) -> Result<()> {
        if self.inner.alive.load(Ordering::SeqCst) {
            Ok(())
        } else {
            Err(Error::shut_down())
        }
    }

    /// The current settings.
    pub fn settings(&self) -> Result<Settings> {
        self.guard()?;
        Ok(*self
            .inner
            .settings
            .lock()
            .unwrap_or_else(|p| p.into_inner()))
    }

    /// Change settings. Fields left as `None` are kept.
    pub fn set_settings(&self, update: SettingsUpdate) -> Result<Settings> {
        self.guard()?;
        let mut s = self
            .inner
            .settings
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(v) = update.ear_training_enabled {
            s.ear_training_enabled = v;
        }
        Ok(*s)
    }

    /// Import a MusicXML or MXL score from a file path. **Blocks** while the file is read and
    /// parsed; no engine-wide lock is held, so other calls are never held up.
    ///
    /// A score that fails the time-signature check is imported with
    /// `consistency.consistent = false`; analysing against it is refused (FR-006). Identical
    /// bytes give [`ErrorKind::DuplicateScore`]; the same title with different content is
    /// imported with a `name_conflict` warning.
    pub fn import_score(&self, req: ImportScore) -> Result<ScoreSummary> {
        self.guard()?;
        let imported = score::import(&req)?;
        self.inner.store.insert_score(store::ScoreRecord {
            summary: imported.summary,
            structure: Arc::new(imported.structure),
            take_ids: Vec::new(),
        })
    }

    /// All imported scores, in import order.
    pub fn scores(&self) -> Result<Vec<ScoreSummary>> {
        self.guard()?;
        Ok(self.inner.store.scores())
    }

    /// One score with the structure that `include` asks for.
    pub fn score(&self, id: &ScoreId, include: Include) -> Result<Score> {
        self.guard()?;
        let (summary, structure) = self
            .inner
            .store
            .score(id)
            .ok_or_else(|| Error::not_found("score", id))?;
        Ok(Score {
            summary,
            measures: include.measures.then(|| structure.measures.clone()),
            notes: include.notes.then(|| structure.notes.clone()),
            unfolded: include.unfolded.then(|| structure.unfolded.clone()),
            sections: include.sections.then(|| structure.sections.clone()),
        })
    }

    /// Change a score's review status (FR-005). The change is appended to `review_history`;
    /// earlier reports keep the status they were built with.
    pub fn set_review_status(&self, id: &ScoreId, status: ReviewStatus) -> Result<ScoreSummary> {
        self.guard()?;
        self.inner
            .store
            .update_score(id, &mut |rec| {
                rec.summary.review_status = status;
                rec.summary.review_history.push(ReviewEntry {
                    status,
                    changed_at: Timestamp::now(),
                });
            })
            .ok_or_else(|| Error::not_found("score", id))
    }

    /// Create a take of a score, in state `receiving`. It holds no media until
    /// [`attach_media`](Engine::attach_media) succeeds.
    pub fn create_take(&self, score: &ScoreId, label: Option<String>) -> Result<Take> {
        self.guard()?;
        self.inner.store.insert_take(Take {
            id: TakeId::generate(),
            score_id: score.clone(),
            label,
            state: TakeState::Receiving,
            created_at: Timestamp::now(),
            completed_at: None,
            media_in_progress: false,
            last_media_error: None,
            media: None,
            rating: None,
            analysis_ids: Vec::new(),
        })
    }

    /// Hand over a finished recording (audio or video; only its audio track is used). **Blocks**
    /// while the file is copied and probed; no engine-wide lock is held.
    ///
    /// The take becomes `complete` only when the whole file has been copied, the source's size
    /// and modification time are unchanged across the copy, and FFmpeg finds an audio stream it
    /// can decode. Otherwise the copy is deleted, the take stays `receiving` and
    /// `last_media_error` says why; a later attempt may succeed. While this call runs, other
    /// threads see the take as `receiving` with `media = None` and every request for data
    /// derived from the performance gets [`ErrorKind::TakeNotComplete`] (the silence rule).
    pub fn attach_media(&self, take: &TakeId, path: &Path) -> Result<Take> {
        self.guard()?;
        // Claim the take. This is the only step that can refuse for the take's own state.
        self.inner.store.update_take(take, &mut |t| {
            if t.state != TakeState::Receiving {
                return Err(Error::with_detail(
                    ErrorKind::MediaAlreadyComplete,
                    format!("take {take} already has complete media, which cannot be replaced"),
                    serde_json::json!({ "take_id": take.to_string() }),
                ));
            }
            if t.media_in_progress {
                return Err(Error::with_detail(
                    ErrorKind::MediaInProgress,
                    format!(
                        "take {take} is still receiving media from an earlier attach_media call"
                    ),
                    serde_json::json!({ "take_id": take.to_string() }),
                ));
            }
            t.media_in_progress = true;
            Ok(())
        })?;
        let mut claim = MediaClaim {
            store: &*self.inner.store,
            take,
            released: false,
        };

        let outcome = self.copy_and_probe(take, path);
        let result = match outcome {
            Ok(info) => self.inner.store.update_take(take, &mut |t| {
                t.media_in_progress = false;
                t.last_media_error = None;
                t.state = TakeState::Complete;
                t.completed_at = Some(Timestamp::now());
                t.media = Some(info.clone());
                Ok(())
            }),
            Err(e) => {
                let stored = self.stored_path_of(take);
                let _ = std::fs::remove_file(&stored);
                let _ = self.inner.store.update_take(take, &mut |t| {
                    t.media_in_progress = false;
                    if let Some(m) = MediaError::from_kind(e.kind) {
                        t.last_media_error = Some(m);
                    }
                    Ok(())
                });
                claim.released = true;
                return Err(e);
            }
        };
        claim.released = true;
        result
    }

    /// Where the engine keeps `take`'s copy. The file name is the take id, so it never collides.
    fn stored_path_of(&self, take: &TakeId) -> PathBuf {
        self.inner.work_path.join(format!("{take}.media"))
    }

    fn copy_and_probe(&self, take: &TakeId, path: &Path) -> Result<MediaInfo> {
        let stored = self.stored_path_of(take);
        #[cfg(feature = "test-hooks")]
        let pace = media::copy::CopyPace::throttled(
            *self
                .inner
                .copy_throttle
                .lock()
                .unwrap_or_else(|p| p.into_inner()),
        );
        #[cfg(not(feature = "test-hooks"))]
        let pace = media::copy::CopyPace::default();

        let copied =
            media::copy::copy_file(path, &stored, self.inner.config.max_media_bytes, pace)?;
        // The engine may have been shut down while the copy ran; its work directory is gone then.
        self.guard()?;
        let probed = media::probe::probe(&stored, path, self.inner.config.max_media_seconds)?;
        Ok(MediaInfo {
            source_path: path.display().to_string(),
            stored_path: copied.path.display().to_string(),
            size_bytes: copied.size_bytes,
            sha256: copied.sha256,
            container: probed.container,
            duration_seconds: probed.duration_seconds,
            has_video: probed.has_video,
            audio_track_count: probed.audio_track_count,
            audio_track: probed.audio_track,
        })
    }

    /// One take.
    pub fn take(&self, id: &TakeId) -> Result<Take> {
        self.guard()?;
        self.inner
            .store
            .take(id)
            .ok_or_else(|| Error::not_found("take", id))
    }

    /// The takes of a score, oldest first.
    pub fn takes(&self, score: &ScoreId) -> Result<Vec<Take>> {
        self.guard()?;
        if self.inner.store.score(score).is_none() {
            return Err(Error::not_found("score", score));
        }
        Ok(self.inner.store.takes_of(score))
    }

    /// The one gate in front of everything that could expose pitch, timing, position or
    /// correctness (the silence rule, Principle I): the take must have complete media.
    /// Every analysis or report call goes through here.
    pub(crate) fn require_complete(&self, id: &TakeId) -> Result<Take> {
        let take = self
            .inner
            .store
            .take(id)
            .ok_or_else(|| Error::not_found("take", id))?;
        if take.state == TakeState::Receiving {
            let why = if take.media_in_progress {
                "its media is still being received"
            } else {
                "no media has been attached yet"
            };
            return Err(Error::with_detail(
                ErrorKind::TakeNotComplete,
                format!("take {id} is not complete: {why}"),
                serde_json::json!({ "take_id": id.to_string(), "media_in_progress": take.media_in_progress }),
            ));
        }
        Ok(take)
    }

    /// Queue an analysis of a complete take. Returns at once with the analysis in state
    /// `queued`; the job belongs to the engine and runs on its worker thread. Every call creates
    /// a new analysis (FR-012). The analysis records the score's review status and the versions
    /// it ran with, as they are now.
    ///
    /// Errors: [`ErrorKind::NotFound`], [`ErrorKind::TakeNotComplete`] (the silence rule) and
    /// [`ErrorKind::ScoreInconsistent`] (FR-006).
    pub fn start_analysis(&self, take: &TakeId) -> Result<Analysis> {
        self.guard()?;
        let take = self.require_complete(take)?;
        let (summary, _) = self
            .inner
            .store
            .score(&take.score_id)
            .ok_or_else(|| Error::not_found("score", &take.score_id))?;
        if !summary.consistency.consistent {
            return Err(Error::with_detail(
                ErrorKind::ScoreInconsistent,
                format!(
                    "score {} ({:?}) failed the time-signature check and cannot be analysed against",
                    summary.id, summary.title
                ),
                serde_json::json!({ "score_id": summary.id.to_string() }),
            ));
        }
        let reference = report::reference::reference();
        let analysis = Analysis {
            id: AnalysisId::generate(),
            take_id: take.id.clone(),
            score_id: take.score_id.clone(),
            state: AnalysisState::Queued,
            progress: Progress {
                stage: Stage::Queued,
                fraction: 0.0,
            },
            versions: Versions {
                analysis_version: analysis::pipeline::ANALYSIS_VERSION.to_string(),
                reference: ReferenceVersion {
                    id: reference.id,
                    version: reference.version,
                },
                decoder: media::decode::libavcodec_version(),
            },
            score_review_status: summary.review_status,
            outcome: None,
            outcome_reason: None,
            error: None,
            queued_at: Timestamp::now(),
            started_at: None,
            finished_at: None,
            result: None,
            result_digest: None,
        };
        self.inner.store.insert_analysis(analysis.clone());
        self.inner.store.update_take(&take.id, &mut |t| {
            t.analysis_ids.push(analysis.id.clone());
            Ok(())
        })?;
        if !self.inner.worker.submit(analysis.id.clone()) {
            return Err(Error::shut_down());
        }
        Ok(analysis)
    }

    /// The analyses of a take, oldest first, each with `result` = `None`.
    pub fn analyses(&self, take: &TakeId) -> Result<Vec<Analysis>> {
        self.guard()?;
        if self.inner.store.take(take).is_none() {
            return Err(Error::not_found("take", take));
        }
        Ok(self
            .inner
            .store
            .analyses_of(take)
            .into_iter()
            .map(|mut a| {
                a.result = None;
                a
            })
            .collect())
    }

    /// Set (or, until its report is first returned, change) a take's self-rating (FR-018).
    /// Allowed in any take state, and whether or not ear training is on. The rating is stored in
    /// `Take.rating` with `locked = false`; it locks when the take's report is first returned
    /// with ear training on (research R20).
    ///
    /// Errors: [`ErrorKind::NotFound`], [`ErrorKind::InvalidRating`] (the message names the
    /// allowed values) and [`ErrorKind::RatingLocked`].
    pub fn set_rating(&self, take: &TakeId, rating: &str) -> Result<SelfRating> {
        self.guard()?;
        // Serialised with `take_report`, so a rating cannot change while its report is built.
        let _building = self.inner.reports.lock().unwrap_or_else(|p| p.into_inner());
        let current = self
            .inner
            .store
            .take(take)
            .ok_or_else(|| Error::not_found("take", take))?;
        let value: Rating = rating.parse()?;
        if current.rating.is_some_and(|r| r.locked) {
            return Err(Error::with_detail(
                ErrorKind::RatingLocked,
                format!(
                    "the report of take {take} was already shown: its rating can no longer change"
                ),
                serde_json::json!({ "take_id": take.to_string() }),
            ));
        }
        let rated = SelfRating {
            value,
            rated_at: Timestamp::now(),
            locked: false,
        };
        self.inner.store.update_take(take, &mut |t| {
            t.rating = Some(rated);
            Ok(())
        })?;
        Ok(rated)
    }

    /// The report of a complete take, built from its latest successful analysis (FR-013).
    ///
    /// If neither that analysis nor the score's review status (nor, with ear training on, the
    /// rating) has changed since the last call, the existing record is returned (research R20).
    /// Otherwise a new report is built and stored; reports are never changed afterwards and each
    /// has its own id, so [`report`](Engine::report) still returns every earlier one. A report
    /// carries the review status the score has *now* (FR-017).
    ///
    /// With ear training on, the report carries the take's rating, and returning it locks that
    /// rating (the report's copy already shows `locked = true`, so a stored report never
    /// changes). With ear training off, the report has no rating and nothing is locked.
    ///
    /// Errors: [`ErrorKind::NotFound`], [`ErrorKind::TakeNotComplete`] (the silence rule),
    /// [`ErrorKind::AnalysisNotReady`] (no analysis has succeeded; `detail` holds the latest
    /// analysis's state and progress) and [`ErrorKind::RatingRequired`] (ear training is on and
    /// the take has no rating).
    pub fn take_report(&self, take: &TakeId) -> Result<TakeReport> {
        self.guard()?;
        let take = self.require_complete(take)?;
        let (summary, structure) = self
            .inner
            .store
            .score(&take.score_id)
            .ok_or_else(|| Error::not_found("score", &take.score_id))?;
        // Build and store under one lock, so two threads asking at once get one record, and
        // `set_rating` cannot interleave.
        let _building = self.inner.reports.lock().unwrap_or_else(|p| p.into_inner());
        let analyses = self.inner.store.analyses_of(&take.id);
        let analysis = report::aggregate::latest_successful(&analyses)
            .ok_or_else(|| analysis_not_ready(&take.id, analyses.last()))?;
        // Read again under the lock: the rating may have been set since `require_complete`.
        let take = self
            .inner
            .store
            .take(&take.id)
            .ok_or_else(|| Error::not_found("take", &take.id))?;
        let rating = self.rating_for_report(&take)?;
        let key = format!(
            "take:{}:{}:{}",
            analysis.id,
            summary.review_status,
            rating.map_or("-", |r| r.value.as_str())
        );
        let report = match self.inner.store.report_by_key(&key) {
            Some(Report::Take(existing)) => *existing,
            _ => {
                let built =
                    report::take::build(analysis, &structure, summary.review_status, rating)?;
                self.inner
                    .store
                    .insert_report(Report::Take(Box::new(built.clone())), Some(key));
                built
            }
        };
        if rating.is_some() {
            self.inner.store.update_take(&take.id, &mut |t| {
                if let Some(r) = t.rating.as_mut() {
                    r.locked = true;
                }
                Ok(())
            })?;
        }
        Ok(report)
    }

    /// The rating to put into a take's report: `Some` only when ear training is on, and then it
    /// must exist ([`ErrorKind::RatingRequired`] otherwise). The returned copy is already
    /// locked, because the report it goes into is the one that locks it.
    fn rating_for_report(&self, take: &Take) -> Result<Option<SelfRating>> {
        if !self.settings()?.ear_training_enabled {
            return Ok(None);
        }
        take.rating
            .map(|r| Some(SelfRating { locked: true, ..r }))
            .ok_or_else(|| {
                Error::with_detail(
                    ErrorKind::RatingRequired,
                    format!(
                        "ear training is on: rate take {} as poor, average or above_average before its report",
                        take.id
                    ),
                    serde_json::json!({
                        "take_id": take.id.to_string(),
                        "allowed": ["poor", "average", "above_average"],
                    }),
                )
            })
    }

    /// The aggregate report over every take of one score (FR-015): each take's latest successful
    /// analysis, grouped by pitch, string, position, section and subdivision. Takes that are left
    /// out are counted by reason in `excluded`. As with [`take_report`](Engine::take_report), the
    /// existing record is returned when no take's latest successful analysis, no take's rating
    /// status and not the score's review status has changed.
    ///
    /// Errors: [`ErrorKind::NotFound`].
    pub fn aggregate_report(&self, score: &ScoreId) -> Result<AggregateReport> {
        self.guard()?;
        let ear_training = self.settings()?.ear_training_enabled;
        let (summary, structure) = self
            .inner
            .store
            .score(score)
            .ok_or_else(|| Error::not_found("score", score))?;
        let _building = self.inner.reports.lock().unwrap_or_else(|p| p.into_inner());
        let takes = self.inner.store.takes_of(score);
        let analyses: Vec<Vec<Analysis>> = takes
            .iter()
            .map(|t| self.inner.store.analyses_of(&t.id))
            .collect();
        let inputs: Vec<report::aggregate::TakeInput<'_>> = takes
            .iter()
            .zip(&analyses)
            .map(|(t, a)| report::aggregate::TakeInput {
                take_id: &t.id,
                analyses: a,
                unrated: ear_training && t.rating.is_none(),
            })
            .collect();
        let mut key = format!("aggregate:{score}:{}", summary.review_status);
        for i in &inputs {
            let latest = report::aggregate::latest_successful(i.analyses)
                .map_or_else(|| "-".to_string(), |a| a.id.to_string());
            key.push_str(&format!(":{}={latest}/{}", i.take_id, u8::from(i.unrated)));
        }
        if let Some(Report::Aggregate(existing)) = self.inner.store.report_by_key(&key) {
            return Ok(*existing);
        }
        let built = report::aggregate::build(score, &structure, summary.review_status, &inputs)?;
        self.inner
            .store
            .insert_report(Report::Aggregate(Box::new(built.clone())), Some(key));
        Ok(built)
    }

    /// Any report built earlier, exactly as it was returned (take or aggregate).
    ///
    /// Errors: [`ErrorKind::NotFound`].
    pub fn report(&self, id: &ReportId) -> Result<Report> {
        self.guard()?;
        self.inner
            .store
            .report(id)
            .ok_or_else(|| Error::not_found("report", id))
    }

    /// Test hook: pause after every 4 KiB of the next media copies, so tests can observe a copy
    /// in progress. Never part of the contract.
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub fn __set_copy_throttle(&self, per_chunk: std::time::Duration) {
        *self
            .inner
            .copy_throttle
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = per_chunk;
    }

    /// An analysis, including its result once it has succeeded. Never blocks on the job.
    pub fn analysis(&self, id: &AnalysisId) -> Result<Analysis> {
        self.guard()?;
        self.inner
            .store
            .analysis(id)
            .ok_or_else(|| Error::not_found("analysis", id))
    }

    #[allow(dead_code)]
    pub(crate) fn config(&self) -> &EngineConfig {
        &self.inner.config
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_engines_are_independent() {
        let a = Engine::new(EngineConfig::default()).unwrap();
        let b = Engine::new(EngineConfig::default()).unwrap();
        assert_ne!(a.inner.work_path, b.inner.work_path);
        a.set_settings(SettingsUpdate {
            ear_training_enabled: Some(true),
        })
        .unwrap();
        assert!(a.settings().unwrap().ear_training_enabled);
        assert!(!b.settings().unwrap().ear_training_enabled);
        a.shutdown();
        assert_eq!(a.settings().unwrap_err().kind, ErrorKind::Internal);
        assert!(b.settings().is_ok());
    }

    #[test]
    fn shutdown_removes_the_work_directory_and_drop_does_too() {
        let e = Engine::new(EngineConfig::default()).unwrap();
        let p = e.inner.work_path.clone();
        assert!(p.is_dir());
        let clone = e.clone();
        drop(e);
        assert!(p.is_dir(), "the clone keeps the engine alive");
        clone.shutdown();
        assert!(!p.exists());
        let e2 = Engine::new(EngineConfig::default()).unwrap();
        let p2 = e2.inner.work_path.clone();
        drop(e2);
        assert!(!p2.exists());
    }

    #[test]
    fn info_reports_versions() {
        let e = Engine::new(EngineConfig::default()).unwrap();
        let i = e.info();
        assert_eq!(i.api_version, API_VERSION);
        assert_eq!(i.reference.id, "melodic-pythagorean-a");
        assert!(i.decoder.libavcodec.contains('.'));
    }
}
