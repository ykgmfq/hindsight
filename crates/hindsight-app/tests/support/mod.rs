//! Helpers shared by the test binaries that need fixtures, an engine or a running main context.
#![allow(dead_code)]

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use hindsight_app::session::Session;
use hindsight_core::EngineConfig;

/// Score fixtures of the engine crate.
pub fn scores_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../hindsight-core/tests/fixtures/scores")
}

/// Media fixtures of the io crate.
pub fn media_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../hindsight-io/tests/fixtures/media")
}

pub fn score(name: &str) -> PathBuf {
    scores_dir().join(name)
}

pub fn media(name: &str) -> PathBuf {
    media_dir().join(name)
}

/// Runs the default main context until `done` returns true. False when `timeout` passed first.
pub fn run_until(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let context = glib::MainContext::default();
    let deadline = Instant::now() + timeout;
    while !done() {
        if Instant::now() >= deadline {
            return false;
        }
        if !context.iteration(false) {
            thread::sleep(Duration::from_millis(2));
        }
    }
    true
}

/// Like [`run_until`], with a generous default timeout.
pub fn wait_for(done: impl FnMut() -> bool) -> bool {
    run_until(Duration::from_secs(10), done)
}

/// Processes everything that is ready now, including work the last call scheduled.
pub fn settle() {
    let context = glib::MainContext::default();
    let ticks = Cell::new(0);
    run_until(Duration::from_millis(200), || {
        ticks.set(ticks.get() + 1);
        ticks.get() > 3 && !context.pending()
    });
}

/// A directory removed on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(label: &str) -> TempDir {
        thread_local!(static COUNTER: Cell<u32> = const { Cell::new(0) });
        let n = COUNTER.with(|c| {
            c.set(c.get() + 1);
            c.get()
        });
        let path =
            std::env::temp_dir().join(format!("hindsight-app-{label}-{}-{n}", std::process::id()));
        fs::create_dir_all(&path).expect("create temporary directory");
        TempDir(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A session over a real engine whose work directory lives in a temporary directory.
pub struct TestSession {
    pub session: Rc<Session>,
    _dir: TempDir,
}

impl TestSession {
    pub fn new() -> TestSession {
        TestSession::with_config(EngineConfig::default())
    }

    /// `config.work_dir` is replaced by the temporary directory.
    pub fn with_config(mut config: EngineConfig) -> TestSession {
        let dir = TempDir::new("work");
        config.work_dir = Some(dir.path().to_path_buf());
        let session = Session::with_config(config).expect("engine starts");
        TestSession {
            session: Rc::new(session),
            _dir: dir,
        }
    }
}

impl TestSession {
    /// The engine's work directory, where it keeps the stored copies of recordings.
    pub fn work_dir(&self) -> &Path {
        self._dir.path()
    }
}

impl Drop for TestSession {
    fn drop(&mut self) {
        self.session.shutdown();
    }
}
