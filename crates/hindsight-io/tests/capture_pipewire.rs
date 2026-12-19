//! The PipeWire backend against a real server, never the machine's own: this test starts a private
//! `pipewire` and `wireplumber` in a temporary runtime directory and re-runs itself against them.
//!
//! Four roles share this one binary, chosen by [`ROLE`]: the parent starts the server, the
//! `tests` child holds the checks, the `source` child is a virtual input playing a 440 Hz tone,
//! and the `no_server` child looks for a server where there is none.
//! It brings its own `main` because the checks run in order against one server.
#![cfg(target_os = "linux")]

mod support;

use hindsight_core::*;
use hindsight_io::{
    AudioSource, CaptureSource, CaptureState, Limits, Recording, RecordingState, SAMPLE_RATE,
    SourceContext, SourceErrorKind, StopReason, verify_stream,
};
use pipewire as pw;
use pw::{properties::properties, spa};
use std::path::Path;
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::*;

/// Which role of the binary this process has: unset for the parent, else `tests`, `source` or `no_server`.
const ROLE: &str = "HINDSIGHT_PIPEWIRE_TEST_ROLE";

/// Rate and channels of the virtual input, so that the backend has to convert.
const SOURCE_RATE: u32 = 48_000;
const SOURCE_CHANNELS: u32 = 2;

fn main() -> ExitCode {
    match std::env::var(ROLE).as_deref() {
        Ok("source") => return play_tone(),
        Ok("tests") => return run_checks(),
        Ok("no_server") => return no_server(),
        _ => {}
    }
    // Cargo's own arguments (`--list` and the like) need no answer from a test that brings its own `main`.
    if std::env::args().any(|a| a == "--list") {
        return ExitCode::SUCCESS;
    }

    for tool in ["pipewire", "wireplumber", "pw-dump"] {
        if !on_path(tool) {
            println!("skipped: `{tool}` is not on PATH, so no private PipeWire server can start");
            return ExitCode::SUCCESS;
        }
    }
    if !a_missing_server_is_reported() {
        return ExitCode::FAILURE;
    }
    let runtime = tempfile::tempdir().expect("runtime directory");
    // Dropped in reverse order: the session manager goes before the server.
    let _server = Daemon::start("pipewire", runtime.path());
    let socket = runtime.path().join("pipewire-0");
    wait_until("the server's socket", || socket.exists());
    let _session = Daemon::start("wireplumber", runtime.path());
    wait_until("the session manager", || {
        nodes_and_objects(runtime.path()).iter().any(|o| {
            o["type"] == "PipeWire:Interface:Metadata"
                && o["props"]["metadata.name"] == "sm-settings"
        })
    });

    let status = server_command(std::env::current_exe().unwrap(), runtime.path())
        .args(std::env::args().skip(1))
        .env(ROLE, "tests")
        .status()
        .expect("re-run the test binary");
    if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Re-run this binary where no server exists: the process cannot change its own environment, since
/// the workspace denies `unsafe_code`.
fn a_missing_server_is_reported() -> bool {
    let empty = tempfile::tempdir().expect("runtime directory");
    let status = server_command(std::env::current_exe().unwrap(), empty.path())
        .env("PIPEWIRE_REMOTE", "hindsight-no-such-server")
        .env(ROLE, "no_server")
        .status()
        .expect("re-run the test binary");
    status.success()
}

/// The `no_server` role: a recording refuses to be built, and says why in plain words.
fn no_server() -> ExitCode {
    let e = Recording::native(None)
        .map(|_| ())
        .expect_err("no server is running");
    assert_eq!(e.kind, SourceErrorKind::Unavailable);
    assert_eq!(e.message, "PipeWire is not running");
    println!("test a_recording_without_a_server_is_unavailable ... ok");
    ExitCode::SUCCESS
}

// ---- the private server ------------------------------------------------------------------------

fn on_path(tool: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(tool).is_file()))
}

