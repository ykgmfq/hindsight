//! Without a platform backend, or without a server for it, a capture source cannot be built
//! from the platform, and nothing is opened on the way.

use hindsight_io::{CaptureSource, SourceErrorKind};

/// The descriptors this process holds, as `(number, target)`.
#[cfg(target_os = "linux")]
fn open_descriptors() -> Vec<(String, String)> {
    let mut found: Vec<_> = std::fs::read_dir("/proc/self/fd")
        .expect("list descriptors")
        .map(|entry| {
            let entry = entry.expect("descriptor entry");
            let target = std::fs::read_link(entry.path())
                .map(|t| t.display().to_string())
                .unwrap_or_default();
            (entry.file_name().to_string_lossy().into_owned(), target)
        })
        .collect();
    found.sort();
    found
}

/// One test only, so that no other thread of this file opens a descriptor in between.
#[cfg(not(target_os = "linux"))]
#[test]
fn the_native_source_is_unavailable_and_opens_nothing() {
    for _ in 0..3 {
        let error = CaptureSource::native().expect_err("no backend is delivered");
        assert_eq!(error.kind, SourceErrorKind::Unavailable);
        assert_eq!(
            error.message,
            "audio capture is not available on this build"
        );
    }
}

/// Set in the child process, which has the environment that points at no server.
#[cfg(target_os = "linux")]
const CHILD: &str = "HINDSIGHT_CAPTURE_UNAVAILABLE_CHILD";

/// One test only, so that no other thread of this file opens a descriptor in between.
///
/// The parent re-runs this test in a child whose environment names a socket that does not exist:
/// the workspace denies `unsafe_code`, so the process cannot change its own environment.
#[cfg(target_os = "linux")]
#[test]
fn the_native_source_is_unavailable_and_opens_nothing() {
    const NAME: &str = "the_native_source_is_unavailable_and_opens_nothing";
    if std::env::var_os(CHILD).is_none() {
        let runtime = tempfile::tempdir().unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([NAME, "--exact", "--nocapture", "--test-threads=1"])
            .env(CHILD, "1")
            .env("XDG_RUNTIME_DIR", runtime.path())
            .env("PIPEWIRE_REMOTE", "hindsight-no-such-server")
            .output()
            .expect("re-run the test binary");
        let report = String::from_utf8_lossy(&output.stdout);
        let report = format!("{report}{}", String::from_utf8_lossy(&output.stderr));
        assert!(
            output.status.success() && report.contains("1 passed"),
            "the child did not run the test:\n{report}"
        );
        return;
    }

    let before = open_descriptors();
    for _ in 0..3 {
        let error = CaptureSource::native().expect_err("no server is running");
        assert_eq!(error.kind, SourceErrorKind::Unavailable);
        assert_eq!(error.message, "PipeWire is not running");
    }
    assert_eq!(
        open_descriptors(),
        before,
        "asking for the native source must not open a file, socket or device"
    );
}
