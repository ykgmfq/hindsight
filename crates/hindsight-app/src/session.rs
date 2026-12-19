//! The engine session: handle, caches, attach queue, polling and report history.
//! Free of widget types: it uses glib and gio only, so it is testable under a main context.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hindsight_core::{
    Analysis, AnalysisId, AnalysisState, Engine, EngineConfig, Error, ErrorKind, Include, Notation,
    ReportId, Result, ReviewStatus, Score, ScoreId, ScoreSummary, Settings, SettingsUpdate, Take,
    TakeId, TakeReport, Versions,
};
use hindsight_io::{FileSource, Recording, RecordingState, SourceError, SourceErrorKind};

use crate::i18n::tr;
use crate::present::errors::{
    ErrorContext, RecordingFailure, error_sentence, recording_failure_sentence,
};
use crate::present::gate::{Visibility, gate};
use crate::present::import::{ImportOutcome, PendingImport};
use crate::present::symbols::{CentsRange, OnsetRange};

/// How often analyses are re-read while some is queued or running.
const POLL_INTERVAL: Duration = Duration::from_millis(200);

/// How often the elapsed time is refreshed and a recording that stopped by itself is noticed.
const RECORDING_INTERVAL: Duration = Duration::from_secs(1);

/// Makes the recording a session starts, with the duration limit in seconds. The default uses
/// the native input; tests replace it.
pub type RecordingFactory = Box<dyn Fn(Option<u32>) -> std::result::Result<Recording, SourceError>>;

/// The recording the session holds and what the app knows about it besides the `Recording`.
struct HeldRecording {
    recording: Arc<Recording>,
    /// The wall-clock instant the input was streaming.
    started_at: Instant,
    /// The score that was loaded at the start; the saved file becomes a take of it.
    score: ScoreId,
    saving: Cell<bool>,
}

/// How a save ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveReply {
    /// The file is written and added as a take.
    Saved,
    /// The file is written, but the take could not be added: the sentence says why.
    NotAdded(String),
    /// Nothing was written and the recording is kept: the sentence says why.
    Failed(String),
}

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

/// A part the engine cannot choose between.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartChoice {
    pub id: String,
    pub name: String,
}

/// How an import ended.
#[derive(Debug, Clone, PartialEq)]
pub enum ImportReply {
    /// The score is loaded; nothing was loaded before.
    Imported(ScoreSummary),
    /// The score is imported into its own engine and waits for [`Session::commit_staged`] or
    /// [`Session::discard_staged`], because it would replace the loaded score.
    Staged(ScoreSummary),
    /// The file has the content of the loaded score.
    AlreadyLoaded,
    NeedsPart(Vec<PartChoice>),
    /// The sentence for the player.
    Failed(String),
}

impl ImportReply {
    /// The outcome that moves the [`PendingImport`] out of `Importing`.
    pub fn outcome(&self) -> ImportOutcome {
        match self {
            ImportReply::Imported(_) | ImportReply::Staged(_) => ImportOutcome::Imported,
            ImportReply::AlreadyLoaded => ImportOutcome::AlreadyLoaded,
            ImportReply::NeedsPart(_) => ImportOutcome::NeedsPart,
            ImportReply::Failed(_) => ImportOutcome::Failed,
        }
    }
}

/// A change callback of [`Session::connect_changed`].
type Callback = Rc<dyn Fn()>;

/// Identifies a callback of [`Session::connect_changed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangeHandler(u64);

/// Measures that fail the time-signature check.
pub fn inconsistent_measures(summary: &ScoreSummary) -> usize {
    summary
        .consistency
        .issues
        .iter()
        .map(|i| i.measure_index)
        .collect::<HashSet<_>>()
        .len()
}

/// Why takes cannot be added to this score, as a sentence; `None` when they can.
pub fn takes_refusal(summary: &ScoreSummary) -> Option<String> {
    if summary.consistency.consistent {
        return None;
    }
    let err = Error::new(
        ErrorKind::ScoreInconsistent,
        "the score failed the time-signature check",
    );
    let ctx = ErrorContext {
        inconsistent_measures: Some(inconsistent_measures(summary)),
        ..ErrorContext::default()
    };
    Some(error_sentence(&err, &ctx))
}

/// The name shown to the player for a file, or the whole path when it has none.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into(),
    )
}

/// Whether the analysis is still waiting for or doing its work.
fn is_active(analysis: &Analysis) -> bool {
    matches!(
        analysis.state,
        AnalysisState::Queued | AnalysisState::Running
    )
}

