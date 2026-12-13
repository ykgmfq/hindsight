//! Decoding a stored take to mono f32 samples at 22 050 Hz (ADR 0003/0004/0007).
//!
//! Downmix and resampling run through swresample with its default settings, so the same bytes
//! give the same samples on the same FFmpeg build.

use crate::error::{Error, ErrorKind, Result};
use ffmpeg_next::format::{self, Sample};
use ffmpeg_next::software::resampling;
use ffmpeg_next::{ChannelLayout, Dictionary, codec, frame, media::Type};
use serde_json::json;
use std::path::Path;

/// The sample rate every analysis stage works at.
pub(crate) const SAMPLE_RATE: u32 = 22_050;

/// Extra output capacity per decoded frame, for samples the resampler held back earlier.
const OUTPUT_SLACK: usize = 8192;

/// Decoded audio.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Decoded {
    /// Mono samples at [`SAMPLE_RATE`].
    pub samples: Vec<f32>,
}

impl Decoded {
    /// Length in seconds.
    pub fn duration_seconds(&self) -> f64 {
        self.samples.len() as f64 / f64::from(SAMPLE_RATE)
    }
}

/// The libavcodec version recorded in `Analysis.versions.decoder`.
pub(crate) fn libavcodec_version() -> String {
    super::decoder_versions().libavcodec
}

/// An `undecodable_media` error that names the file.
fn decode_error(path: &Path, why: impl std::fmt::Display) -> Error {
    Error::with_detail(
        ErrorKind::UndecodableMedia,
        format!("{} could not be decoded: {why}", path.display()),
        json!({ "path": path.display().to_string() }),
    )
}

/// The resampler for one input definition: mono, packed f32, [`SAMPLE_RATE`].
struct Converter {
    ctx: resampling::Context,
    in_rate: u32,
}

impl Converter {
    /// Create the resampler for the format of `frame`.
    fn new(frame: &frame::Audio) -> std::result::Result<Converter, ffmpeg_next::Error> {
        let mut layout = frame.channel_layout();
        if layout.is_empty() {
            layout = ChannelLayout::default(i32::from(frame.channels()));
        }
        let ctx = resampling::Context::get(
            frame.format(),
            layout,
            frame.rate(),
            Sample::F32(format::sample::Type::Packed),
            ChannelLayout::MONO,
            SAMPLE_RATE,
        )?;
        Ok(Converter {
            ctx,
            in_rate: frame.rate(),
        })
    }

    /// True when `frame` has the format this resampler was made for.
    fn matches(&self, frame: &frame::Audio) -> bool {
        let d = self.ctx.input();
        d.format == frame.format() && d.rate == frame.rate() && self.in_rate == frame.rate()
    }

    /// Convert one frame and append the samples.
    fn push(
        &mut self,
        frame: &frame::Audio,
        out: &mut Vec<f32>,
    ) -> std::result::Result<(), ffmpeg_next::Error> {
        let capacity = (frame.samples() as u64 * u64::from(SAMPLE_RATE) / u64::from(self.in_rate))
            as usize
            + OUTPUT_SLACK;
        let mut converted = frame::Audio::new(
            Sample::F32(format::sample::Type::Packed),
            capacity,
            ChannelLayout::MONO,
        );
        self.ctx.run(frame, &mut converted)?;
        append(&converted, out);
        Ok(())
    }

    /// Drain what the resampler still holds.
    fn finish(&mut self, out: &mut Vec<f32>) -> std::result::Result<(), ffmpeg_next::Error> {
        loop {
            let mut converted = frame::Audio::new(
                Sample::F32(format::sample::Type::Packed),
                OUTPUT_SLACK,
                ChannelLayout::MONO,
            );
            self.ctx.flush(&mut converted)?;
            if converted.samples() == 0 {
                return Ok(());
            }
            append(&converted, out);
        }
    }
}

/// Append the samples of a converted frame to `out`.
fn append(converted: &frame::Audio, out: &mut Vec<f32>) {
    if converted.samples() > 0 {
        out.extend_from_slice(&converted.plane::<f32>(0)[..converted.samples()]);
    }
}

