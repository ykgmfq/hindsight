//! Helpers shared by the test binaries that need fixtures, an engine or a running main context.
#![allow(dead_code)]

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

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

/// The path of a score fixture.
pub fn score(name: &str) -> PathBuf {
    scores_dir().join(name)
}

/// The path of a media fixture.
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

/// Runs the main loop until `probe` has given the same value four times, 30 ms apart, and
/// returns it. For sizes, which follow a change only with the next frame.
pub fn settled<T: PartialEq>(mut probe: impl FnMut() -> T) -> T {
    let mut last = probe();
    let mut same = 0;
    for _ in 0..100 {
        run_until(Duration::from_millis(30), || false);
        let now = probe();
        if now == last {
            same += 1;
            if same >= 4 {
                break;
            }
        } else {
            same = 0;
            last = now;
        }
    }
    last
}

/// A directory removed on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    /// A fresh directory whose name carries `label`, the process id and a counter.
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

    /// The directory's path.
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
    /// A session with the default configuration.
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

/// What the player's files looked like when a test began watching: name, sha256, mtime and size
/// of every file in the directory. The digest comes from the system's `sha256sum`.
pub struct Untouched {
    dir: PathBuf,
    before: Vec<(String, String, SystemTime, u64)>,
}

impl Untouched {
    /// Records the files of `dir` as they are now.
    pub fn watch(dir: &Path) -> Untouched {
        Untouched {
            dir: dir.to_path_buf(),
            before: Untouched::snapshot(dir),
        }
    }

    /// Name, digest, mtime and size of every file in `dir`, sorted.
    fn snapshot(dir: &Path) -> Vec<(String, String, SystemTime, u64)> {
        let mut files: Vec<_> = fs::read_dir(dir)
            .expect("read the watched directory")
            .map(|entry| {
                let path = entry.expect("directory entry").path();
                let meta = fs::metadata(&path).expect("file metadata");
                let out = Command::new("sha256sum")
                    .arg(&path)
                    .output()
                    .expect("sha256sum runs");
                assert!(
                    out.status.success(),
                    "sha256sum failed on {}",
                    path.display()
                );
                let digest = String::from_utf8_lossy(&out.stdout)
                    .split_whitespace()
                    .next()
                    .expect("a digest")
                    .to_string();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                (name, digest, meta.modified().expect("mtime"), meta.len())
            })
            .collect();
        files.sort();
        files
    }

    /// Fails when a file was changed, replaced, added or removed since `watch`.
    pub fn assert_unchanged(&self, step: &str) {
        assert_eq!(
            Untouched::snapshot(&self.dir),
            self.before,
            "{step}: the player's files changed"
        );
    }
}