/// An engine and the score it was created for. The engine lives exactly as long as its score.
struct Loaded {
    engine: Engine,
    summary: ScoreSummary,
}

/// The one engine session of the process.
pub struct Session {
    config: EngineConfig,
    loaded: RefCell<Option<Loaded>>,
    staged: RefCell<Option<Loaded>>,
    ear_training: Cell<bool>,
    show_milliseconds: Cell<bool>,
    cents_range: Cell<CentsRange>,
    onset_range: Cell<OnsetRange>,
    generation: Cell<u64>,
    /// Oldest first.
    pub report_history: RefCell<HashMap<TakeId, Vec<ReportRecord>>>,
    pub attach_queue: RefCell<VecDeque<PendingMedia>>,
    /// Set only while some analysis is queued or running.
    pub polling: RefCell<Option<glib::SourceId>>,
    attach_running: Cell<bool>,
    closed: Cell<bool>,
    scores: RefCell<Option<Rc<Vec<ScoreSummary>>>>,
    score_cache: RefCell<HashMap<ScoreId, Rc<Score>>>,
    notation_cache: RefCell<HashMap<ScoreId, Rc<Notation>>>,
    media_failures: RefCell<HashMap<TakeId, String>>,
    handlers: RefCell<Vec<(u64, Callback)>>,
    next_handler: Cell<u64>,
    recording_factory: RefCell<RecordingFactory>,
    recording: RefCell<Option<HeldRecording>>,
    recording_starting: Cell<bool>,
    recording_poll: RefCell<Option<glib::SourceId>>,
}

impl Session {
    /// A session with no score and the default configuration.
    pub fn new() -> Result<Session> {
        Session::with_config(EngineConfig::default())
    }

    /// A session with no score; each score gets its own engine made from `config` (tests use a
    /// private work directory).
    pub fn with_config(config: EngineConfig) -> Result<Session> {
        Ok(Session {
            ear_training: Cell::new(config.ear_training_enabled),
            show_milliseconds: Cell::new(false),
            cents_range: Cell::new(CentsRange::default()),
            onset_range: Cell::new(OnsetRange::default()),
            config,
            loaded: RefCell::new(None),
            staged: RefCell::new(None),
            generation: Cell::new(0),
            report_history: RefCell::new(HashMap::new()),
            attach_queue: RefCell::new(VecDeque::new()),
            polling: RefCell::new(None),
            attach_running: Cell::new(false),
            closed: Cell::new(false),
            scores: RefCell::new(None),
            score_cache: RefCell::new(HashMap::new()),
            notation_cache: RefCell::new(HashMap::new()),
            media_failures: RefCell::new(HashMap::new()),
            handlers: RefCell::new(Vec::new()),
            next_handler: Cell::new(0),
            recording_factory: RefCell::new(Box::new(Recording::native)),
            recording: RefCell::new(None),
            recording_starting: Cell::new(false),
            recording_poll: RefCell::new(None),
        })
    }

    /// Stops polling and the engines, and removes their work directories.
    pub fn shutdown(&self) {
        self.closed.set(true);
        self.attach_queue.borrow_mut().clear();
        if let Some(source) = self.polling.borrow_mut().take() {
            source.remove();
        }
        self.discard_staged();
        self.recording.borrow_mut().take();
        if let Some(source) = self.recording_poll.borrow_mut().take() {
            source.remove();
        }
        if let Some(loaded) = self.loaded.borrow_mut().take() {
            loaded.engine.shutdown();
        }
    }

    /// Replaces how recordings are made. Tests inject a stand-in input here.
    pub fn set_recording_factory(
        &self,
        factory: impl Fn(Option<u32>) -> std::result::Result<Recording, SourceError> + 'static,
    ) {
        *self.recording_factory.borrow_mut() = Box::new(factory);
    }

    /// The longest recording in seconds: the duration limit the engines get.
    pub fn recording_limit_seconds(&self) -> u32 {
        self.config.max_media_seconds
    }

    /// Whether a recording is starting or held until it is saved or discarded.
    pub fn recording_busy(&self) -> bool {
        self.recording_starting.get() || self.recording.borrow().is_some()
    }

    /// The held recording's state; `Saving` from the moment a save is asked for. `None` when no
    /// recording is held.
    pub fn recording_state(&self) -> Option<RecordingState> {
        let held = self.recording.borrow();
        let held = held.as_ref()?;
        Some(if held.saving.get() {
            RecordingState::Saving
        } else {
            held.recording.state()
        })
    }

