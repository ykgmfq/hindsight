//! The analysis pipeline (ADR 0004, ADR 0005, ADR 0007) and the job that runs it on the
//! worker thread.
//!
//! `run` reports progress and checks for cancellation at stage boundaries only.

use super::{align, confidence, digest, onset, pyin, refine, segment, tuning};
use crate::error::Error;
use crate::report::{intonation, rhythm};
use crate::score::model::ScoreStructure;
use crate::sources::{self, Ending, ReadPlan, Sources};
use crate::store::Store;
use crate::types::{
    Analysis, AnalysisId, AnalysisResult, AnalysisState, Outcome, Reason, Stage, TakeState,
    Timestamp,
};
use crate::worker::{JobCtl, JobFn, ProgressSink, Worker};
use hindsight_audio::{AudioSource, SAMPLE_RATE};
use std::sync::Arc;

/// Version of the analysis algorithms and every constant and threshold they use (ADR 0007).
pub const ANALYSIS_VERSION: &str = "1.2.0";

/// Audio shorter than this (seconds) is `too_short` (spec.md, Edge cases).
const MIN_SECONDS: f64 = 1.0;
/// A peak below this amplitude is `silent` (spec.md, Edge cases).
const SILENCE_PEAK: f32 = 0.001;
/// Fewer pitched notes than this is `no_pitched_notes` (spec.md, Edge cases).
const MIN_NOTES: usize = 3;

/// What a running pipeline needs from its job: progress and cancellation.
pub(crate) trait Control {
    /// True when the job should stop at the next stage boundary.
    fn is_cancelled(&self) -> bool;
    /// Report progress (stage and fraction of the whole job).
    fn progress(&self, stage: Stage, fraction: f64);
}

impl Control for JobCtl {
    fn is_cancelled(&self) -> bool {
        JobCtl::is_cancelled(self)
    }
    fn progress(&self, stage: Stage, fraction: f64) {
        JobCtl::progress(self, stage, fraction);
    }
}

/// What the pipeline analyses.
pub(crate) struct Inputs<'a> {
    /// The take's audio source; the pipeline opens one stream from it.
    pub source: Arc<dyn AudioSource>,
    /// The description's duration, for progress and pre-allocation only.
    pub duration_hint: f64,
    /// The exact length the source promised, if it did.
    pub exact_samples: Option<u64>,
    /// The longest accepted audio, in seconds.
    pub max_seconds: u32,
    /// The score the take is analysed against.
    pub score: &'a ScoreStructure,
}

/// An analysis that failed itself, as opposed to one whose take cannot be analysed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Failure {
    pub code: String,
    pub message: String,
}

impl From<Error> for Failure {
    fn from(e: Error) -> Failure {
        Failure {
            code: e.kind.reason().to_string(),
            message: e.message,
        }
    }
}

/// The finished analysis, before it is stored.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Verdict {
    /// The decoder version label reported by the stream that was read, if one was opened.
    pub decoder: Option<String>,
    pub outcome: Outcome,
    pub reason: Option<Reason>,
    pub result: Option<AnalysisResult>,
    pub digest: String,
}

impl Verdict {
    /// Build a verdict and compute its digest.
    fn new(outcome: Outcome, reason: Option<Reason>, result: Option<AnalysisResult>) -> Verdict {
        let digest = digest::result_digest(outcome, result.as_ref());
        Verdict {
            decoder: None,
            outcome,
            reason,
            result,
            digest,
        }
    }

    /// A verdict without a result: the take is kept but cannot be analysed, for the given reason.
    fn not_analysable(code: &str, message: impl Into<String>) -> Verdict {
        Verdict::new(
            Outcome::NotAnalysable,
            Some(Reason::new(code, message)),
            None,
        )
    }
}

/// Progress fractions at which each stage starts.
fn stage_start(stage: Stage) -> f64 {
    match stage {
        Stage::Queued => 0.0,
        Stage::Decoding => 0.0,
        Stage::Pitch => 0.2,
        Stage::Onsets => 0.6,
        Stage::Aligning => 0.7,
        Stage::Reporting => 0.9,
        Stage::Done => 1.0,
    }
}

