//! Decoding a stored take as a pull stream of seam samples.
//!
//! The samples depend on the order of the FFmpeg calls (`send_packet`, `receive_frame`,
//! conversion, then end of stream, drain and flush), not on how they are cut into chunks.

use super::ffmpeg::libavcodec_version;
use crate::convert::Converter;
use ffmpeg_next::format;
use ffmpeg_next::{ChannelLayout, Dictionary, Packet, codec, decoder, frame, media::Type};
use hindsight_audio::{AudioStream, SEAM, SourceError, SourceErrorKind, StreamInfo};
use serde_json::json;
use std::path::{Path, PathBuf};

/// The result type of decoding.
type Result<T> = std::result::Result<T, SourceError>;

/// An `undecodable_media` error that names the file.
fn decode_error(path: &Path, why: impl std::fmt::Display) -> SourceError {
    SourceError::with_detail(
        SourceErrorKind::UndecodableMedia,
        format!("{} could not be decoded: {why}", path.display()),
        json!({ "path": path.display().to_string() }),
    )
}

/// The decoded audio of one stream of the stored copy, in chunks.
pub(crate) struct FileStream {
    info: StreamInfo,
    /// The stored copy, for messages.
    path: PathBuf,
    input: format::context::Input,
    stream_index: usize,
    decoder: decoder::Audio,
    converter: Option<Converter>,
    /// The chunk handed out by the last `read`, and the working buffer of the next one.
    chunk: Vec<f32>,
    done: bool,
}

impl FileStream {
    /// Open the audio stream `stream_index` of the stored file at `path`.
    ///
    /// # Errors
    ///
    /// `UndecodableMedia` when the file or the stream cannot be opened for decoding.
    pub(crate) fn open(path: &Path, stream_index: usize) -> Result<FileStream> {
        super::ffmpeg::init();
        let mut options = Dictionary::new();
        options.set("protocol_whitelist", "file");
        let input =
            format::input_with_dictionary(&path, options).map_err(|e| decode_error(path, e))?;
        let params = input
            .stream(stream_index)
            .filter(|s| s.parameters().medium() == Type::Audio)
            .ok_or_else(|| decode_error(path, "the audio stream chosen at attach time is gone"))?
            .parameters();
        let decoder = codec::context::Context::from_parameters(params)
            .and_then(|c| c.decoder().audio())
            .map_err(|e| decode_error(path, e))?;
        Ok(FileStream {
            info: StreamInfo {
                format: SEAM,
                decoder: libavcodec_version(),
                announced_samples: None,
            },
            path: path.to_path_buf(),
            input,
            stream_index,
            decoder,
            converter: None,
            chunk: Vec::new(),
            done: false,
        })
    }

    /// The next packet of the chosen stream; other streams are dropped unread.
    ///
    /// A damaged packet is skipped and any other error ends the input, as `Input::packets` does.
    fn next_packet(&mut self) -> Option<Packet> {
        loop {
            let mut packet = Packet::empty();
            match packet.read(&mut self.input) {
                Ok(()) if packet.stream() == self.stream_index => return Some(packet),
                Ok(()) | Err(ffmpeg_next::Error::InvalidData) => {}
                Err(_) => return None,
            }
        }
    }

    /// Convert every frame the decoder has ready and append the samples to the chunk.
    fn drain(&mut self) -> Result<()> {
        let mut decoded = frame::Audio::empty();
        while self.decoder.receive_frame(&mut decoded).is_ok() {
            // Raw PCM (WAV) frames carry no channel layout; the resampler rejects them as
            // "input changed" unless they are given the default layout of their channel count.
            if decoded.channel_layout().is_empty() {
                decoded.set_channel_layout(ChannelLayout::default(i32::from(decoded.channels())));
            }
            if self.converter.as_ref().is_none_or(|c| !c.matches(&decoded)) {
                if let Some(old) = self.converter.as_mut() {
                    old.finish(&mut self.chunk)
                        .map_err(|e| decode_error(&self.path, e))?;
                }
                self.converter =
                    Some(Converter::new(&decoded).map_err(|e| decode_error(&self.path, e))?);
            }
            if let Some(c) = self.converter.as_mut() {
                c.push(&decoded, &mut self.chunk)
                    .map_err(|e| decode_error(&self.path, e))?;
            }
        }
        Ok(())
    }

    /// Run packets until the chunk holds samples or the input has ended.
    fn fill(&mut self) -> Result<()> {
        while self.chunk.is_empty() && !self.done {
            match self.next_packet() {
                // A damaged packet is skipped; the decoder carries on with the next one.
                Some(packet) if self.decoder.send_packet(&packet).is_err() => {}
                Some(_) => self.drain()?,
                None => {
                    let _ = self.decoder.send_eof();
                    self.drain()?;
                    if let Some(c) = self.converter.as_mut() {
                        c.finish(&mut self.chunk)
                            .map_err(|e| decode_error(&self.path, e))?;
                    }
                    self.done = true;
                }
            }
        }
        Ok(())
    }
}