    /// Whether a recording exists that quitting would lose: running, stopped, saving, or lost
    /// with some audio captured.
    pub fn recording_at_stake(&self) -> bool {
        !matches!(
            self.recording_state(),
            None | Some(
                RecordingState::Idle
                    | RecordingState::Saved
                    | RecordingState::Discarded
                    | RecordingState::Failed(_, false)
            )
        )
    }

    /// Whole seconds since the input was streaming, by the wall clock.
    pub fn recording_elapsed(&self) -> Option<u64> {
        let held = self.recording.borrow();
        Some(held.as_ref()?.started_at.elapsed().as_secs())
    }

    /// Starts a recording of the loaded score, or says in a sentence why it cannot. The input
    /// opens on a worker thread, so the window stays responsive.
    pub async fn start_recording(self: &Rc<Self>) -> std::result::Result<(), String> {
        if self.recording_busy() {
            return Err(tr("A recording exists already."));
        }
        let summary = self.loaded().ok_or_else(|| tr("Open a score first."))?;
        if let Some(sentence) = takes_refusal(&summary) {
            return Err(sentence);
        }
        let generation = self.generation.get();
        let limit = Some(self.recording_limit_seconds());
        self.recording_starting.set(true);
        self.notify();
        let made = (self.recording_factory.borrow())(limit);
        let started = match made {
            Ok(recording) => {
                let recording = Arc::new(recording);
                let opening = recording.clone();
                match gio::spawn_blocking(move || opening.start()).await {
                    Ok(Ok(())) => Ok(recording),
                    Ok(Err(err)) => Err(recording_start_sentence(&err)),
                    Err(_) => Err(tr("The recording could not be started.")),
                }
            }
            Err(err) => Err(recording_start_sentence(&err)),
        };
        self.recording_starting.set(false);
        let result = match started {
            Ok(recording) if self.generation.get() == generation && !self.closed.get() => {
                *self.recording.borrow_mut() = Some(HeldRecording {
                    recording,
                    started_at: Instant::now(),
                    score: summary.id,
                    saving: Cell::new(false),
                });
                self.ensure_recording_poll();
                Ok(())
            }
            Ok(_) => Err(tr("The recording could not be started.")),
            Err(sentence) => Err(sentence),
        };
        self.notify();
        result
    }

    /// The held recording, if any.
    fn held_recording(&self) -> Option<Arc<Recording>> {
        Some(self.recording.borrow().as_ref()?.recording.clone())
    }

    /// Stops the running recording. A lost input is the error, and the recording is then
    /// `Failed`.
    pub fn stop_recording(&self) -> std::result::Result<(), SourceError> {
        let Some(recording) = self.held_recording() else {
            return Err(SourceError::internal("no recording is running"));
        };
        let result = recording.stop();
        self.notify();
        result
    }

    /// Drops the recording, stopping it first when it runs. Refused while it is being saved.
    pub fn discard_recording(&self) {
        let held = {
            let mut slot = self.recording.borrow_mut();
            if slot.as_ref().is_none_or(|h| h.saving.get()) {
                return;
            }
            slot.take()
        };
        if let Some(held) = held {
            if held.recording.state() == RecordingState::Recording {
                let _ = held.recording.stop();
            }
            let _ = held.recording.discard();
        }
        self.notify();
    }

    /// Writes the recording to `path` on a worker thread and adds the file as a take of the
    /// score it was recorded for. A failed write keeps the recording.
    pub async fn save_recording(self: &Rc<Self>, path: PathBuf) -> SaveReply {
        let (recording, score) = {
            let slot = self.recording.borrow();
            let Some(held) = slot.as_ref() else {
                return SaveReply::Failed(tr("There is no recording to save."));
            };
            if held.saving.replace(true) {
                return SaveReply::Failed(tr("The recording is being saved already."));
            }
            (held.recording.clone(), held.score.clone())
        };
        self.notify();
        let target = path.clone();
        let written = gio::spawn_blocking(move || recording.save_to(&target)).await;
        match written {
            Ok(Ok(())) => {
                self.recording.borrow_mut().take();
                self.notify();
                match self.add_takes(&score, &[path]) {
                    Ok(_) => SaveReply::Saved,
                    Err(sentence) => SaveReply::NotAdded(sentence),
                }
            }
            failed => {
                if let Some(held) = self.recording.borrow().as_ref() {
                    held.saving.set(false);
                }
                let sentence = match failed {
                    Ok(Err(err)) => recording_write_sentence(&err),
                    _ => tr("The recording could not be saved."),
                };
                self.notify();
                SaveReply::Failed(sentence)
            }
        }
    }

