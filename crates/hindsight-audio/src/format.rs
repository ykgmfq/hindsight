//! The seam format: the one shape of audio that crosses from a source to the engine.

use crate::SourceError;

/// The seam sample rate in Hz.
pub const SAMPLE_RATE: u32 = 22_050;

/// The sample type of a stream.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SampleType {
    /// IEEE-754 binary32, nominal range −1.0 to 1.0.
    F32,
}

/// The shape of a stream's samples.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SeamFormat {
    /// Samples per second.
    pub sample_rate: u32,
    /// Channel count.
    pub channels: u16,
    /// Sample type.
    pub sample: SampleType,
}

/// The only format the engine accepts: mono `f32` at [`SAMPLE_RATE`].
///
/// Samples are native-endian in memory, and little-endian when serialised.
pub const SEAM: SeamFormat = SeamFormat {
    sample_rate: SAMPLE_RATE,
    channels: 1,
    sample: SampleType::F32,
};

/// Fails with `FormatMismatch` unless the chunk is non-empty and every sample is finite.
pub fn verify_chunk(chunk: &[f32]) -> Result<(), SourceError> {
    if chunk.is_empty() {
        return Err(SourceError::format_mismatch(
            "the source returned an empty chunk",
        ));
    }
    if let Some(i) = chunk.iter().position(|s| !s.is_finite()) {
        return Err(SourceError::format_mismatch(format!(
            "the source returned a non-finite sample at offset {i} of a chunk"
        )));
    }
    Ok(())
}
