//! Without a platform backend, a capture source cannot be built from the platform,
//! and nothing is opened on the way.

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
#[test]
fn the_native_source_is_unavailable_and_opens_nothing() {
    #[cfg(target_os = "linux")]
    let before = open_descriptors();

    for _ in 0..3 {
        let error = CaptureSource::native().expect_err("no backend is delivered");
        assert_eq!(error.kind, SourceErrorKind::Unavailable);
        assert_eq!(
            error.message,
            "audio capture is not available on this build"
        );
    }

    #[cfg(target_os = "linux")]
    assert_eq!(
        open_descriptors(),
        before,
        "asking for the native source must not open a file, socket or device"
    );
}
