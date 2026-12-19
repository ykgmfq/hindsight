//! The words for engine errors and analysis reason codes. Anything the table does not cover
//! keeps the engine's own message.

use std::path::Path;

use hindsight_core::{Error, ErrorKind};

use crate::i18n::{ntr, tr};

/// What the engine's error does not say but the caller knows.
#[derive(Debug, Default, Clone, Copy)]
pub struct ErrorContext<'a> {
    /// The file the player chose, when the engine's detail does not name one.
    pub file: Option<&'a str>,
    /// Measures that fail the time-signature check, from the score's consistency issues.
    pub inconsistent_measures: Option<usize>,
}

/// The last component of `path`, or `path` itself when it has none.
fn base_name(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
}

/// The path the engine put in the error's detail.
fn detail_path(err: &Error) -> Option<&str> {
    err.detail.get("path").and_then(|v| v.as_str())
}

/// The file the error is about: the engine's own path first, else the one the caller chose.
fn file_name(err: &Error, ctx: &ErrorContext) -> Option<String> {
    detail_path(err)
        .map(base_name)
        .or(ctx.file)
        .map(str::to_string)
}

/// The engine message without the leading "{file}: " the engine puts before the reason.
fn problem(err: &Error, ctx: &ErrorContext) -> String {
    let message = err.message.as_str();
    let rest = [detail_path(err), ctx.file]
        .into_iter()
        .flatten()
        .chain(detail_path(err).map(base_name))
        .find_map(|name| message.strip_prefix(name)?.strip_prefix(": "))
        .unwrap_or(message);
    rest.trim_end_matches('.').to_string()
}

/// Replaces each placeholder of a translated template with its value.
fn fill(template: String, values: &[(&str, &str)]) -> String {
    values
        .iter()
        .fold(template, |text, (key, value)| text.replace(key, value))
}

/// `value` to one decimal place, without a trailing `.0`.
fn trimmed(value: f64) -> String {
    let tenths = (value * 10.0).round() as u64;
    if tenths.is_multiple_of(10) {
        (tenths / 10).to_string()
    } else {
        format!("{}.{}", tenths / 10, tenths % 10)
    }
}

/// A size limit in binary units: `4 GiB`.
pub fn size_limit(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= KIB.powi(3) {
        tr("{value} GiB").replace("{value}", &trimmed(b / KIB.powi(3)))
    } else if b >= KIB.powi(2) {
        tr("{value} MiB").replace("{value}", &trimmed(b / KIB.powi(2)))
    } else if b >= KIB {
        tr("{value} KiB").replace("{value}", &trimmed(b / KIB))
    } else {
        let n = u32::try_from(bytes).unwrap_or(u32::MAX);
        ntr("{value} byte", "{value} bytes", n).replace("{value}", &bytes.to_string())
    }
}

/// A duration limit: `30 minutes`, `1 min 30 s`, `45 s`.
pub fn duration_limit(seconds: u32) -> String {
    let (m, s) = (seconds / 60, seconds % 60);
    if m == 0 {
        tr("{s} s").replace("{s}", &s.to_string())
    } else if s == 0 {
        ntr("{n} minute", "{n} minutes", m).replace("{n}", &m.to_string())
    } else {
        fill(
            tr("{m} min {s} s"),
            &[("{m}", &m.to_string()), ("{s}", &s.to_string())],
        )
    }
}

/// A numeric limit from the error's detail, formatted by `format`.
fn limit_text(err: &Error, key: &str, format: impl Fn(u64) -> String) -> Option<String> {
    err.detail.get(key)?.as_u64().map(format)
}

/// The sentence for an engine error, or the engine's message when the table has no row for the
/// kind or the data for the row is missing.
pub fn error_sentence(err: &Error, ctx: &ErrorContext) -> String {
    let fallback = || err.message.clone();
    let file = || file_name(err, ctx);
    let sentence = match err.kind {
        ErrorKind::InvalidScore => file().map(|f| {
            fill(
                tr("“{file}” is not a MusicXML score the app can read: {problem}."),
                &[("{file}", &f), ("{problem}", &problem(err, ctx))],
            )
        }),
        ErrorKind::InvalidSidecar => file().map(|f| {
            fill(
                tr("The OMR sidecar “{file}” is not valid: {problem}. Nothing was added."),
                &[("{file}", &f), ("{problem}", &problem(err, ctx))],
            )
        }),
        ErrorKind::ScoreInconsistent => ctx.inconsistent_measures.map(|n| {
            let count = u32::try_from(n).unwrap_or(u32::MAX);
            ntr(
                "Takes cannot be added: {n} measure does not match its time signature.",
                "Takes cannot be added: {n} measures do not match their time signature.",
                count,
            )
            .replace("{n}", &n.to_string())
        }),
        ErrorKind::UndecodableMedia => {
            file().map(|f| tr("“{file}” could not be decoded as audio or video.").replace("{file}", &f))
        }
        ErrorKind::NoAudioTrack => {
            file().map(|f| tr("“{file}” contains video but no audio track.").replace("{file}", &f))
        }
        ErrorKind::TooLarge => file().zip(limit_text(err, "max_media_bytes", size_limit)).map(
            |(f, limit)| {
                fill(
                    tr("“{file}” is larger than the limit of {limit}."),
                    &[("{file}", &f), ("{limit}", &limit)],
                )
            },
        ),
        ErrorKind::TooLong => file()
            .zip(limit_text(err, "max_media_seconds", |s| {
                duration_limit(u32::try_from(s).unwrap_or(u32::MAX))
            }))
            .map(|(f, limit)| {
                fill(
                    tr("“{file}” is longer than the limit of {limit}."),
                    &[("{file}", &f), ("{limit}", &limit)],
                )
            }),
        ErrorKind::SourceChanged => file().map(|f| {
            tr("“{file}” changed while it was being copied. If it is still being written, try again when it is finished.")
                .replace("{file}", &f)
        }),
        ErrorKind::Interrupted => {
            file().map(|f| tr("Reading “{file}” stopped part-way. Try again.").replace("{file}", &f))
        }
        _ => None,
    };
    sentence.unwrap_or_else(fallback)
}

