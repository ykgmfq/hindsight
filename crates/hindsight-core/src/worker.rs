//! The analysis worker (ADR 0008): one dedicated thread fed by a FIFO queue, a cancellation
//! flag checked at stage boundaries and a progress sink.

use crate::types::{AnalysisId, Progress, Stage};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// Writes progress for a job (stage and fraction only).
pub(crate) type ProgressSink = Arc<dyn Fn(&AnalysisId, Progress) + Send + Sync>;

/// The body of a job. It receives the job's id and a control handle.
pub(crate) type JobFn = Arc<dyn Fn(&AnalysisId, &JobCtl) + Send + Sync>;

/// Handle a running job uses to report progress and to see whether it has been cancelled.
pub(crate) struct JobCtl {
    id: AnalysisId,
    cancel: Arc<AtomicBool>,
    sink: ProgressSink,
}

impl JobCtl {
    /// True once the engine is shutting down. Checked at stage boundaries.
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// Report progress. Stage and fraction only.
    pub fn progress(&self, stage: Stage, fraction: f64) {
        (self.sink)(
            &self.id,
            Progress {
                stage,
                fraction: fraction.clamp(0.0, 1.0),
            },
        );
    }
}

/// Handle to the worker thread and its queue.
pub(crate) struct Worker {
    tx: Mutex<Option<Sender<AnalysisId>>>,
    cancel: Arc<AtomicBool>,
    handle: Mutex<Option<JoinHandle<()>>>,
}

impl Worker {
    /// Start the worker thread.
    pub fn spawn(run: JobFn, sink: ProgressSink) -> Worker {
        let (tx, rx) = mpsc::channel::<AnalysisId>();
        let cancel = Arc::new(AtomicBool::new(false));
        let thread_cancel = Arc::clone(&cancel);
        let handle = std::thread::Builder::new()
            .name("hindsight-analysis".into())
            .spawn(move || {
                while let Ok(id) = rx.recv() {
                    if thread_cancel.load(Ordering::SeqCst) {
                        // Queued jobs are cancelled on shutdown.
                        continue;
                    }
                    let ctl = JobCtl {
                        id: id.clone(),
                        cancel: Arc::clone(&thread_cancel),
                        sink: Arc::clone(&sink),
                    };
                    // A panicking job must not take the worker down with it.
                    let _ =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&id, &ctl)));
                }
            })
            .expect("spawn analysis worker");
        Worker {
            tx: Mutex::new(Some(tx)),
            cancel,
            handle: Mutex::new(Some(handle)),
        }
    }

    /// Queue a job. Returns false after shutdown.
    pub fn submit(&self, id: AnalysisId) -> bool {
        match self.tx.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
            Some(tx) => tx.send(id).is_ok(),
            None => false,
        }
    }

    /// Cancel queued jobs, stop the running job at its next stage boundary and join the thread.
    pub fn shutdown(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        self.tx.lock().unwrap_or_else(|p| p.into_inner()).take();
        let handle = self.handle.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(h) = handle
            && h.thread().id() != std::thread::current().id()
        {
            let _ = h.join();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    /// A progress sink that discards progress.
    fn sink() -> ProgressSink {
        Arc::new(|_, _| {})
    }

    #[test]
    fn runs_jobs_in_fifo_order() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s2 = Arc::clone(&seen);
        let w = Worker::spawn(
            Arc::new(move |id, _| {
                s2.lock().unwrap().push(id.clone());
            }),
            sink(),
        );
        let ids: Vec<AnalysisId> = (0..20).map(|_| AnalysisId::generate()).collect();
        for id in &ids {
            assert!(w.submit(id.clone()));
        }
        w.shutdown_after_drain_for_test();
        assert_eq!(*seen.lock().unwrap(), ids);
    }

    impl Worker {
        /// Test helper: close the queue and wait, without cancelling.
        fn shutdown_after_drain_for_test(&self) {
            self.tx.lock().unwrap().take();
            if let Some(h) = self.handle.lock().unwrap().take() {
                h.join().unwrap();
            }
        }
    }

    #[test]
    fn cancellation_stops_the_running_job_and_drops_queued_ones() {
        let started = Arc::new(AtomicUsize::new(0));
        let finished = Arc::new(AtomicUsize::new(0));
        let (s, f) = (Arc::clone(&started), Arc::clone(&finished));
        let w = Worker::spawn(
            Arc::new(move |_, ctl| {
                s.fetch_add(1, Ordering::SeqCst);
                while !ctl.is_cancelled() {
                    std::thread::sleep(Duration::from_millis(2));
                }
                f.fetch_add(1, Ordering::SeqCst);
            }),
            sink(),
        );
        w.submit(AnalysisId::generate());
        w.submit(AnalysisId::generate());
        while started.load(Ordering::SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(2));
        }
        w.shutdown();
        assert_eq!(started.load(Ordering::SeqCst), 1);
        assert_eq!(finished.load(Ordering::SeqCst), 1);
        assert!(!w.submit(AnalysisId::generate()));
    }

    #[test]
    fn drop_joins_the_thread() {
        let done = Arc::new(AtomicBool::new(false));
        let d = Arc::clone(&done);
        let w = Worker::spawn(
            Arc::new(move |_, _| {
                std::thread::sleep(Duration::from_millis(30));
                d.store(true, Ordering::SeqCst);
            }),
            sink(),
        );
        w.submit(AnalysisId::generate());
        std::thread::sleep(Duration::from_millis(10));
        drop(w);
        assert!(done.load(Ordering::SeqCst));
    }
}