impl AudioStream for FileStream {
    fn info(&self) -> &StreamInfo {
        &self.info
    }

    fn read(&mut self) -> Result<Option<&[f32]>> {
        self.chunk.clear();
        let outcome = self.fill().and_then(|()| {
            if self.chunk.iter().any(|s| !s.is_finite()) {
                Err(decode_error(
                    &self.path,
                    "the decoder produced non-finite samples",
                ))
            } else {
                Ok(())
            }
        });
        if let Err(e) = outcome {
            self.done = true;
            self.chunk.clear();
            return Err(e);
        }
        Ok((!self.chunk.is_empty()).then_some(&self.chunk[..]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hindsight_audio::SAMPLE_RATE;

    /// The path of a media fixture.
    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/media")
            .join(name)
    }

    /// Every chunk of the stream, concatenated; each chunk must be non-empty.
    fn decode_all(path: &Path, stream_index: usize) -> Result<Vec<f32>> {
        let mut stream = FileStream::open(path, stream_index)?;
        let mut samples = Vec::new();
        while let Some(chunk) = stream.read()? {
            assert!(!chunk.is_empty());
            samples.extend_from_slice(chunk);
        }
        assert!(stream.read()?.is_none(), "the end stays the end");
        Ok(samples)
    }

    /// Length in seconds of `samples` at the seam rate.
    fn seconds(samples: &[f32]) -> f64 {
        samples.len() as f64 / f64::from(SAMPLE_RATE)
    }

    /// The frequency of a mono signal, from zero crossings of the middle part.
    fn zero_crossing_hz(x: &[f32]) -> f64 {
        let mid = &x[x.len() / 4..x.len() * 3 / 4];
        let crossings = mid.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        crossings as f64 / (mid.len() as f64 / f64::from(SAMPLE_RATE))
    }

    /// The root mean square of `x`.
    fn rms(x: &[f32]) -> f64 {
        (x.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
    }

    #[test]
    fn every_container_decodes_to_mono_22k_with_the_right_pitch() {
        for name in ["tone.flac", "tone.mp3", "tone.m4a", "tone.webm"] {
            let p = fixture(name);
            let d = decode_all(&p, 0).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(
                (seconds(&d) - 2.0).abs() < 0.15,
                "{name}: {} s",
                seconds(&d)
            );
            let hz = zero_crossing_hz(&d);
            assert!((hz - 220.0).abs() < 2.0, "{name}: {hz} Hz");
            // A full-scale-ish sine has an RMS of about 0.7 x its amplitude.
            assert!(rms(&d[d.len() / 4..]) > 0.05, "{name}");
        }
    }

    #[test]
    fn the_chosen_stream_is_the_one_decoded() {
        let p = fixture("two_audio_tracks.mkv");
        let a = decode_all(&p, 0).unwrap();
        let b = decode_all(&p, 1).unwrap();
        assert!((zero_crossing_hz(&a) - 220.0).abs() < 2.0);
        assert!((zero_crossing_hz(&b) - 330.0).abs() < 3.0);
    }

    #[test]
    fn video_is_dropped_and_audio_decoded() {
        let p = fixture("video_audio.mp4");
        let d = decode_all(&p, 1).unwrap();
        assert!((zero_crossing_hz(&d) - 220.0).abs() < 2.0);
    }

    #[test]
    fn decoding_is_deterministic_and_the_stream_reports_the_seam() {
        let p = fixture("tone.m4a");
        let a = decode_all(&p, 0).unwrap();
        let b = decode_all(&p, 0).unwrap();
        assert_eq!(a, b, "same bytes, same samples");
        let stream = FileStream::open(&p, 0).unwrap();
        assert_eq!(stream.info().format, SEAM);
        assert_eq!(stream.info().announced_samples, None);
        assert_eq!(stream.info().decoder, libavcodec_version());
    }

    #[test]
    fn failures_are_reported_not_panics() {
        let e = FileStream::open(&fixture("tone.flac"), 7).err().unwrap();
        assert_eq!(e.kind, SourceErrorKind::UndecodableMedia);
        // A video stream is not an audio stream.
        let e = FileStream::open(&fixture("video_audio.mp4"), 0)
            .err()
            .unwrap();
        assert_eq!(e.kind, SourceErrorKind::UndecodableMedia);
    }

    #[test]
    fn raw_pcm_wav_without_a_channel_layout_decodes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tone.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for i in 0..44_100 {
            let t = f64::from(i) / 44_100.0;
            w.write_sample((8000.0 * (2.0 * std::f64::consts::PI * 220.0 * t).sin()) as i16)
                .unwrap();
        }
        w.finalize().unwrap();
        let d = decode_all(&path, 0).unwrap();
        assert!((seconds(&d) - 1.0).abs() < 0.05);
        assert!((zero_crossing_hz(&d) - 220.0).abs() < 2.0);
    }

    #[test]
    fn the_libavcodec_version_is_recorded() {
        let v = libavcodec_version();
        assert_eq!(v.split('.').count(), 3, "{v}");
    }
}
