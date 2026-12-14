//! The two traits of the seam, and the check that authors of sources run in their tests.

use crate::{SEAM, SeamFormat, SourceContext, SourceDescription, SourceError, verify_chunk};

/// Something that can produce audio for one take.
pub trait AudioSource: Send + Sync + std::fmt::Debug {
    /// Inspect the source and, if it keeps a copy, make it. Reads no audio.
    ///
    /// Called once per take, by the engine, before the take is `complete`.
    /// It never decodes, so nothing derived from the performance exists yet (Principle I).
    fn prepare(&self, ctx: &SourceContext) -> Result<SourceDescription, SourceError>;

    /// A new stream from the start.
    ///
    /// Called by the engine's worker once per analysis, and only for a `complete` take.
    /// Every call returns the same samples for the same decoder version (FR-022).
    fn open(&self) -> Result<Box<dyn AudioStream>, SourceError>;

    /// The decoder version label that streams of this source report.
    fn decoder_version(&self) -> String;
}

/// A pull stream of seam-format samples.
pub trait AudioStream: Send {
    /// Format, decoder version and announced length.
    fn info(&self) -> &StreamInfo;

    /// The next non-empty chunk, or `Ok(None)` at the end.
    ///
    /// After an `Err` the stream is finished.
    fn read(&mut self) -> Result<Option<&[f32]>, SourceError>;
}

/// What a stream says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamInfo {
    /// The format of the chunks; the engine accepts only [`SEAM`].
    pub format: SeamFormat,
    /// The decoder version label; becomes `Versions.decoder`.
    pub decoder: String,
    /// The exact sample count, when the source knows its length.
    pub announced_samples: Option<u64>,
}

/// Reads `stream` to the end and checks the format, every chunk and the announced length.
///
/// Returns the sample count.
/// A stream shorter than announced fails with `StreamEndedEarly`, a longer one with `FormatMismatch`.
pub fn verify_stream(stream: &mut dyn AudioStream) -> Result<u64, SourceError> {
    let info = stream.info().clone();
    if info.format != SEAM {
        return Err(SourceError::format_mismatch(format!(
            "the stream is {info_format:?}, not the seam format {SEAM:?}",
            info_format = info.format
        )));
    }
    let mut count: u64 = 0;
    while let Some(chunk) = stream.read()? {
        verify_chunk(chunk)?;
        count += chunk.len() as u64;
    }
    if let Some(announced) = info.announced_samples {
        if count < announced {
            return Err(SourceError::stream_ended_early(format!(
                "the stream ended after {count} samples, before its announced {announced}"
            )));
        }
        if count > announced {
            return Err(SourceError::format_mismatch(format!(
                "the stream delivered {count} samples, more than its announced {announced}"
            )));
        }
    }
    Ok(count)
}
