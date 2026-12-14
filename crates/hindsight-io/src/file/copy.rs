//! Copying a finished media file into the engine's work directory.
//!
//! The copy counts only if the source's size and modification time are the same after it as
//! before (a file still being written would differ).

use super::guard::open_regular_file;
use hindsight_audio::{SourceError, SourceErrorKind};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs::{File, Metadata, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The result type of the copy and the checks around it.
type Result<T> = std::result::Result<T, SourceError>;

/// The mode of a stored copy: read-only for its owner.
pub(crate) const STORED_MODE: u32 = 0o400;

/// Bytes read per step in normal operation.
const CHUNK_BYTES: usize = 1 << 20;

/// How the copy proceeds. Only the tests ever change the default (`test-hooks`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct CopyPace {
    /// Bytes read and written per step.
    pub chunk_bytes: usize,
    /// Pause after each step.
    pub delay: Duration,
}

impl Default for CopyPace {
    /// Full-size chunks and no pause.
    fn default() -> Self {
        CopyPace {
            chunk_bytes: CHUNK_BYTES,
            delay: Duration::ZERO,
        }
    }
}

impl CopyPace {
    /// A throttled pace: small chunks so that even a tiny fixture takes many steps.
    #[cfg(feature = "test-hooks")]
    pub fn throttled(delay: Duration) -> CopyPace {
        if delay.is_zero() {
            CopyPace::default()
        } else {
            CopyPace {
                chunk_bytes: 4096,
                delay,
            }
        }
    }
}

/// A finished copy.
#[derive(Debug)]
pub(crate) struct Copied {
    /// The read-only copy.
    pub path: PathBuf,
    /// Hex SHA-256 of the bytes copied.
    pub sha256: String,
    /// Bytes copied.
    pub size_bytes: u64,
}

/// Deletes the destination unless disarmed, so no failure path leaves a partial copy behind.
struct PartialCopy<'a> {
    path: &'a Path,
    armed: bool,
}

impl Drop for PartialCopy<'_> {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(self.path);
        }
    }
}

/// Copy `source` to `dest` (which must not exist).
///
/// Errors: `InvalidPath` (the source is not a readable regular file), `TooLarge` (over
/// `max_bytes`, refused before the copy when the size is already known and again if the file
/// grows past it), `Interrupted` (reading failed), `SourceChanged`, `Internal` (the work
/// directory could not be written).
pub(crate) fn copy_file(
    source: &Path,
    dest: &Path,
    max_bytes: u64,
    pace: CopyPace,
) -> Result<Copied> {
    let (mut input, before) = open_regular_file(source)?;
    if before.len() > max_bytes {
        return Err(too_large(source, Some(before.len()), max_bytes));
    }

    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dest)
        .map_err(|e| SourceError::internal(format!("cannot create {}: {e}", dest.display())))?;
    let mut guard = PartialCopy {
        path: dest,
        armed: true,
    };

    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; pace.chunk_bytes.max(1)];
    let mut total: u64 = 0;
    loop {
        let n = match input.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                return Err(SourceError::with_detail(
                    SourceErrorKind::Interrupted,
                    format!(
                        "reading {} failed after {total} bytes: {e}",
                        source.display()
                    ),
                    json!({ "path": source.display().to_string(), "bytes_read": total }),
                ));
            }
        };
        total += n as u64;
        if total > max_bytes {
            return Err(too_large(source, None, max_bytes));
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n])
            .map_err(|e| SourceError::internal(format!("cannot write {}: {e}", dest.display())))?;
        if !pace.delay.is_zero() {
            std::thread::sleep(pace.delay);
        }
    }
    out.flush()
        .map_err(|e| SourceError::internal(format!("cannot write {}: {e}", dest.display())))?;
    drop(out);

    check_unchanged(source, &input, &before, total)?;

    std::fs::set_permissions(dest, std::fs::Permissions::from_mode(STORED_MODE)).map_err(|e| {
        SourceError::internal(format!("cannot make {} read-only: {e}", dest.display()))
    })?;
    guard.armed = false;
    let sha256 = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(Copied {
        path: dest.to_path_buf(),
        sha256,
        size_bytes: total,
    })
}