/// A command that talks to the private server and to nothing else.
fn server_command(program: impl AsRef<std::ffi::OsStr>, runtime: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .env("XDG_RUNTIME_DIR", runtime)
        .env_remove("PIPEWIRE_REMOTE")
        .env_remove("PIPEWIRE_RUNTIME_DIR");
    command
}

/// A process that is killed when this guard goes out of scope, panic included.
struct Daemon(Child);

impl Daemon {
    fn start(program: &str, runtime: &Path) -> Daemon {
        let child = server_command(program, runtime)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|e| panic!("start {program}: {e}"));
        Daemon(child)
    }

    fn kill(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Every object the server holds, from `pw-dump`, as its `type` and `props` fields.
fn nodes_and_objects(runtime: &Path) -> Vec<serde_json::Value> {
    let output = server_command("pw-dump", runtime)
        .output()
        .expect("run pw-dump");
    let all: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap_or_default();
    all.into_iter()
        .map(|o| {
            let props = o["info"]["props"]
                .as_object()
                .or_else(|| o["props"].as_object())
                .cloned()
                .unwrap_or_default();
            serde_json::json!({ "type": o["type"], "props": props })
        })
        .collect()
}

/// The `media.class` of every node on the server.
fn node_classes() -> Vec<String> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").expect("the private runtime directory");
    nodes_and_objects(Path::new(&runtime))
        .iter()
        .filter(|o| o["type"] == "PipeWire:Interface:Node")
        .filter_map(|o| o["props"]["media.class"].as_str().map(str::to_owned))
        .collect()
}

/// Wait until `condition` holds, or panic.
fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

// ---- the virtual input -------------------------------------------------------------------------

/// The `source` role: an `Audio/Source` node that plays a 440 Hz tone whenever something listens.
fn play_tone() -> ExitCode {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None).expect("main loop");
    let context = pw::context::ContextRc::new(&mainloop, None).expect("context");
    let core = context
        .connect_rc(None)
        .expect("connect to the private server");
    // The server going away ends this process, so none is left behind by a test that was killed.
    let quit = mainloop.clone();
    let _core_listener = core
        .add_listener_local()
        .error(move |id, _, _, _| {
            if id == pw::core::PW_ID_CORE {
                quit.quit();
            }
        })
        .register();

    let stream = pw::stream::StreamBox::new(
        &core,
        "hindsight-test-tone",
        properties! {
            *pw::keys::MEDIA_CLASS => "Audio/Source",
            *pw::keys::NODE_NAME => "hindsight-test-tone",
            *pw::keys::MEDIA_TYPE => "Audio",
            *pw::keys::MEDIA_CATEGORY => "Playback",
        },
    )
    .expect("stream");
    let _listener = stream
        .add_local_listener_with_user_data(0.0_f64)
        .process(|stream, phase| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let data = &mut buffer.datas_mut()[0];
            let stride = std::mem::size_of::<f32>() * SOURCE_CHANNELS as usize;
            let frames = data.data().map_or(0, |slice| {
                let frames = slice.len() / stride;
                for frame in slice.chunks_exact_mut(stride).take(frames) {
                    *phase = (*phase + std::f64::consts::TAU * 440.0 / f64::from(SOURCE_RATE))
                        % std::f64::consts::TAU;
                    let sample = (0.5 * phase.sin()) as f32;
                    for channel in frame.as_chunks_mut::<4>().0.iter_mut() {
                        *channel = sample.to_le_bytes();
                    }
                }
                frames
            });
            let chunk = data.chunk_mut();
            *chunk.offset_mut() = 0;
            *chunk.stride_mut() = stride as _;
            *chunk.size_mut() = (stride * frames) as _;
        })
        .register()
        .expect("listener");

    let mut format = spa::param::audio::AudioInfoRaw::new();
    format.set_format(spa::param::audio::AudioFormat::F32LE);
    format.set_rate(SOURCE_RATE);
    format.set_channels(SOURCE_CHANNELS);
    let mut position = [0; spa::param::audio::MAX_CHANNELS];
    position[0] = spa::sys::SPA_AUDIO_CHANNEL_FL;
    position[1] = spa::sys::SPA_AUDIO_CHANNEL_FR;
    format.set_position(position);
    let bytes = pw::spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &pw::spa::pod::Value::Object(pw::spa::pod::Object {
            type_: spa::sys::SPA_TYPE_OBJECT_Format,
            id: spa::sys::SPA_PARAM_EnumFormat,
            properties: format.into(),
        }),
    )
    .unwrap()
    .0
    .into_inner();
    let mut params = [spa::pod::Pod::from_bytes(&bytes).unwrap()];
    stream
        .connect(
            spa::utils::Direction::Output,
            None,
            pw::stream::StreamFlags::MAP_BUFFERS | pw::stream::StreamFlags::RT_PROCESS,
            &mut params,
        )
        .expect("connect the stream");
    mainloop.run();
    ExitCode::SUCCESS
}

