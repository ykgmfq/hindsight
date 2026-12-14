//! A source of samples held in memory, for tests and tools.

use crate::{
    AudioSource, AudioStream, SAMPLE_RATE, SEAM, SourceContext, SourceDescription, SourceError,
    SourceKind, StreamInfo,
};
use std::sync::Arc;
use std::time::Duration;

/// Samples per chunk of a [`MemorySource`] stream.
const CHUNK: usize = 4096;

/// Seam-format samples in memory.
///
/// It needs no file, codec or multimedia library.
/// `exact_samples` is the length of the samples, and the decoder label is `"none"`.
#[derive(Debug, Clone)]
pub struct MemorySource {
    samples: Arc<[f32]>,
    fail_at: Option<(u64, String)>,
    end_at: Option<u64>,
    prepare_delay: Option<Duration>,
    refusal: Option<SourceError>,
}

impl MemorySource {
    /// A sine at `hz` for `seconds`, amplitude 0.5, at the seam rate.
    pub fn tone(hz: f64, seconds: f64) -> MemorySource {
        let n = (seconds * f64::from(SAMPLE_RATE)).round().max(0.0) as usize;
        let step = std::f64::consts::TAU * hz / f64::from(SAMPLE_RATE);
        let samples = (0..n).map(|i| (0.5 * (step * i as f64).sin()) as f32);
        MemorySource::from_samples(samples.collect())
    }

    /// Samples that are already at the seam format.
    pub fn from_samples(samples: Vec<f32>) -> MemorySource {
        MemorySource {
            samples: samples.into(),
            fail_at: None,
            end_at: None,
            prepare_delay: None,
            refusal: None,
        }
    }

    /// The stream fails with `StreamFailed` after exactly `sample` samples.
    ///
    /// A `sample` past the end of the data has no effect.
    pub fn then_fail_at(mut self, sample: u64, message: &str) -> MemorySource {
        self.fail_at = Some((sample, message.to_owned()));
        self
    }

    /// The stream ends cleanly after `sample` samples, short of the announced length.
    pub fn then_end_at(mut self, sample: u64) -> MemorySource {
        self.end_at = Some(sample);
        self
    }

    /// `prepare` sleeps for `delay`, to test concurrency and the silence rule.
    pub fn with_prepare_delay(mut self, delay: Duration) -> MemorySource {
        self.prepare_delay = Some(delay);
        self
    }

    /// Every `prepare` and `open` returns `error`.
    pub fn refusing(error: SourceError) -> MemorySource {
        MemorySource {
            refusal: Some(error),
            ..MemorySource::from_samples(Vec::new())
        }
    }
}

impl AudioSource for MemorySource {
    fn prepare(&self, _ctx: &SourceContext) -> Result<SourceDescription, SourceError> {
        if let Some(delay) = self.prepare_delay {
            std::thread::sleep(delay);
        }
        if let Some(e) = &self.refusal {
            return Err(e.clone());
        }
        let n = self.samples.len() as u64;
        Ok(SourceDescription {
            kind: SourceKind::Memory,
            label: "memory".into(),
            container: "memory".into(),
            duration_seconds: n as f64 / f64::from(SAMPLE_RATE),
            exact_samples: Some(n),
            has_video: false,
            audio_track_count: 0,
            audio_track: None,
            stored: None,
        })
    }

    fn open(&self) -> Result<Box<dyn AudioStream>, SourceError> {
        if let Some(e) = &self.refusal {
            return Err(e.clone());
        }
        let len = self.samples.len() as u64;
        let end = self.end_at.map_or(len, |e| e.min(len));
        let fail = self.fail_at.clone().filter(|(at, _)| *at <= end);
        Ok(Box::new(MemoryStream {
            info: StreamInfo {
                format: SEAM,
                decoder: "none".into(),
                announced_samples: Some(len),
            },
            samples: Arc::clone(&self.samples),
            pos: 0,
            limit: fail.as_ref().map_or(end, |(at, _)| *at) as usize,
            fail: fail.map(|(_, message)| message),
        }))
    }

    fn decoder_version(&self) -> String {
        "none".into()
    }
}

/// One pass over the samples of a [`MemorySource`].
#[derive(Debug)]
struct MemoryStream {
    info: StreamInfo,
    samples: Arc<[f32]>,
    pos: usize,
    /// The index where the stream stops, by failure or by a clean end.
    limit: usize,
    fail: Option<String>,
}

impl AudioStream for MemoryStream {
    fn info(&self) -> &StreamInfo {
        &self.info
    }

    fn read(&mut self) -> Result<Option<&[f32]>, SourceError> {
        if self.pos >= self.limit {
            return match &self.fail {
                Some(message) => Err(SourceError::stream_failed(message.clone())),
                None => Ok(None),
            };
        }
        let start = self.pos;
        self.pos = (start + CHUNK).min(self.limit);
        Ok(Some(&self.samples[start..self.pos]))
    }
}