/// The `too_large` error; `size` is `None` when the file grew past the limit while it was copied.
fn too_large(source: &Path, size: Option<u64>, max_bytes: u64) -> SourceError {
    let size_text = match size {
        Some(n) => format!("is {n} bytes"),
        None => "grew past the limit while it was copied".to_string(),
    };
    SourceError::with_detail(
        SourceErrorKind::TooLarge,
        format!(
            "{} {size_text}, over the limit of {max_bytes} bytes",
            source.display()
        ),
        json!({ "path": source.display().to_string(), "max_media_bytes": max_bytes, "size_bytes": size }),
    )
}

/// The source must be exactly what it was when the copy began: same size and modification time
/// (through the open file and through the path, which catches a replacement), and exactly that
/// many bytes read.
fn check_unchanged(source: &Path, input: &File, before: &Metadata, copied: u64) -> Result<()> {
    let changed = |why: String| {
        SourceError::with_detail(
            SourceErrorKind::SourceChanged,
            format!(
                "{} {why} while it was being copied; wait until the recording is finished",
                source.display()
            ),
            json!({ "path": source.display().to_string() }),
        )
    };
    let same =
        |m: &Metadata| m.len() == before.len() && m.modified().ok() == before.modified().ok();
    if copied != before.len() {
        return Err(changed(format!(
            "changed size (read {copied} bytes of {})",
            before.len()
        )));
    }
    match input.metadata() {
        Ok(m) if same(&m) => {}
        Ok(_) => return Err(changed("was modified".to_string())),
        Err(e) => return Err(changed(format!("could not be inspected again ({e})"))),
    }
    match std::fs::metadata(source) {
        Ok(m) if same(&m) => Ok(()),
        Ok(_) => Err(changed("was replaced or modified".to_string())),
        Err(_) => Err(changed("was removed".to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::Digest;

    /// The lowercase hex SHA-256 of `bytes`.
    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn copies_hashes_and_makes_the_copy_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.bin");
        let data: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&src, &data).unwrap();
        let dest = dir.path().join("copy.bin");
        let pace = CopyPace {
            chunk_bytes: 777,
            delay: Duration::ZERO,
        };
        let c = copy_file(&src, &dest, u64::MAX, pace).unwrap();
        assert_eq!(c.size_bytes, 10_000);
        assert_eq!(c.sha256, hex(&data));
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert_eq!(
            std::fs::metadata(&dest).unwrap().permissions().mode() & 0o777,
            0o400
        );
    }

    #[test]
    fn empty_files_copy_fine() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("empty");
        std::fs::write(&src, b"").unwrap();
        let c = copy_file(&src, &dir.path().join("c"), 10, CopyPace::default()).unwrap();
        assert_eq!((c.size_bytes, c.sha256), (0, hex(b"")));
    }

    #[test]
    fn too_large_is_refused_up_front_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.bin");
        std::fs::write(&src, vec![0u8; 100]).unwrap();
        let dest = dir.path().join("copy.bin");
        let e = copy_file(&src, &dest, 99, CopyPace::default()).unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::TooLarge);
        assert!(
            e.message.contains("100 bytes") && e.message.contains("99"),
            "{}",
            e.message
        );
        assert!(!dest.exists());
        // Exactly at the limit is fine.
        assert!(copy_file(&src, &dest, 100, CopyPace::default()).is_ok());
    }

    #[test]
    fn a_growing_source_is_refused_and_the_partial_copy_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.bin");
        std::fs::write(&src, vec![1u8; 4096]).unwrap();
        let dest = dir.path().join("copy.bin");
        let pace = CopyPace {
            chunk_bytes: 512,
            delay: Duration::from_millis(15),
        };
        let appender = {
            let src = src.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(30));
                let mut f = OpenOptions::new().append(true).open(&src).unwrap();
                f.write_all(&[2u8; 100]).unwrap();
            })
        };
        let e = copy_file(&src, &dest, u64::MAX, pace).unwrap_err();
        appender.join().unwrap();
        assert_eq!(e.kind, SourceErrorKind::SourceChanged, "{e}");
        assert!(!dest.exists(), "the partial copy must be deleted");
    }

    #[test]
    fn a_bad_source_is_an_invalid_path_and_an_existing_destination_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("copy.bin");
        let e = copy_file(&dir.path().join("missing"), &dest, 10, CopyPace::default()).unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::InvalidPath);
        let src = dir.path().join("a.bin");
        std::fs::write(&src, b"x").unwrap();
        std::fs::write(&dest, b"keep").unwrap();
        let e = copy_file(&src, &dest, 10, CopyPace::default()).unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::Internal);
        assert_eq!(
            std::fs::read(&dest).unwrap(),
            b"keep",
            "a failed copy must not delete another file"
        );
    }
}