/// Decode the audio stream `stream_index` of the stored file at `path`.
///
/// `duration_hint` (the probed duration in seconds) only serves progress and pre-allocation.
/// `progress` receives a fraction in `[0, 1]`. Errors map to the `decode_error`
/// reason of the pipeline (`UndecodableMedia` here).
pub(crate) fn decode(
    path: &Path,
    stream_index: usize,
    duration_hint: f64,
    progress: &mut dyn FnMut(f64),
) -> Result<Decoded> {
    super::init();
    let mut options = Dictionary::new();
    options.set("protocol_whitelist", "file");
    let mut input =
        format::input_with_dictionary(&path, options).map_err(|e| decode_error(path, e))?;

    let (time_base, params) = {
        let stream = input
            .stream(stream_index)
            .filter(|s| s.parameters().medium() == Type::Audio)
            .ok_or_else(|| decode_error(path, "the audio stream chosen at attach time is gone"))?;
        (stream.time_base(), stream.parameters())
    };
    let mut decoder = codec::context::Context::from_parameters(params)
        .and_then(|c| c.decoder().audio())
        .map_err(|e| decode_error(path, e))?;

    let hint = if duration_hint.is_finite() && duration_hint > 0.0 {
        duration_hint
    } else {
        0.0
    };
    let mut samples: Vec<f32> = Vec::with_capacity((hint * f64::from(SAMPLE_RATE)) as usize + 1024);
    let mut converter: Option<Converter> = None;
    let mut last_report = -1.0_f64;
    let tb = f64::from(time_base.numerator()) / f64::from(time_base.denominator().max(1));

    let drain = |decoder: &mut ffmpeg_next::decoder::Audio,
                 converter: &mut Option<Converter>,
                 samples: &mut Vec<f32>|
     -> Result<()> {
        let mut decoded = frame::Audio::empty();
        while decoder.receive_frame(&mut decoded).is_ok() {
            // Raw PCM (WAV) frames carry no channel layout; the resampler rejects them as
            // "input changed" unless they are given the default layout of their channel count.
            if decoded.channel_layout().is_empty() {
                decoded.set_channel_layout(ChannelLayout::default(i32::from(decoded.channels())));
            }
            if converter.as_ref().is_none_or(|c| !c.matches(&decoded)) {
                if let Some(old) = converter.as_mut() {
                    old.finish(samples).map_err(|e| decode_error(path, e))?;
                }
                *converter = Some(Converter::new(&decoded).map_err(|e| decode_error(path, e))?);
            }
            if let Some(c) = converter.as_mut() {
                c.push(&decoded, samples)
                    .map_err(|e| decode_error(path, e))?;
            }
        }
        Ok(())
    };

    for (stream, packet) in input.packets() {
        if stream.index() != stream_index {
            continue; // video and other streams are dropped unread
        }
        if decoder.send_packet(&packet).is_err() {
            // A damaged packet is skipped; the decoder carries on with the next one.
            continue;
        }
        drain(&mut decoder, &mut converter, &mut samples)?;
        if hint > 0.0
            && let Some(pts) = packet.pts()
        {
            let f = (pts as f64 * tb / hint).clamp(0.0, 1.0);
            if f - last_report >= 0.02 {
                last_report = f;
                progress(f);
            }
        }
    }
    let _ = decoder.send_eof();
    drain(&mut decoder, &mut converter, &mut samples)?;
    if let Some(c) = converter.as_mut() {
        c.finish(&mut samples).map_err(|e| decode_error(path, e))?;
    }
    progress(1.0);

    if samples.iter().any(|s| !s.is_finite()) {
        return Err(decode_error(
            path,
            "the decoder produced non-finite samples",
        ));
    }
    Ok(Decoded { samples })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The path of a media fixture.
    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/media")
            .join(name)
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
            let d = decode(&p, 0, 2.0, &mut |_| {}).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(
                (d.duration_seconds() - 2.0).abs() < 0.15,
                "{name}: {} s",
                d.duration_seconds()
            );
            let hz = zero_crossing_hz(&d.samples);
            assert!((hz - 220.0).abs() < 2.0, "{name}: {hz} Hz");
            // A full-scale-ish sine has an RMS of about 0.7 x its amplitude.
            assert!(rms(&d.samples[d.samples.len() / 4..]) > 0.05, "{name}");
        }
    }

    #[test]
    fn the_chosen_stream_is_the_one_decoded() {
        let p = fixture("two_audio_tracks.mkv");
        let a = decode(&p, 0, 2.0, &mut |_| {}).unwrap();
        let b = decode(&p, 1, 2.0, &mut |_| {}).unwrap();
        assert!((zero_crossing_hz(&a.samples) - 220.0).abs() < 2.0);
        assert!((zero_crossing_hz(&b.samples) - 330.0).abs() < 3.0);
    }

    #[test]
    fn video_is_dropped_and_audio_decoded() {
        let p = fixture("video_audio.mp4");
        let d = decode(&p, 1, 2.0, &mut |_| {}).unwrap();
        assert!((zero_crossing_hz(&d.samples) - 220.0).abs() < 2.0);
    }

    #[test]
    fn decoding_is_deterministic_and_reports_progress() {
        let p = fixture("tone.m4a");
        let mut seen = Vec::new();
        let a = decode(&p, 0, 2.0, &mut |f| seen.push(f)).unwrap();
        let b = decode(&p, 0, 2.0, &mut |_| {}).unwrap();
        assert_eq!(a, b, "same bytes, same samples");
        assert!(seen.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(seen.last(), Some(&1.0));
    }

    #[test]
    fn failures_are_reported_not_panics() {
        let e = decode(&fixture("tone.flac"), 7, 2.0, &mut |_| {}).unwrap_err();
        assert_eq!(e.kind, ErrorKind::UndecodableMedia);
        // A video stream is not an audio stream.
        let e = decode(&fixture("video_audio.mp4"), 0, 2.0, &mut |_| {}).unwrap_err();
        assert_eq!(e.kind, ErrorKind::UndecodableMedia);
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
        let d = decode(&path, 0, 1.0, &mut |_| {}).unwrap();
        assert!((d.duration_seconds() - 1.0).abs() < 0.05);
        assert!((zero_crossing_hz(&d.samples) - 220.0).abs() < 2.0);
    }

    #[test]
    fn the_libavcodec_version_is_recorded() {
        let v = libavcodec_version();
        assert_eq!(v.split('.').count(), 3, "{v}");
    }
}