/// What went wrong with a recording, as far as the player is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordingFailure {
    NoServer,
    NoInput,
    NoOpus,
    NoCapture,
    /// The input is missing or blocked when the recording starts.
    StartFailed,
    InputLost {
        has_audio: bool,
    },
    LimitReached {
        seconds: u32,
    },
    WriteFailed,
    /// Anything the table has no row for: the IO module's message stands.
    Other,
}

impl RecordingFailure {
    /// The failure behind one of the IO module's "unavailable" messages.
    pub fn from_unavailable(message: &str) -> Option<RecordingFailure> {
        match message.trim_end_matches('.') {
            "PipeWire is not running" => Some(RecordingFailure::NoServer),
            "no audio input found" => Some(RecordingFailure::NoInput),
            "this system's FFmpeg cannot write Opus" => Some(RecordingFailure::NoOpus),
            "audio capture is not available on this build" => Some(RecordingFailure::NoCapture),
            _ => None,
        }
    }
}

/// The sentence for a recording's failure. `message` is the IO module's own and is quoted as the
/// reason, or shown as it is for `Other`.
pub fn recording_failure_sentence(failure: &RecordingFailure, message: &str) -> String {
    let reason = message.trim_end_matches('.');
    match failure {
        RecordingFailure::NoServer => tr("PipeWire is not running, so the app cannot record."),
        RecordingFailure::NoInput => tr("No audio input was found, so the app cannot record."),
        RecordingFailure::NoOpus => {
            tr("This system’s FFmpeg cannot write Opus, so the app cannot record.")
        }
        RecordingFailure::NoCapture => {
            tr("Audio capture is not available in this build of the app, so it cannot record.")
        }
        RecordingFailure::StartFailed => {
            tr("The audio input could not be opened: {reason}.").replace("{reason}", reason)
        }
        RecordingFailure::InputLost { has_audio: true } => tr(
            "The recording stopped because the audio input was lost: {reason}. What was captured can still be saved.",
        )
        .replace("{reason}", reason),
        RecordingFailure::InputLost { has_audio: false } => tr(
            "The recording stopped because the audio input was lost: {reason}. Nothing was captured.",
        )
        .replace("{reason}", reason),
        RecordingFailure::LimitReached { seconds } => {
            tr("The recording stopped by itself at the limit of {limit}.")
                .replace("{limit}", &duration_limit(*seconds))
        }
        RecordingFailure::WriteFailed => tr(
            "The recording could not be saved: {reason}. It is kept, so you can choose another place.",
        )
        .replace("{reason}", reason),
        RecordingFailure::Other => message.to_string(),
    }
}

/// The sentence for an analysis ending's reason code (`outcome_reason`, or the error of a
/// failed analysis), or `message` unchanged for any other code.
pub fn reason_sentence(code: &str, message: &str, ctx: &ErrorContext) -> String {
    match code {
        "stored_copy_changed" => tr(
            "The saved copy of this recording is missing or has changed, so it cannot be analysed again. The earlier report is kept.",
        ),
        "source_failed" => tr("Reading this recording stopped part-way: {message}.")
            .replace("{message}", message.trim_end_matches('.')),
        "decode_error" => match ctx.file {
            Some(f) => tr("“{file}” could not be decoded as audio.").replace("{file}", f),
            None => message.to_string(),
        },
        _ => message.to_string(),
    }
}

/// The engine's unreviewed-score notice in the app's words. A notice the app does not know is
/// shown as the engine wrote it.
pub fn unreviewed_notice_words(notice: &str) -> String {
    const KNOWN: &str = "This score is unreviewed: its notes have not been checked against the printed score, so some of the deviations below may come from mistakes in the score and not from the performance.";
    if notice == KNOWN {
        tr(
            "This score is unreviewed: its notes have not been checked against the printed score, so some of the deviations below may come from mistakes in the score and not from the performance.",
        )
    } else {
        notice.to_string()
    }
}
