//! The saved recording: mono Opus in an Ogg container, written through FFmpeg's `libopus`
//! encoder and Opus muxer (research R2 of the 002-desktop-app plan).
//!
//! Both run with FFmpeg's bit-exact flags, so the same samples give the same bytes on the same
//! FFmpeg build, and the encoder's start delay is written to the file header, where decoders skip it.

use crate::file::init_ffmpeg;
use ffmpeg_next::codec::{self, Flags};
use ffmpeg_next::format::{self, Sample, context::StreamIo};
use ffmpeg_next::{ChannelLayout, Dictionary, Packet, Rational, encoder, frame};
use hindsight_audio::{SourceError, SourceErrorKind};
use serde_json::json;
use std::path::Path;

/// The rate of the saved file, which is Opus's own.
const OPUS_RATE: u32 = 48_000;
/// Bits per second of the variable-bitrate stream.
const BITRATE: usize = 96_000;
/// FFmpeg's names of the encoder and the muxer.
const ENCODER: &str = "libopus";
const MUXER: &str = "opus";

type Result<T> = std::result::Result<T, SourceError>;

/// Whether this FFmpeg can write Opus, which the recording checks before any input opens.
///
/// # Errors
///
/// `Unavailable` when the `libopus` encoder or the Opus muxer is missing.
pub fn check_opus() -> Result<()> {
    init_ffmpeg();
    let found = encoder::find_by_name(ENCODER).is_some()
        && StreamIo::from_write(std::io::sink())
            .and_then(|sink| format::output_to_stream(sink, None, Some(MUXER)))
            .is_ok();
    if found {
        Ok(())
    } else {
        Err(SourceError::unavailable(
            "this system's FFmpeg cannot write Opus",
        ))
    }
}

/// Write `samples` (mono, [`OPUS_RATE`]) as an Ogg Opus file at `path`.
///
/// # Errors
///
/// `Unavailable` when this FFmpeg cannot write Opus, and `Internal` when the file cannot be
/// created or written, with the reason in the message.
// Public inside a private module so that `test-hooks` can re-export it; `Recording` is the real caller.
pub fn write_opus(path: &Path, samples: &[f32]) -> Result<()> {
    check_opus()?;
    encode(path, samples).map_err(|why| {
        SourceError::with_detail(
            SourceErrorKind::Internal,
            format!("{} could not be written: {why}", path.display()),
            json!({ "path": path.display().to_string() }),
        )
    })
}

/// Encode and mux, leaving the half-written file in place on failure for the caller to report.
fn encode(path: &Path, samples: &[f32]) -> std::result::Result<(), ffmpeg_next::Error> {
    let codec = encoder::find_by_name(ENCODER).ok_or(ffmpeg_next::Error::EncoderNotFound)?;
    let mut output = format::output_as(path, MUXER)?;

    let mut context = codec::context::Context::new_with_codec(codec)
        .encoder()
        .audio()?;
    context.set_flags(Flags::BITEXACT);
    context.set_rate(OPUS_RATE as i32);
    context.set_format(Sample::F32(format::sample::Type::Packed));
    context.set_channel_layout(ChannelLayout::MONO);
    context.set_bit_rate(BITRATE);
    context.set_time_base(Rational::new(1, OPUS_RATE as i32));
    let mut options = Dictionary::new();
    options.set("vbr", "on");
    options.set("application", "audio");
    let mut encoder = context.open_with(options)?;

    let mut stream = output.add_stream(codec)?;
    stream.set_parameters(&encoder);
    let stream_index = stream.index();

    let mut muxer_options = Dictionary::new();
    muxer_options.set("fflags", "+bitexact");
    output.write_header_with(muxer_options)?;
    let stream_time_base = output
        .stream(stream_index)
        .ok_or(ffmpeg_next::Error::Bug)?
        .time_base();
    let encoder_time_base = Rational::new(1, OPUS_RATE as i32);

    let frame_size = encoder.frame_size() as usize;
    let mut sent = 0i64;
    for block in samples.chunks(frame_size) {
        let mut input = frame::Audio::new(
            Sample::F32(format::sample::Type::Packed),
            block.len(),
            ChannelLayout::MONO,
        );
        input.set_rate(OPUS_RATE);
        input.set_pts(Some(sent));
        let (dst, _) = input.data_mut(0).as_chunks_mut::<4>();
        for (dst, s) in dst.iter_mut().zip(block) {
            *dst = s.to_ne_bytes();
        }
        sent += block.len() as i64;
        encoder.send_frame(&input)?;
        drain(
            &mut encoder,
            &mut output,
            stream_index,
            encoder_time_base,
            stream_time_base,
        )?;
    }
    encoder.send_eof()?;
    drain(
        &mut encoder,
        &mut output,
        stream_index,
        encoder_time_base,
        stream_time_base,
    )?;
    output.write_trailer()
}

/// Hand every packet the encoder has ready to the muxer.
fn drain(
    encoder: &mut encoder::audio::Encoder,
    output: &mut format::context::Output,
    stream_index: usize,
    from: Rational,
    to: Rational,
) -> std::result::Result<(), ffmpeg_next::Error> {
    let mut packet = Packet::empty();
    loop {
        match encoder.receive_packet(&mut packet) {
            Ok(()) => {
                packet.set_stream(stream_index);
                packet.rescale_ts(from, to);
                packet.write_interleaved(output)?;
            }
            Err(ffmpeg_next::Error::Other { errno }) if errno == ffmpeg_next::error::EAGAIN => {
                return Ok(());
            }
            Err(ffmpeg_next::Error::Eof) => return Ok(()),
            Err(e) => return Err(e),
        }
    }
}