// ---- the checks --------------------------------------------------------------------------------

/// The `tests` role, run in order against the one server the parent started.
fn run_checks() -> ExitCode {
    type Check = fn(&mut Option<Daemon>);
    let checks: [(&str, Check); 4] = [
        ("a_server_without_an_input_is_unavailable", no_input),
        ("a_tone_is_captured_in_the_seam_format", capture_a_tone),
        ("a_tone_is_recorded_and_saved", record_a_tone),
        ("an_input_that_vanishes_fails_the_capture", input_vanishes),
    ];
    // The tone starts after the first check, which needs a server with no input.
    let mut tone: Option<Daemon> = None;
    for (name, check) in checks {
        check(&mut tone);
        println!("test {name} ... ok");
    }
    ExitCode::SUCCESS
}

fn no_input(_: &mut Option<Daemon>) {
    let e = CaptureSource::native()
        .map(|_| ())
        .expect_err("no input exists");
    assert_eq!(e.kind, SourceErrorKind::Unavailable);
    assert_eq!(e.message, "no audio input found");

    let e = Recording::native(None)
        .map(|_| ())
        .expect_err("no input exists");
    assert_eq!(e.kind, SourceErrorKind::Unavailable);
    assert_eq!(e.message, "no audio input found");
}

/// Start the virtual input and wait until `native()` sees it.
fn start_tone(tone: &mut Option<Daemon>) {
    let exe = std::env::current_exe().unwrap();
    *tone = Some(Daemon(
        Command::new(exe)
            .env(ROLE, "source")
            .spawn()
            .expect("start the virtual input"),
    ));
    wait_until("the virtual input to show", || {
        CaptureSource::native().is_ok()
    });
}

/// A context with room for the longest take here, and a store path that is never written.
fn context() -> SourceContext {
    SourceContext {
        limits: Limits {
            max_bytes: 1 << 30,
            max_seconds: 60,
        },
        store_path: std::env::temp_dir().join("never-written.media"),
    }
}

