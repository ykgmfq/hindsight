//! Probing a stored take file with FFmpeg (research R3, R20).
//!
//! The probe reads the container's facts only: format, duration, streams and the codec of the
//! chosen audio stream. It opens the audio decoder to prove the file can be decoded, but it
//! decodes no packet, because nothing derived from the performance may exist before the take is
//! complete (data-model.md, "State transitions"). FFmpeg is given the `file` protocol only.

use crate::error::{Error, ErrorKind, Result};
use crate::types::{AudioTrack, SelectionReason};
use ffmpeg_next::format::stream::Disposition;
use ffmpeg_next::media::Type;
use ffmpeg_next::{Dictionary, codec, format};
use serde_json::json;
use std::path::Path;

/// Container facts from a probe.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Probed {
    pub container: String,
    pub duration_seconds: f64,
    pub has_video: bool,
    pub audio_track_count: usize,
    pub audio_track: AudioTrack,
}

/// Probe `stored`. `shown` is the client's path, used in messages.
///
/// Errors: `UndecodableMedia`, `NoAudioTrack` ("contains video but no audio track to analyse"),
/// `TooLong`.
pub(crate) fn probe(stored: &Path, shown: &Path, max_seconds: u32) -> Result<Probed> {
    super::init();
    let undecodable = |why: String| {
        Error::with_detail(
            ErrorKind::UndecodableMedia,
            format!(
                "{} cannot be read as audio or video: {why}",
                shown.display()
            ),
            json!({ "path": shown.display().to_string() }),
        )
    };

    let mut options = Dictionary::new();
    options.set("protocol_whitelist", "file");
    let input =
        format::input_with_dictionary(&stored, options).map_err(|e| undecodable(e.to_string()))?;

    let mut has_video = false;
    let mut audio: Vec<usize> = Vec::new();
    for s in input.streams() {
        match s.parameters().medium() {
            // A cover picture in an audio file is not video.
            Type::Video if !s.disposition().contains(Disposition::ATTACHED_PIC) => has_video = true,
            Type::Audio => audio.push(s.index()),
            _ => {}
        }
    }
    if audio.is_empty() {
        let what = if has_video {
            "contains video but no audio track"
        } else {
            "contains no audio track"
        };
        return Err(Error::with_detail(
            ErrorKind::NoAudioTrack,
            format!("{} {what} to analyse", shown.display()),
            json!({ "path": shown.display().to_string(), "has_video": has_video }),
        ));
    }

    // The default-flagged audio stream, else the first audio stream (R20).
    let default = audio.iter().copied().find(|&i| {
        input
            .stream(i)
            .is_some_and(|s| s.disposition().contains(Disposition::DEFAULT))
    });
    let (chosen, selection_reason) = match default {
        Some(i) => (i, SelectionReason::DefaultDisposition),
        None => (audio[0], SelectionReason::FirstAudioStream),
    };
    let stream = input
        .stream(chosen)
        .ok_or_else(|| undecodable("the audio stream vanished".into()))?;

    // Open the decoder (no packets are read) to prove that the stream can be decoded.
    let params = stream.parameters();
    let codec_name = params.id().name().to_string();
    let decoder = codec::context::Context::from_parameters(params)
        .and_then(|c| c.decoder().audio())
        .map_err(|e| {
            undecodable(format!(
                "the {codec_name} audio stream cannot be decoded ({e})"
            ))
        })?;
    let (channels, sample_rate) = (u32::from(decoder.channels()), decoder.rate());
    if channels == 0 || sample_rate == 0 {
        return Err(undecodable(format!(
            "the {codec_name} audio stream has no channels or sample rate"
        )));
    }

    let duration_seconds = duration_of(&input);
    if duration_seconds > f64::from(max_seconds) {
        return Err(Error::with_detail(
            ErrorKind::TooLong,
            format!(
                "{} lasts {duration_seconds:.1} s, over the limit of {max_seconds} s",
                shown.display()
            ),
            json!({ "path": shown.display().to_string(), "duration_seconds": duration_seconds, "max_media_seconds": max_seconds }),
        ));
    }

    let tag = |key: &str| {
        stream
            .metadata()
            .get(key)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    Ok(Probed {
        container: input.format().name().to_string(),
        duration_seconds,
        has_video,
        audio_track_count: audio.len(),
        audio_track: AudioTrack {
            stream_index: chosen,
            codec: codec_name,
            channels,
            sample_rate,
            language: tag("language"),
            title: tag("title"),
            is_default: stream.disposition().contains(Disposition::DEFAULT),
            selection_reason,
        },
    })
}

/// The container duration in seconds; if it is unknown, the longest stream duration; else 0.
fn duration_of(input: &format::context::Input) -> f64 {
    let d = input.duration();
    if d > 0 {
        return d as f64 / f64::from(ffmpeg_next::ffi::AV_TIME_BASE);
    }
    input
        .streams()
        .filter(|s| s.duration() > 0)
        .map(|s| {
            s.duration() as f64 * f64::from(s.time_base().numerator())
                / f64::from(s.time_base().denominator().max(1))
        })
        .fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/media")
            .join(name)
    }

    #[test]
    fn probes_a_flac_without_decoding() {
        let p = fixture("tone.flac");
        let r = probe(&p, &p, 1800).unwrap();
        assert_eq!(r.container, "flac");
        assert!((r.duration_seconds - 2.0).abs() < 0.05);
        assert!(!r.has_video && r.audio_track_count == 1);
        assert_eq!(
            (r.audio_track.codec.as_str(), r.audio_track.sample_rate),
            ("flac", 44100)
        );
    }

    #[test]
    fn the_default_flagged_stream_wins_and_video_is_noticed() {
        let p = fixture("two_audio_tracks.mkv");
        let r = probe(&p, &p, 1800).unwrap();
        assert_eq!(r.audio_track_count, 2);
        assert_eq!(r.audio_track.stream_index, 1);
        assert_eq!(
            r.audio_track.selection_reason,
            SelectionReason::DefaultDisposition
        );
        let p = fixture("video_audio.mp4");
        let r = probe(&p, &p, 1800).unwrap();
        assert!(r.has_video);
        assert_eq!(r.audio_track.stream_index, 1);
    }

    #[test]
    fn refusals_name_the_file() {
        let p = fixture("video_only.mp4");
        let e = probe(&p, &p, 1800).unwrap_err();
        assert_eq!(e.kind, ErrorKind::NoAudioTrack);
        assert!(
            e.message
                .ends_with("contains video but no audio track to analyse"),
            "{}",
            e.message
        );
        for name in ["corrupt.m4a", "not_audio.flac"] {
            let p = fixture(name);
            let e = probe(&p, &p, 1800).unwrap_err();
            assert_eq!(e.kind, ErrorKind::UndecodableMedia, "{name}");
            assert!(e.message.contains(name));
        }
        let p = fixture("tone.flac");
        assert_eq!(probe(&p, &p, 1).unwrap_err().kind, ErrorKind::TooLong);
        assert!(probe(&p, &p, 2).is_ok(), "2.0 s is within a 2 s limit");
    }
}
