//! The audio source API: what the engine reads, and nothing about where it comes from.
//!
//! A source produces mono `f32` samples at [`SAMPLE_RATE`] ([`SEAM`]).
//! The engine depends on this crate only, so it links no codec and opens no device.
//!
//! # A minimal custom source
//!
//! ```
//! use hindsight_audio::*;
//!
//! #[derive(Debug)]
//! struct Silence(u64);
//!
//! struct SilenceStream { info: StreamInfo, left: u64, block: Vec<f32> }
//!
//! impl AudioSource for Silence {
//!     fn prepare(&self, _ctx: &SourceContext) -> Result<SourceDescription, SourceError> {
//!         Ok(SourceDescription {
//!             kind: SourceKind::Memory,
//!             label: "silence".into(),
//!             container: "memory".into(),
//!             duration_seconds: self.0 as f64 / f64::from(SAMPLE_RATE),
//!             exact_samples: Some(self.0),
//!             has_video: false,
//!             audio_track_count: 0,
//!             audio_track: None,
//!             stored: None,
//!         })
//!     }
//!     fn open(&self) -> Result<Box<dyn AudioStream>, SourceError> {
//!         let info = StreamInfo { format: SEAM, decoder: "none".into(), announced_samples: Some(self.0) };
//!         Ok(Box::new(SilenceStream { info, left: self.0, block: vec![0.0; 1000] }))
//!     }
//!     fn decoder_version(&self) -> String { "none".into() }
//! }
//!
//! impl AudioStream for SilenceStream {
//!     fn info(&self) -> &StreamInfo { &self.info }
//!     fn read(&mut self) -> Result<Option<&[f32]>, SourceError> {
//!         if self.left == 0 { return Ok(None); }
//!         let n = self.left.min(self.block.len() as u64);
//!         self.left -= n;
//!         Ok(Some(&self.block[..n as usize]))
//!     }
//! }
//!
//! let source = Silence(2500);
//! assert_eq!(verify_stream(&mut *source.open().unwrap()).unwrap(), 2500);
//! ```

mod description;
mod error;
mod format;
mod memory;
mod source;

pub use description::{
    AudioTrack, Limits, SelectionReason, SourceContext, SourceDescription, SourceKind, StoredCopy,
};
pub use error::{SourceError, SourceErrorKind};
pub use format::{SAMPLE_RATE, SEAM, SampleType, SeamFormat, verify_chunk};
pub use memory::MemorySource;
pub use source::{AudioSource, AudioStream, StreamInfo, verify_stream};
