//! Conversion of decoded frames to the seam format.
//!
//! Downmix and resampling run through swresample with its default settings,
//! so the same input gives the same samples on the same FFmpeg build.
//! It is a module of its own so that the capture source can reuse it.

use ffmpeg_next::format::{self, Sample};
use ffmpeg_next::software::resampling;
use ffmpeg_next::{ChannelLayout, frame};
use hindsight_audio::SAMPLE_RATE;

/// Extra output capacity per frame, for samples the resampler held back earlier.
const OUTPUT_SLACK: usize = 8192;

/// The resampler for one input definition: mono, packed f32, at a target rate.
pub(crate) struct Converter {
    ctx: resampling::Context,
    in_rate: u32,
    out_rate: u32,
}

impl Converter {
    /// A resampler to the seam rate, [`SAMPLE_RATE`].
    pub(crate) fn new(frame: &frame::Audio) -> Result<Converter, ffmpeg_next::Error> {
        Converter::with_rate(frame, SAMPLE_RATE)
    }

    /// A resampler for the sample format, channel layout and rate of `frame`, to `out_rate`.
    pub(crate) fn with_rate(
        frame: &frame::Audio,
        out_rate: u32,
    ) -> Result<Converter, ffmpeg_next::Error> {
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
            out_rate,
        )?;
        Ok(Converter {
            ctx,
            in_rate: frame.rate(),
            out_rate,
        })
    }

    /// True when `frame` has the format this resampler was made for.
    pub(crate) fn matches(&self, frame: &frame::Audio) -> bool {
        let d = self.ctx.input();
        d.format == frame.format() && d.rate == frame.rate() && self.in_rate == frame.rate()
    }

    /// Convert one frame and append the samples.
    pub(crate) fn push(
        &mut self,
        frame: &frame::Audio,
        out: &mut Vec<f32>,
    ) -> Result<(), ffmpeg_next::Error> {
        let capacity = (frame.samples() as u64 * u64::from(self.out_rate) / u64::from(self.in_rate))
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
    pub(crate) fn finish(&mut self, out: &mut Vec<f32>) -> Result<(), ffmpeg_next::Error> {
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

/// A packed `f32` frame of interleaved `samples` from a device with `channels` channels at `rate` Hz.
///
/// It lets a capture backend's blocks take the same path through [`Converter`]
/// as decoded file frames.
pub(crate) fn packed_f32_frame(samples: &[f32], channels: u16, rate: u32) -> frame::Audio {
    let frames = samples.len() / usize::from(channels);
    let layout = ChannelLayout::default(i32::from(channels));
    let mut audio = frame::Audio::new(Sample::F32(format::sample::Type::Packed), frames, layout);
    audio.set_rate(rate);
    let (dst, _) = audio.data_mut(0).as_chunks_mut::<4>();
    for (dst, s) in dst.iter_mut().zip(samples) {
        *dst = s.to_ne_bytes();
    }
    audio
}
