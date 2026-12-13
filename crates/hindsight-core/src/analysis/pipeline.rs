//! The analysis pipeline (filled in with the analysis stories).

/// Version of the analysis algorithms and every constant and threshold they use (research R16).
pub const ANALYSIS_VERSION: &str = "1.0.0";

use crate::store::Store;
use crate::worker::{JobFn, ProgressSink, Worker};
use std::sync::Arc;

/// Start the engine's analysis worker. The job body is plugged in with the pipeline.
pub(crate) fn spawn_worker(store: Arc<dyn Store>) -> Worker {
    let sink_store = Arc::clone(&store);
    let sink: ProgressSink = Arc::new(move |id, progress| {
        sink_store.update_analysis(id, &mut |a| a.progress = progress);
    });
    let run: JobFn = Arc::new(|_id, _ctl| {});
    Worker::spawn(run, sink)
}
