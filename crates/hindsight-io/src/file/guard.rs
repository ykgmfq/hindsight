//! The guard every path handed to a file source goes through.
//!
//! It is a deliberate copy of the engine's guard for scores:
//! sharing it would need a crate of its own.
//! It only ever opens files read-only.

use hindsight_audio::{SourceError, SourceErrorKind};
use serde_json::json;
use std::fs::{File, Metadata};
use std::path::Path;

/// An `invalid_path` error that names the path.
fn invalid_path(path: &Path, why: impl std::fmt::Display) -> SourceError {
    SourceError::with_detail(
        SourceErrorKind::InvalidPath,
        format!("{}: {why}", path.display()),
        json!({ "path": path.display().to_string() }),
    )
}

/// Open `path` read-only after checking that it is absolute and names a readable regular file.
///
/// Returns the open file and its metadata, or `InvalidPath` with a specific message.
pub(crate) fn open_regular_file(path: &Path) -> Result<(File, Metadata), SourceError> {
    if !path.is_absolute() {
        return Err(invalid_path(path, "path must be absolute"));
    }
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(invalid_path(path, "file does not exist"));
        }
        Err(e) => return Err(invalid_path(path, format!("cannot be inspected ({e})"))),
    };
    if !meta.is_file() {
        return Err(invalid_path(path, "not a regular file"));
    }
    let file = File::open(path).map_err(|e| invalid_path(path, format!("not readable ({e})")))?;
    Ok((file, meta))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_relative_missing_and_directories() {
        let e = open_regular_file(Path::new("relative.xml")).unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::InvalidPath);
        assert!(e.message.contains("absolute"));
        let dir = tempfile::tempdir().unwrap();
        let e = open_regular_file(&dir.path().join("nope")).unwrap_err();
        assert!(e.message.contains("does not exist"));
        let e = open_regular_file(dir.path()).unwrap_err();
        assert!(e.message.contains("regular file"));
    }

    #[test]
    fn opens_a_regular_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.txt");
        std::fs::write(&p, b"hi").unwrap();
        let (_f, m) = open_regular_file(&p).unwrap();
        assert_eq!(m.len(), 2);
    }
}