/// Enter a stage: stop if cancelled, otherwise report it.
fn enter(ctl: &dyn Control, stage: Stage) -> bool {
    if ctl.is_cancelled() {
        return false;
    }
    ctl.progress(stage, stage_start(stage));
    true
}

/// Run the pipeline. `Ok(None)` means the job was cancelled at a stage boundary. An `Err` is a
/// failure of the analysis itself (it becomes `failed`); problems with the take or its source are
/// `not_analysable` verdicts instead, except for the kinds that `sources::ending` maps to `failed`.
pub(crate) fn run(inputs: &Inputs, ctl: &dyn Control) -> Result<Option<Verdict>, Failure> {
    if !enter(ctl, Stage::Decoding) {
        return Ok(None);
    }
    let span = stage_start(Stage::Pitch) - stage_start(Stage::Decoding);
    let plan = ReadPlan {
        max_seconds: inputs.max_seconds,
        duration_hint: inputs.duration_hint,
        exact_samples: inputs.exact_samples,
    };
    let read = inputs.source.open().and_then(|mut stream| {
        let decoder = stream.info().decoder.clone();
        sources::read_samples(&mut *stream, &plan, &mut |f| {
            ctl.progress(Stage::Decoding, f.clamp(0.0, 1.0) * span);
        })
        .map(|samples| (samples, decoder))
    });
    let (samples, decoder) = match read {
        Ok(read) => read,
        Err(e) => {
            return match sources::ending(e.kind) {
                Ending::NotAnalysable(code) => Ok(Some(Verdict::not_analysable(code, e.message))),
                Ending::Failed(code) => Err(Failure {
                    code: code.to_string(),
                    message: e.message,
                }),
            };
        }
    };
    let mut verdict = analyse(inputs, ctl, samples)?;
    if let Some(v) = verdict.as_mut() {
        v.decoder = Some(decoder);
    }
    Ok(verdict)
}

/// Run the stages on the samples of a stream.
fn analyse(
    inputs: &Inputs,
    ctl: &dyn Control,
    samples: Vec<f32>,
) -> Result<Option<Verdict>, Failure> {
    let duration = samples.len() as f64 / f64::from(SAMPLE_RATE);
    if duration < MIN_SECONDS {
        return Ok(Some(Verdict::not_analysable(
            "too_short",
            format!("the recording is {duration:.1} s long; at least {MIN_SECONDS:.0} s is needed"),
        )));
    }
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak < SILENCE_PEAK {
        return Ok(Some(Verdict::not_analysable(
            "silent",
            "the recording is silent (its peak is below -60 dBFS)",
        )));
    }

    if !enter(ctl, Stage::Pitch) {
        return Ok(None);
    }
    let track = pyin::track(&samples);
    let f0 = refine::refine(&track);
    drop(track);

    if !enter(ctl, Stage::Onsets) {
        return Ok(None);
    }
    let env = onset::analyse(&samples);
    drop(samples);
    let notes = segment::segment(&f0, &env);
    if notes.len() < MIN_NOTES {
        return Ok(Some(Verdict::not_analysable(
            "no_pitched_notes",
            format!(
                "found {} pitched note(s); at least {MIN_NOTES} are needed",
                notes.len()
            ),
        )));
    }

    if !enter(ctl, Stage::Aligning) {
        return Ok(None);
    }
    let events = align::events_from_score(inputs.score);
    if events.is_empty() {
        return Err(Error::internal("the score has no events to align to").into());
    }
    let tuned = tuning::estimate(&f0, &notes, &events);

    if !enter(ctl, Stage::Reporting) {
        return Ok(None);
    }
    let low = confidence::is_low(tuned.confidence);
    let mut measured = intonation::build(inputs.score, &notes, &tuned.alignment);
    let rhythm = rhythm::fit(&mut measured);
    if low {
        intonation::withhold_deviations(&mut measured);
    }
    let mut excluded = tuned.alignment.excluded_counts(&events);
    excluded.rhythm_unfitted = rhythm.unfitted;

    let result = AnalysisResult {
        duration_seconds: duration,
        tuning_offset_cents: tuned.offset_cents,
        alignment: confidence::alignment_info(tuned.confidence, &tuned.alignment),
        tempo: rhythm.tempo,
        matches: measured.into_iter().map(|m| m.m).collect(),
        extra_notes: tuned.alignment.extra_notes(&notes),
        missed_event_indices: tuned.alignment.missed.clone(),
        excluded_counts: excluded,
    };
    let verdict = if low {
        Verdict::new(
            Outcome::LowConfidence,
            Some(confidence::low_confidence_reason(tuned.confidence)),
            Some(result),
        )
    } else {
        Verdict::new(Outcome::Analysed, None, Some(result))
    };
    ctl.progress(Stage::Done, stage_start(Stage::Done));
    Ok(Some(verdict))
}