fn capture_a_tone(tone: &mut Option<Daemon>) {
    start_tone(tone);
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();

    let source = Arc::new(CaptureSource::native().expect("an input exists"));
    assert_eq!(source.state(), CaptureState::Idle);
    source.begin().expect("begin");
    assert_eq!(source.state(), CaptureState::Capturing);

    let started = Instant::now();
    std::thread::sleep(Duration::from_millis(500));
    // Capturing opens one input stream and plays nothing (FR-019).
    let classes = node_classes();
    let count = |class: &str| classes.iter().filter(|c| *c == class).count();
    assert_eq!(count("Stream/Input/Audio"), 1, "{classes:?}");
    assert_eq!(count("Stream/Output/Audio"), 0, "{classes:?}");
    assert_eq!(
        source.prepare(&context()).unwrap_err().kind,
        SourceErrorKind::StillCapturing
    );
    assert_eq!(
        source.open().map(|_| ()).unwrap_err().kind,
        SourceErrorKind::StillCapturing
    );
    std::thread::sleep(Duration::from_secs(2).saturating_sub(started.elapsed()));
    let played = started.elapsed();
    source.end().expect("end");

    let attached = engine.attach_source(&take.id, source.clone()).unwrap();
    assert_eq!(attached.state, TakeState::Complete);
    let described = source.prepare(&context()).unwrap();
    let samples = described
        .exact_samples
        .expect("a recording knows its length");
    assert_eq!(
        verify_stream(&mut *source.open().unwrap()).unwrap(),
        samples
    );
    let expected = played.as_secs_f64() * f64::from(SAMPLE_RATE);
    assert!(
        (samples as f64 - expected).abs() < 0.4 * f64::from(SAMPLE_RATE),
        "about {expected} samples were played, got {samples}"
    );
    let heard = read_all(&*source).unwrap();
    let hz = zero_crossing_hz(&heard[200..heard.len() - 200]);
    assert!(
        (hz - 440.0).abs() < 5.0,
        "the tone keeps its pitch: {hz} Hz"
    );
}

fn record_a_tone(_: &mut Option<Daemon>) {
    let recording = Recording::native(None).expect("an input exists");
    assert_eq!(recording.state(), RecordingState::Idle);
    let count = |class: &str| node_classes().iter().filter(|c| *c == class).count();
    assert_eq!(count("Stream/Input/Audio"), 0, "no input before start");

    recording.start().expect("start");
    assert_eq!(recording.state(), RecordingState::Recording);
    let started = Instant::now();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(count("Stream/Input/Audio"), 1);
    assert_eq!(count("Stream/Output/Audio"), 0, "recording plays nothing");
    std::thread::sleep(Duration::from_secs(2).saturating_sub(started.elapsed()));
    let played = started.elapsed();
    recording.stop().expect("stop");
    assert_eq!(
        recording.state(),
        RecordingState::Stopped(StopReason::Player)
    );

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tone.opus");
    recording.save_to(&path).expect("save");
    assert_eq!(recording.state(), RecordingState::Saved);

    let prepared = prepare_file(&path).expect("the file is a source");
    let heard = read_all(&prepared.source).expect("read back");
    let expected = played.as_secs_f64() * f64::from(SAMPLE_RATE);
    assert!(
        (heard.len() as f64 - expected).abs() < 0.4 * f64::from(SAMPLE_RATE),
        "about {expected} samples were played, got {}",
        heard.len()
    );
    // The encoder rings around the tone's abrupt start, so the pitch is read from the middle.
    let middle = &heard[heard.len() / 4..heard.len() * 3 / 4];
    let hz = zero_crossing_hz(middle);
    assert!(
        (hz - 440.0).abs() < 5.0,
        "the tone keeps its pitch: {hz} Hz"
    );
}

fn input_vanishes(tone: &mut Option<Daemon>) {
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    let source = Arc::new(CaptureSource::native().expect("the input is still there"));
    source.begin().expect("begin");
    std::thread::sleep(Duration::from_millis(500));

    tone.as_mut().expect("the tone runs").kill();
    wait_until("the failure to show", || {
        source.state() == CaptureState::Failed
    });

    assert_eq!(
        source.end().unwrap_err().kind,
        SourceErrorKind::StreamFailed
    );
    assert_eq!(source.state(), CaptureState::Failed);
    let e = engine.attach_source(&take.id, source).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Interrupted, "{e}");
    let t = engine.take(&take.id).unwrap();
    assert_eq!(t.state, TakeState::Receiving);
    assert!(t.media.is_none() && t.completed_at.is_none());
    assert!(engine.start_analysis(&take.id).is_err());
}
