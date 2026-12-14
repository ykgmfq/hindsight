//! The file source: a finished media file, copied and decoded with FFmpeg.
//!
//! It owns the copy, its checksum and the decoding, and nothing else in the workspace links FFmpeg.

mod copy;
mod decode;
mod ffmpeg;
mod guard;
mod probe;

pub(crate) use ffmpeg::init as init_ffmpeg;
pub use ffmpeg::{DecoderVersions, decoder_versions};

use copy::{CopyPace, STORED_MODE};
use decode::FileStream;
use ffmpeg::libavcodec_version;
use hindsight_audio::{
    AudioSource, AudioStream, SourceContext, SourceDescription, SourceError, SourceErrorKind,
    SourceKind, StoredCopy,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// What `prepare` leaves behind for `open`.
#[derive(Debug, Clone)]
struct Prepared {
    stored: PathBuf,
    size_bytes: u64,
    sha256: String,
    stream_index: usize,
    /// How many streams were opened so far.
    opens: u32,
}

/// The lifecycle of a [`FileSource`]; a failed `prepare` is final.
#[derive(Debug)]
enum State {
    Fresh,
    Prepared(Prepared),
    Failed,
}

/// A finished local media file, kept as a verified read-only copy and decoded to the seam format.
#[derive(Debug)]
pub struct FileSource {
    path: PathBuf,
    pace: CopyPace,
    state: Mutex<State>,
}

impl FileSource {
    /// A source for the file at `path`.
    ///
    /// No I/O happens until `prepare`, which opens only local regular files.
    pub fn new(path: impl Into<PathBuf>) -> FileSource {
        FileSource {
            path: path.into(),
            pace: CopyPace::default(),
            state: Mutex::new(State::Fresh),
        }
    }

    /// A source whose copy pauses `delay` after every small step,
    /// so that concurrency tests can observe it mid-copy.
    #[cfg(feature = "test-hooks")]
    pub fn throttled(path: impl Into<PathBuf>, delay: std::time::Duration) -> FileSource {
        FileSource {
            pace: CopyPace::throttled(delay),
            ..FileSource::new(path)
        }
    }

    /// The state, usable even after a panic while it was held.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Copy, probe and describe; on failure no copy is left behind.
    fn copy_and_probe(
        &self,
        ctx: &SourceContext,
    ) -> Result<(SourceDescription, Prepared), SourceError> {
        let copied = copy::copy_file(&self.path, &ctx.store_path, ctx.limits.max_bytes, self.pace)?;
        let probed = match probe::probe(&copied.path, &self.path, ctx.limits.max_seconds) {
            Ok(p) => p,
            Err(e) => {
                let _ = std::fs::remove_file(&copied.path);
                return Err(e);
            }
        };
        let description = SourceDescription {
            kind: SourceKind::File,
            label: self.path.display().to_string(),
            container: probed.container,
            duration_seconds: probed.duration_seconds,
            exact_samples: None,
            has_video: probed.has_video,
            audio_track_count: probed.audio_track_count,
            stored: Some(StoredCopy {
                path: copied.path.clone(),
                size_bytes: copied.size_bytes,
                sha256: copied.sha256.clone(),
            }),
            audio_track: Some(probed.audio_track.clone()),
        };
        let prepared = Prepared {
            stored: copied.path,
            size_bytes: copied.size_bytes,
            sha256: copied.sha256,
            stream_index: probed.audio_track.stream_index,
            opens: 0,
        };
        Ok((description, prepared))
    }

    /// The error for a stored copy that is no longer what `prepare` made.
    fn changed(&self, stored: &Path, why: impl std::fmt::Display) -> SourceError {
        SourceError::with_detail(
            SourceErrorKind::StoredCopyChanged,
            format!(
                "the stored copy of {} ({}) {why}",
                self.path.display(),
                stored.display()
            ),
            json!({
                "path": self.path.display().to_string(),
                "stored_path": stored.display().to_string(),
            }),
        )
    }

    /// Check the stored copy before a stream is opened; `rehash` adds the checksum.
    ///
    /// The first open follows `prepare` closely, so only later opens pay for the rehash.
    fn check_stored_copy(&self, p: &Prepared, rehash: bool) -> Result<(), SourceError> {
        let meta = std::fs::metadata(&p.stored)
            .map_err(|e| self.changed(&p.stored, format!("is missing or unreadable ({e})")))?;
        if !meta.is_file() {
            return Err(self.changed(&p.stored, "is no longer a regular file"));
        }
        if meta.len() != p.size_bytes {
            return Err(self.changed(
                &p.stored,
                format!(
                    "changed size (now {} bytes, was {})",
                    meta.len(),
                    p.size_bytes
                ),
            ));
        }
        if meta.permissions().mode() & 0o777 != STORED_MODE {
            return Err(self.changed(&p.stored, "changed permissions"));
        }
        if rehash {
            let sha256 = sha256_of(&p.stored)
                .map_err(|e| self.changed(&p.stored, format!("cannot be read ({e})")))?;
            if sha256 != p.sha256 {
                return Err(self.changed(&p.stored, "changed content (the checksum differs)"));
            }
        }
        Ok(())
    }
}

/// The lowercase hex SHA-256 of a file.
fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

impl AudioSource for FileSource {
    fn prepare(&self, ctx: &SourceContext) -> Result<SourceDescription, SourceError> {
        let mut state = self.state();
        if !matches!(*state, State::Fresh) {
            return Err(SourceError::internal("a file source serves one take"));
        }
        *state = State::Failed;
        let (description, prepared) = self.copy_and_probe(ctx)?;
        *state = State::Prepared(prepared);
        Ok(description)
    }

    fn open(&self) -> Result<Box<dyn AudioStream>, SourceError> {
        let (prepared, earlier_opens) = match &mut *self.state() {
            State::Prepared(p) => {
                let earlier = p.opens;
                p.opens += 1;
                (p.clone(), earlier)
            }
            _ => {
                return Err(SourceError::internal(
                    "the file source has no stored copy to open: prepare it first",
                ));
            }
        };
        self.check_stored_copy(&prepared, earlier_opens > 0)?;
        Ok(Box::new(FileStream::open(
            &prepared.stored,
            prepared.stream_index,
        )?))
    }

    fn decoder_version(&self) -> String {
        libavcodec_version()
    }
}