/// Record the end of a job that did not produce a verdict.
fn fail(store: &dyn Store, id: &AnalysisId, code: &str, message: String) {
    store.update_analysis(id, &mut |a| {
        a.state = AnalysisState::Failed;
        a.error = Some(Reason::new(code, message.clone()));
        a.finished_at = Some(Timestamp::now());
    });
}

/// Load the inputs of a job and run the pipeline on them; store the outcome.
fn execute(store: &dyn Store, sources: &Sources, max_seconds: u32, id: &AnalysisId, ctl: &JobCtl) {
    let Some(analysis) = store.update_analysis(id, &mut |a| {
        a.state = AnalysisState::Running;
        a.started_at = Some(Timestamp::now());
    }) else {
        return;
    };
    let Some(take) = store.take(&analysis.take_id) else {
        return fail(store, id, "internal", "the take is gone".into());
    };
    let Some(media) = take.media.as_ref() else {
        return fail(store, id, "internal", "the take has no media".into());
    };
    let Some((_, structure)) = store.score(&analysis.score_id) else {
        return fail(store, id, "internal", "the score is gone".into());
    };
    let Some(registered) = sources.get(&analysis.take_id) else {
        return fail(store, id, "internal", "the take has no audio source".into());
    };
    let inputs = Inputs {
        source: registered.source,
        duration_hint: media.duration_seconds,
        exact_samples: registered.exact_samples,
        max_seconds,
        score: &structure,
    };

    // A panic in the pipeline is an internal failure of this analysis only.
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&inputs, ctl)));
    match outcome {
        Ok(Ok(Some(v))) => {
            // The first success moves the take on; later ones leave it as it is.
            // This comes first, so that a client that sees the analysis succeed also sees the take analysed.
            let _ = store.update_take(&analysis.take_id, &mut |t| {
                if t.state == TakeState::Complete {
                    t.state = TakeState::Analysed;
                }
                Ok(())
            });
            store.update_analysis(id, &mut |a| {
                a.state = AnalysisState::Succeeded;
                if let Some(decoder) = &v.decoder {
                    a.versions.decoder.clone_from(decoder);
                }
                a.outcome = Some(v.outcome);
                a.outcome_reason = v.reason.clone();
                a.result = v.result.clone();
                a.result_digest = Some(v.digest.clone());
                a.progress.stage = Stage::Done;
                a.progress.fraction = 1.0;
                a.finished_at = Some(Timestamp::now());
            });
        }
        Ok(Ok(None)) => fail(store, id, "cancelled", "the engine shut down".into()),
        Ok(Err(e)) => fail(store, id, &e.code, e.message),
        Err(_) => fail(
            store,
            id,
            "internal",
            "the analysis stopped unexpectedly".into(),
        ),
    }
}