    /// Calls the change callbacks once a second while a recording runs, so the elapsed time
    /// moves and a recording that stopped by itself is noticed.
    fn ensure_recording_poll(self: &Rc<Self>) {
        if self.closed.get() || self.recording_poll.borrow().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local(RECORDING_INTERVAL, move || {
            let Some(session) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let running = session.recording_state() == Some(RecordingState::Recording);
            if !running {
                // Returning Break destroys the source, so it must not be removed again.
                session.recording_poll.borrow_mut().take();
            }
            session.notify();
            if running {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
        *self.recording_poll.borrow_mut() = Some(source);
    }

    /// The engine of the loaded score.
    ///
    /// # Errors
    /// `NotFound` while no score is loaded.
    pub fn engine(&self) -> Result<Engine> {
        self.loaded
            .borrow()
            .as_ref()
            .map(|l| l.engine.clone())
            .ok_or_else(|| Error::new(ErrorKind::NotFound, "no score loaded"))
    }

    /// The loaded score, read fresh from its engine when the cache was dropped.
    pub fn loaded(&self) -> Option<ScoreSummary> {
        let fallback = self.loaded.borrow().as_ref()?.summary.clone();
        Some(
            self.scores()
                .ok()
                .and_then(|scores| scores.first().cloned())
                .unwrap_or(fallback),
        )
    }

    /// Counts swaps of the loaded score; tasks that outlive one compare it and drop their result.
    pub fn generation(&self) -> u64 {
        self.generation.get()
    }

    /// Whether takes are hidden until rated. The setting belongs to the player, not to a score.
    pub fn ear_training(&self) -> bool {
        self.ear_training.get()
    }

    /// Whether the milliseconds show as a byline under each onset fraction. Off by default; it
    /// belongs to the player like the ear-training setting and no engine knows it.
    pub fn show_milliseconds(&self) -> bool {
        self.show_milliseconds.get()
    }

    /// Stores the setting and tells the pages, which show every onset figure again.
    pub fn set_show_milliseconds(&self, show: bool) {
        if self.show_milliseconds.replace(show) != show {
            self.notify();
        }
    }

    /// How far the cents scale of a note's details reaches. Presentation only: it belongs to the
    /// player like the milliseconds setting and no engine knows it.
    pub fn cents_range(&self) -> CentsRange {
        self.cents_range.get()
    }

    /// Stores the range and tells the pages, which redraw every scale.
    pub fn set_cents_range(&self, range: CentsRange) {
        if self.cents_range.replace(range) != range {
            self.notify();
        }
    }

    /// How far the onset scale of a note's details reaches.
    pub fn onset_range(&self) -> OnsetRange {
        self.onset_range.get()
    }

    /// Stores the range and tells the pages, which redraw every scale.
    pub fn set_onset_range(&self, range: OnsetRange) {
        if self.onset_range.replace(range) != range {
            self.notify();
        }
    }

    /// The settings the ear-training gate reads.
    pub fn settings(&self) -> Settings {
        Settings {
            ear_training_enabled: self.ear_training.get(),
        }
    }

    /// Stores the setting and gives it to the engines that exist.
    pub fn set_ear_training(&self, enabled: bool) -> Result<()> {
        let update = SettingsUpdate {
            ear_training_enabled: Some(enabled),
        };
        for slot in [&self.loaded, &self.staged] {
            if let Some(held) = slot.borrow().as_ref() {
                held.engine.set_settings(update)?;
            }
        }
        self.ear_training.set(enabled);
        Ok(())
    }

    /// Makes the staged score the loaded one and shuts the old engine down. Everything the
    /// session remembers about the old score is dropped. `None` when nothing is staged.
    pub fn commit_staged(&self) -> Option<ScoreSummary> {
        let staged = self.staged.borrow_mut().take()?;
        let summary = staged.summary.clone();
        self.install(staged);
        self.notify();
        Some(summary)
    }

    /// Shuts the staged engine down; the loaded score stays as it is.
    pub fn discard_staged(&self) {
        if let Some(staged) = self.staged.borrow_mut().take() {
            staged.engine.shutdown();
        }
    }

    /// Replaces the loaded score and forgets everything that belonged to the old one.
    fn install(&self, new: Loaded) {
        self.generation.set(self.generation.get() + 1);
        if let Some(source) = self.polling.borrow_mut().take() {
            source.remove();
        }
        self.attach_queue.borrow_mut().clear();
        self.media_failures.borrow_mut().clear();
        self.report_history.borrow_mut().clear();
        self.notation_cache.borrow_mut().clear();
        self.forget_scores();
        let old = self.loaded.borrow_mut().replace(new);
        if let Some(old) = old {
            old.engine.shutdown();
        }
    }

    /// `callback` runs after anything the UI shows may have changed: imports, review changes,
    /// new takes, finished attaches and every polling step.
    pub fn connect_changed(&self, callback: impl Fn() + 'static) -> ChangeHandler {
        let id = self.next_handler.get();
        self.next_handler.set(id + 1);
        self.handlers.borrow_mut().push((id, Rc::new(callback)));
        ChangeHandler(id)
    }

    /// Removes a callback added by [`connect_changed`](Session::connect_changed).
    pub fn disconnect_changed(&self, handler: ChangeHandler) {
        self.handlers
            .borrow_mut()
            .retain(|(id, _)| *id != handler.0);
    }

    /// Runs every change callback.
    fn notify(&self) {
        let callbacks: Vec<_> = self
            .handlers
            .borrow()
            .iter()
            .map(|(_, f)| f.clone())
            .collect();
        for callback in callbacks {
            callback();
        }
    }

    /// Drops the cached score list and scores, so the next read asks the engine.
    fn forget_scores(&self) {
        self.scores.borrow_mut().take();
        self.score_cache.borrow_mut().clear();
    }

    /// Opens a score file. The caller has moved `pending` to `Importing` (`start`,
    /// `confirm_origin` or `choose_part`); it is finished here with the outcome.
    pub async fn import(&self, pending: &mut PendingImport) -> ImportReply {
        self.import_with(pending, None).await
    }

    /// Like [`import`](Session::import), with an OMR sidecar the player chose explicitly.
    ///
    /// The file goes into a new engine. It becomes the loaded score at once when none is loaded;
    /// otherwise it is staged for the caller to commit or discard.
    pub async fn import_with(
        &self,
        pending: &mut PendingImport,
        sidecar: Option<PathBuf>,
    ) -> ImportReply {
        let mut request = pending.request();
        request.sidecar_path = sidecar;
        let file = file_name(&request.path);
        self.discard_staged();
        let mut config = self.config.clone();
        config.ear_training_enabled = self.ear_training.get();
        let engine = match Engine::new(config) {
            Ok(engine) => engine,
            Err(err) => {
                let reply = self.import_failure(&err, &file);
                pending.finish(reply.outcome());
                return reply;
            }
        };
        let importing = engine.clone();
        let result = gio::spawn_blocking(move || importing.import_score(request)).await;
        let reply = match result {
            Ok(Ok(summary)) => self.take_import(engine, summary),
            Ok(Err(err)) => {
                engine.shutdown();
                self.import_failure(&err, &file)
            }
            Err(_) => {
                engine.shutdown();
                ImportReply::Failed(tr("The score could not be imported."))
            }
        };
        pending.finish(reply.outcome());
        if matches!(reply, ImportReply::Imported(_)) {
            self.notify();
        }
        reply
    }

    /// Files an imported score as loaded, staged or already loaded.
    fn take_import(&self, engine: Engine, summary: ScoreSummary) -> ImportReply {
        let current = self.loaded.borrow().as_ref().map(|l| l.summary.clone());
        let Some(current) = current else {
            self.install(Loaded {
                engine,
                summary: summary.clone(),
            });
            return ImportReply::Imported(summary);
        };
        if current.source.sha256 == summary.source.sha256 {
            engine.shutdown();
            return ImportReply::AlreadyLoaded;
        }
        *self.staged.borrow_mut() = Some(Loaded {
            engine,
            summary: summary.clone(),
        });
        ImportReply::Staged(summary)
    }

    /// Turns an engine error into the reply the import dialogs act on; `file` names the score in
    /// the sentence.
    fn import_failure(&self, err: &Error, file: &str) -> ImportReply {
        match err.kind {
            ErrorKind::AmbiguousPart => {
                let parts = parts_of(err);
                if parts.is_empty() {
                    ImportReply::Failed(err.message.clone())
                } else {
                    ImportReply::NeedsPart(parts)
                }
            }
            _ => {
                let ctx = ErrorContext {
                    file: Some(file),
                    ..ErrorContext::default()
                };
                ImportReply::Failed(error_sentence(err, &ctx))
            }
        }
    }

    /// Every score in import order. Cached until an import, review change or new take.
    pub fn scores(&self) -> Result<Rc<Vec<ScoreSummary>>> {
        if let Some(cached) = self.scores.borrow().as_ref() {
            return Ok(cached.clone());
        }
        let Ok(engine) = self.engine() else {
            return Ok(Rc::new(Vec::new()));
        };
        let fresh = Rc::new(engine.scores()?);
        *self.scores.borrow_mut() = Some(fresh.clone());
        Ok(fresh)
    }

    /// The summary of one score, from the cached list.
    ///
    /// # Errors
    /// `NotFound` when no score has this id.
    pub fn summary(&self, id: &ScoreId) -> Result<ScoreSummary> {
        self.scores()?
            .iter()
            .find(|s| &s.id == id)
            .cloned()
            .ok_or_else(|| Error::new(ErrorKind::NotFound, format!("unknown score {id}")))
    }

    /// The score with its measures, notes, playing order and sections.
    pub fn score(&self, id: &ScoreId) -> Result<Rc<Score>> {
        if let Some(cached) = self.score_cache.borrow().get(id) {
            return Ok(cached.clone());
        }
        let fresh = Rc::new(self.engine()?.score(id, Include::ALL)?);
        self.score_cache
            .borrow_mut()
            .insert(id.clone(), fresh.clone());
        Ok(fresh)
    }

    /// The written notation, which never changes after import.
    pub fn notation(&self, id: &ScoreId) -> Result<Rc<Notation>> {
        if let Some(cached) = self.notation_cache.borrow().get(id) {
            return Ok(cached.clone());
        }
        let fresh = Rc::new(self.engine()?.notation(id)?);
        self.notation_cache
            .borrow_mut()
            .insert(id.clone(), fresh.clone());
        Ok(fresh)
    }

    /// Sets the score's review status and tells the UI.
    pub fn set_review_status(&self, id: &ScoreId, status: ReviewStatus) -> Result<ScoreSummary> {
        let summary = self.engine()?.set_review_status(id, status)?;
        self.forget_scores();
        self.notify();
        Ok(summary)
    }

    /// Creates a take for each file at once, then copies the files one after the other in the
    /// background and starts each take's analysis when its media is complete. Refused with a
    /// sentence, without calling the engine, for an inconsistent score.
    pub fn add_takes(
        self: &Rc<Self>,
        score: &ScoreId,
        paths: &[PathBuf],
    ) -> std::result::Result<Vec<Take>, String> {
        let summary = self.summary(score).map_err(|e| e.message)?;
        if let Some(sentence) = takes_refusal(&summary) {
            return Err(sentence);
        }
        let engine = self.engine().map_err(|e| e.message)?;
        let mut created = Vec::new();
        let mut failure = None;
        for path in paths {
            match engine.create_take(score, Some(file_name(path))) {
                Ok(take) => {
                    self.attach_queue.borrow_mut().push_back(PendingMedia {
                        take_id: take.id.clone(),
                        path: path.clone(),
                    });
                    created.push(take);
                }
                Err(err) => {
                    failure = Some(err.message);
                    break;
                }
            }
        }
        if created.is_empty()
            && let Some(message) = failure
        {
            return Err(message);
        }
        self.forget_scores();
        self.notify();
        self.drain_attach_queue();
        Ok(created)
    }

    /// Copies `path` into a take whose earlier media was rejected.
    pub fn retry_media(self: &Rc<Self>, take: &TakeId, path: PathBuf) {
        self.media_failures.borrow_mut().remove(take);
        {
            let mut queue = self.attach_queue.borrow_mut();
            queue.retain(|m| &m.take_id != take);
            queue.push_back(PendingMedia {
                take_id: take.clone(),
                path,
            });
        }
        self.notify();
        self.drain_attach_queue();
    }

    /// Whether files are being copied now or are waiting for it.
    pub fn attaching(&self) -> bool {
        self.attach_running.get()
    }

    /// Why the last attach of `take` failed, naming the file.
    pub fn media_failure(&self, take: &TakeId) -> Option<String> {
        self.media_failures.borrow().get(take).cloned()
    }

    /// Copies queued media one file at a time; a second call while a drain runs does nothing.
    fn drain_attach_queue(self: &Rc<Self>) {
        if self.attach_running.replace(true) {
            return;
        }
        let session = self.clone();
        glib::spawn_future_local(async move {
            loop {
                let next = session.attach_queue.borrow_mut().pop_front();
                let Some(media) = next else { break };
                session.attach_one(media).await;
            }
            session.attach_running.set(false);
        });
    }

    /// Copies one file into its take, then starts the analysis or records why it was rejected.
    async fn attach_one(self: &Rc<Self>, media: PendingMedia) {
        let name = file_name(&media.path);
        let generation = self.generation.get();
        let Ok(engine) = self.engine() else { return };
        let started = engine.clone();
        let take = media.take_id.clone();
        let source = Arc::new(FileSource::new(media.path));
        let attached = gio::spawn_blocking(move || started.attach_source(&take, source)).await;
        if self.generation.get() != generation {
            return;
        }
        match attached {
            Ok(Ok(_)) => {
                self.media_failures.borrow_mut().remove(&media.take_id);
                let _ = self.begin_analysis(&media.take_id);
            }
            Ok(Err(err)) => {
                let ctx = ErrorContext {
                    file: Some(&name),
                    ..ErrorContext::default()
                };
                let sentence = error_sentence(&err, &ctx);
                self.media_failures
                    .borrow_mut()
                    .insert(media.take_id, sentence);
            }
            Err(_) => {
                let sentence = tr("“{file}” could not be copied.").replace("{file}", &name);
                self.media_failures
                    .borrow_mut()
                    .insert(media.take_id, sentence);
            }
        }
        self.notify();
    }

    /// Starts an analysis and makes sure its progress is polled.
    fn begin_analysis(self: &Rc<Self>, take: &TakeId) -> Result<Analysis> {
        let analysis = self.engine()?.start_analysis(take)?;
        self.ensure_polling();
        Ok(analysis)
    }

    /// Queues a new analysis of a complete take. Earlier reports stay available.
    pub fn analyse_again(self: &Rc<Self>, take: &TakeId) -> std::result::Result<Analysis, String> {
        match self.begin_analysis(take) {
            Ok(analysis) => {
                self.notify();
                Ok(analysis)
            }
            Err(err) => Err(self.analysis_refusal(take, &err)),
        }
    }

    /// The sentence for an engine refusal to start an analysis.
    fn analysis_refusal(&self, take: &TakeId, err: &Error) -> String {
        let measures = (err.kind == ErrorKind::ScoreInconsistent)
            .then(|| {
                let score = self.engine().ok()?.take(take).ok()?.score_id;
                self.summary(&score).ok().map(|s| inconsistent_measures(&s))
            })
            .flatten();
        let ctx = ErrorContext {
            inconsistent_measures: measures,
            ..ErrorContext::default()
        };
        error_sentence(err, &ctx)
    }

    /// Reads the engine again, records reports of analyses that finished, and tells the UI.
    /// Starts polling when some analysis is queued or running.
    pub fn refresh(self: &Rc<Self>) {
        self.forget_scores();
        let active = self.scan();
        self.notify();
        if active {
            self.ensure_polling();
        }
    }

    /// Whether some analysis is queued or running. Takes whose analysis just finished get their
    /// report recorded, except under ear training: there the take page asks for it, after the
    /// player has rated, and asking earlier would lock the rating.
    fn scan(&self) -> bool {
        let Ok(engine) = self.engine() else {
            return false;
        };
        let Ok(scores) = engine.scores() else {
            return false;
        };
        let fetch = !self.ear_training.get();
        let mut active = false;
        for score in scores {
            for take in engine.takes(&score.id).unwrap_or_default() {
                let analyses = engine.analyses(&take.id).unwrap_or_default();
                let Some(latest) = analyses.last() else {
                    continue;
                };
                active |= is_active(latest);
                if fetch
                    && latest.state == AnalysisState::Succeeded
                    && self.last_analysis_recorded(&take.id) != Some(latest.id.clone())
                {
                    let _ = self.take_report(&take.id);
                }
            }
        }
        active
    }

    /// The analysis behind the newest report held for the take.
    fn last_analysis_recorded(&self, take: &TakeId) -> Option<AnalysisId> {
        let history = self.report_history.borrow();
        history.get(take)?.last().map(|r| r.analysis_id.clone())
    }

    /// Starts the polling source unless one runs or the session is closed.
    ///
    /// The source holds only a weak reference, so it ends when the session is dropped.
    fn ensure_polling(self: &Rc<Self>) {
        if self.closed.get() || self.polling.borrow().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local(POLL_INTERVAL, move || {
            let Some(session) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let active = session.scan();
            if !active {
                // Returning Break destroys the source, so it must not be removed again.
                session.polling.borrow_mut().take();
            }
            session.notify();
            if active {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
        *self.polling.borrow_mut() = Some(source);
    }

    /// The take's report for display, or `None` while the ear-training gate holds it back. The
    /// engine is not asked for a gated take. A new report is added to the history.
    pub fn take_report(&self, take: &TakeId) -> Result<Option<TakeReport>> {
        let engine = self.engine()?;
        let settings = self.settings();
        let current = engine.take(take)?;
        let returned = self
            .report_history
            .borrow()
            .get(take)
            .is_some_and(|h| !h.is_empty());
        if matches!(
            gate(&settings, &current, returned),
            Visibility::Hidden { .. }
        ) {
            return Ok(None);
        }
        match engine.take_report(take) {
            Ok(report) => {
                self.record(&report);
                Ok(Some(report))
            }
            Err(err) if err.kind == ErrorKind::RatingRequired => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Adds the report to the take's history unless it is already there.
    fn record(&self, report: &TakeReport) {
        let take = &report.take_id;
        if self
            .report_history
            .borrow()
            .get(take)
            .is_some_and(|h| h.iter().any(|r| r.report_id == report.common.id))
        {
            return;
        }
        let Some(analysis) = self
            .engine()
            .ok()
            .and_then(|e| e.analyses(take).ok())
            .and_then(|all| all.into_iter().find(|a| a.id == report.analysis_id))
        else {
            return;
        };
        self.report_history
            .borrow_mut()
            .entry(take.clone())
            .or_default()
            .push(ReportRecord {
                report_id: report.common.id.clone(),
                analysis_id: analysis.id,
                versions: analysis.versions,
                result_digest: analysis.result_digest,
            });
    }

    /// The reports the app has received for the take, oldest first.
    pub fn report_records(&self, take: &TakeId) -> Vec<ReportRecord> {
        self.report_history
            .borrow()
            .get(take)
            .cloned()
            .unwrap_or_default()
    }

    /// The take's latest report, which a failed analysis keeps in view.
    pub fn earlier_report(&self, take: &TakeId) -> Option<ReportId> {
        self.report_history
            .borrow()
            .get(take)?
            .last()
            .map(|r| r.report_id.clone())
    }

    /// An earlier report of a take, as the engine built it.
    pub fn report_by_id(&self, id: &ReportId) -> Result<TakeReport> {
        match self.engine()?.report(id)? {
            hindsight_core::Report::Take(report) => Ok(*report),
            hindsight_core::Report::Aggregate(_) => Err(Error::new(
                ErrorKind::InvalidArgument,
                format!("report {id} is not a take report"),
            )),
        }
    }
}

/// The sentence for a recording that could not start.
fn recording_start_sentence(err: &SourceError) -> String {
    let failure = match err.kind {
        SourceErrorKind::Unavailable => {
            RecordingFailure::from_unavailable(&err.message).unwrap_or(RecordingFailure::Other)
        }
        SourceErrorKind::StreamFailed => RecordingFailure::StartFailed,
        _ => RecordingFailure::Other,
    };
    recording_failure_sentence(&failure, &err.message)
}

/// The sentence for a recording that could not be written.
fn recording_write_sentence(err: &SourceError) -> String {
    let failure = match err.kind {
        SourceErrorKind::Unavailable => {
            RecordingFailure::from_unavailable(&err.message).unwrap_or(RecordingFailure::Other)
        }
        _ => RecordingFailure::WriteFailed,
    };
    recording_failure_sentence(&failure, &err.message)
}

/// The sentence for a recording that ended without the player's Stop.
pub fn recording_end_sentence(state: &RecordingState, limit_seconds: u32) -> Option<String> {
    match state {
        RecordingState::Stopped(hindsight_io::StopReason::LimitReached) => {
            Some(recording_failure_sentence(
                &RecordingFailure::LimitReached {
                    seconds: limit_seconds,
                },
                "",
            ))
        }
        RecordingState::Failed(err, has_audio) => {
            let failure = RecordingFailure::InputLost {
                has_audio: *has_audio,
            };
            Some(recording_failure_sentence(&failure, &err.message))
        }
        _ => None,
    }
}

/// The parts an ambiguous-part error offers; empty when the error lists none.
fn parts_of(err: &Error) -> Vec<PartChoice> {
    err.detail
        .get("parts")
        .and_then(|v| v.as_array())
        .map(|parts| {
            parts
                .iter()
                .filter_map(|p| {
                    Some(PartChoice {
                        id: p.get("id")?.as_str()?.to_string(),
                        name: p.get("name")?.as_str()?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}
