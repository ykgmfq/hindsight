//! The loop thread of one capture: owns the PipeWire objects and turns callbacks into blocks.

use super::blocks;
use crate::capture::NativeFormat;
use hindsight_audio::SourceError;
use pipewire as pw;
use pw::{properties::properties, spa};
use spa::param::audio::{AudioFormat, AudioInfoRaw};
use spa::param::format::{MediaSubtype, MediaType};
use spa::param::{ParamType, format_utils};
use spa::pod::Pod;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// How long a start may take before it is given up.
const START_TIMEOUT: Duration = Duration::from_secs(5);

/// What the loop thread sends, in order. A `Failed` is last.
pub(super) enum Block {
    Samples(Vec<f32>),
    Failed(SourceError),
}

/// The message that ends the loop.
pub(super) struct Quit;

/// A capture that is streaming.
pub(super) struct Started {
    pub format: NativeFormat,
    pub blocks: Receiver<Block>,
    pub quit: pw::channel::Sender<Quit>,
    pub thread: JoinHandle<()>,
}

/// Spawn the loop thread and wait up to 5 s for the stream to stream.
pub(super) fn start() -> Result<Started, SourceError> {
    let (quit, quit_receiver) = pw::channel::channel::<Quit>();
    let (block_sender, blocks) = mpsc::channel();
    let (ready_sender, ready) = mpsc::channel();

    let thread = thread::Builder::new()
        .name("hindsight-pipewire".into())
        .spawn(move || {
            if let Err(error) = run(quit_receiver, ready_sender.clone(), block_sender) {
                let _ = ready_sender.send(Err(error));
            }
        })
        .map_err(|e| SourceError::internal(format!("the capture thread did not start: {e}")))?;

    let outcome = match ready.recv_timeout(START_TIMEOUT) {
        Ok(outcome) => outcome,
        Err(RecvTimeoutError::Timeout) => Err(SourceError::stream_failed(blocks::NO_INPUT)),
        Err(RecvTimeoutError::Disconnected) => Err(SourceError::internal(
            "the capture thread ended while starting",
        )),
    };
    match outcome {
        Ok(format) => Ok(Started {
            format,
            blocks,
            quit,
            thread,
        }),
        Err(error) => {
            // The loop may still be up (a timeout) or already on its way out; either way it ends.
            let _ = quit.send(Quit);
            let _ = thread.join();
            Err(error)
        }
    }
}

/// The state the stream's callbacks share, which is the stream's user data.
struct Capture {
    mainloop: pw::main_loop::MainLoopRc,
    ready: Sender<Result<NativeFormat, SourceError>>,
    blocks: Sender<Block>,
    format: Option<NativeFormat>,
    streaming: bool,
    /// Whether `start` has its answer, after which failures are blocks.
    answered: bool,
}

impl Capture {
    /// Answers `start` once the format is known and the stream streams.
    fn answer_if_ready(&mut self) {
        if let (false, true, Some(format)) = (self.answered, self.streaming, self.format) {
            self.answered = true;
            let _ = self.ready.send(Ok(format));
        }
    }

    /// Ends the capture: `start` gets the error, or the blocks get it last.
    fn fail(&mut self, error: SourceError) {
        if self.answered {
            let _ = self.blocks.send(Block::Failed(error));
        } else {
            self.answered = true;
            let _ = self.ready.send(Err(error));
        }
        self.mainloop.quit();
    }
}

/// Runs the loop until a `Quit` arrives or the capture fails.
///
/// Everything PipeWire is created and dropped here, because none of it may leave the thread.
/// The stream's listener goes before the stream, so a deliberate end is no failure, and the
/// block channel closes with it.
fn run(
    quit: pw::channel::Receiver<Quit>,
    ready: Sender<Result<NativeFormat, SourceError>>,
    blocks: Sender<Block>,
) -> Result<(), SourceError> {
    pw::init();
    let setup = |e: pw::Error| SourceError::stream_failed(e.to_string());

    let mainloop = pw::main_loop::MainLoopRc::new(None).map_err(setup)?;
    let context = pw::context::ContextRc::new(&mainloop, None).map_err(setup)?;
    // The probe has already found a server, so a refusal here is a server that went in between.
    let core = context
        .connect_rc(None)
        .map_err(|_| SourceError::stream_failed(blocks::NOT_RUNNING))?;

    let _quit = quit.attach(mainloop.loop_(), {
        let mainloop = mainloop.clone();
        move |Quit| mainloop.quit()
    });

    // No target: the server's default input.
    let props = properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::MEDIA_ROLE => "Music",
        *pw::keys::NODE_NAME => "hindsight-capture",
    };
    let stream = pw::stream::StreamBox::new(&core, "hindsight-capture", props).map_err(setup)?;

    let capture = Capture {
        mainloop: mainloop.clone(),
        ready,
        blocks,
        format: None,
        streaming: false,
        answered: false,
    };
    let _listener = stream
        .add_local_listener_with_user_data(capture)
        .state_changed(|_, capture, _, state| {
            if let Some(error) = blocks::state_failure(&state, capture.streaming) {
                capture.fail(error);
            } else if matches!(state, pw::stream::StreamState::Streaming) {
                capture.streaming = true;
                capture.answer_if_ready();
            }
        })
        .param_changed(|_, capture, id, param| {
            let Some(param) = param else { return };
            if id != ParamType::Format.as_raw() {
                return;
            }
            let Ok((MediaType::Audio, MediaSubtype::Raw)) = format_utils::parse_format(param)
            else {
                return;
            };
            let mut info = AudioInfoRaw::new();
            let format = info
                .parse(param)
                .ok()
                .and_then(|_| Some((info.rate(), u16::try_from(info.channels()).ok()?)))
                .filter(|&(rate, channels)| rate != 0 && channels != 0);
            match format {
                Some((sample_rate, channels)) => {
                    capture.format = Some(NativeFormat {
                        sample_rate,
                        channels,
                    });
                    capture.answer_if_ready();
                }
                None => capture.fail(SourceError::stream_failed(
                    "the audio input has no usable format",
                )),
            }
        })
        .process(|stream, capture| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let Some(data) = buffer.datas_mut().first_mut() else {
                return;
            };
            let chunk = data.chunk();
            let (offset, size, stride) = (chunk.offset(), chunk.size(), chunk.stride());
            let Some(bytes) = data.data() else { return };
            let mut samples = Vec::new();
            blocks::chunk_samples(bytes, offset, size, stride, &mut samples);
            if !samples.is_empty() {
                let _ = capture.blocks.send(Block::Samples(samples));
            }
        })
        .register()
        .map_err(setup)?;

    // Rate and channels stay open, so the server offers the input's own.
    let mut info = AudioInfoRaw::new();
    info.set_format(if cfg!(target_endian = "little") {
        AudioFormat::F32LE
    } else {
        AudioFormat::F32BE
    });
    let object = spa::pod::Object {
        type_: spa::utils::SpaTypes::ObjectParamFormat.as_raw(),
        id: ParamType::EnumFormat.as_raw(),
        properties: info.into(),
    };
    let bytes = spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(object),
    )
    .map_err(|e| SourceError::internal(format!("the audio format did not serialize: {e}")))?
    .0
    .into_inner();
    let mut params = [Pod::from_bytes(&bytes)
        .ok_or_else(|| SourceError::internal("the audio format did not serialize"))?];

    stream
        .connect(
            spa::utils::Direction::Input,
            None,
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut params,
        )
        .map_err(setup)?;

    mainloop.run();
    Ok(())
}