/// Start the engine's analysis worker with the pipeline as its job.
pub(crate) fn spawn_worker(
    store: Arc<dyn Store>,
    sources: Arc<Sources>,
    max_seconds: u32,
) -> Worker {
    let sink_store = Arc::clone(&store);
    let sink: ProgressSink = Arc::new(move |id, progress| {
        sink_store.update_analysis(id, &mut |a: &mut Analysis| a.progress = progress);
    });
    let run: JobFn = Arc::new(move |id, ctl| execute(&*store, &sources, max_seconds, id, ctl));
    Worker::spawn(run, sink)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hindsight_audio::{MemorySource, SourceError};
    use std::sync::Mutex;

    /// A control that records the stages it is told about and cancels once `cancel_at` was reached.
    struct Recorder {
        stages: Mutex<Vec<Stage>>,
        cancel_at: Option<Stage>,
    }

    impl Control for Recorder {
        fn is_cancelled(&self) -> bool {
            match self.cancel_at {
                Some(s) => self.stages.lock().unwrap().contains(&s),
                None => false,
            }
        }
        fn progress(&self, stage: Stage, _fraction: f64) {
            let mut v = self.stages.lock().unwrap();
            if v.last() != Some(&stage) {
                v.push(stage);
            }
        }
    }

    /// The G-major scale fixture, imported.
    fn scale() -> ScoreStructure {
        let mut req = crate::types::ImportScore::new(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/scores/scale_g_major.musicxml"),
        );
        req.detect_sidecar = false;
        req.provenance = Some(crate::types::DeclaredProvenance::HandAuthored);
        crate::score::import(&req).expect("import").structure
    }

    /// Inputs for `source`, with the limits of a default engine.
    fn inputs<'a>(source: Arc<dyn AudioSource>, score: &'a ScoreStructure) -> Inputs<'a> {
        Inputs {
            source,
            duration_hint: 1.0,
            exact_samples: None,
            max_seconds: 1800,
            score,
        }
    }

    #[test]
    fn a_stored_copy_that_changed_fails_the_analysis_with_its_own_code() {
        let score = scale();
        let rec = Recorder {
            stages: Mutex::new(Vec::new()),
            cancel_at: None,
        };
        let source = MemorySource::refusing(SourceError::stored_copy_changed(
            "the stored copy of the take no longer matches its checksum",
        ));
        let failure = run(&inputs(Arc::new(source), &score), &rec).unwrap_err();
        assert_eq!(failure.code, "stored_copy_changed");
        assert!(failure.message.contains("checksum"));
        assert_eq!(*rec.stages.lock().unwrap(), vec![Stage::Decoding]);
    }

    #[test]
    fn an_undecodable_stream_is_a_decode_error_not_a_failure() {
        let score = scale();
        let rec = Recorder {
            stages: Mutex::new(Vec::new()),
            cancel_at: None,
        };
        let source = MemorySource::refusing(SourceError::undecodable_media("cannot be decoded"));
        let v = run(&inputs(Arc::new(source), &score), &rec)
            .unwrap()
            .unwrap();
        assert_eq!(v.outcome, Outcome::NotAnalysable);
        assert_eq!(v.reason.unwrap().code, "decode_error");
        assert!(v.result.is_none());
        assert_eq!(v.digest.len(), 64);
    }

    #[test]
    fn a_failing_stream_is_not_analysable_with_nothing_kept() {
        let score = scale();
        let rec = Recorder {
            stages: Mutex::new(Vec::new()),
            cancel_at: None,
        };
        let source = MemorySource::tone(220.0, 2.0).then_fail_at(1_000, "the disk went away");
        let v = run(&inputs(Arc::new(source), &score), &rec)
            .unwrap()
            .unwrap();
        assert_eq!(v.outcome, Outcome::NotAnalysable);
        assert_eq!(v.reason.unwrap().code, "source_failed");
        assert!(v.result.is_none());
    }

    #[test]
    fn a_cancelled_job_stops_at_the_first_boundary() {
        let score = scale();
        let rec = Recorder {
            stages: Mutex::new(vec![Stage::Decoding]),
            cancel_at: Some(Stage::Decoding),
        };
        let v = run(
            &inputs(Arc::new(MemorySource::tone(220.0, 2.0)), &score),
            &rec,
        )
        .unwrap();
        assert!(v.is_none());
    }

    #[test]
    fn stage_fractions_increase() {
        let order = [
            Stage::Decoding,
            Stage::Pitch,
            Stage::Onsets,
            Stage::Aligning,
            Stage::Reporting,
            Stage::Done,
        ];
        for w in order.windows(2) {
            assert!(stage_start(w[0]) < stage_start(w[1]));
        }
    }
}
