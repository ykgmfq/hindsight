//! The parts of the PipeWire backend that need no server: reading a buffer, choosing an input,
//! and naming a failure.

use hindsight_audio::SourceError;
use pipewire::stream::StreamState;

/// Message when the server has no input to record from.
pub(super) const NO_INPUT: &str = "no audio input found";
/// Message when the connection to the server is refused.
pub(super) const NOT_RUNNING: &str = "PipeWire is not running";
/// Message when the input goes away during a capture and the server says nothing more.
pub(super) const DISCONNECTED: &str = "the audio input was disconnected";

/// The registry fields the choice of an input uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct NodeInfo {
    pub id: u32,
    pub media_class: String,
    pub name: String,
}

/// Whether the node is an input: a source, or a virtual one. Sinks, their monitors and
/// streams are not.
fn is_input(class: &str) -> bool {
    matches!(class, "Audio/Source" | "Audio/Source/Virtual")
}

/// The number of inputs among the registry's nodes.
pub(super) fn count_inputs(nodes: &[NodeInfo]) -> usize {
    nodes.iter().filter(|n| is_input(&n.media_class)).count()
}

/// Checks that an input exists. The stream itself is connected to the server's default
/// input, so the node is not named further.
pub(super) fn require_input(nodes: &[NodeInfo]) -> Result<(), SourceError> {
    match count_inputs(nodes) {
        0 => Err(SourceError::unavailable(NO_INPUT)),
        _ => Ok(()),
    }
}

/// Appends the samples of one mapped SPA data block to `out`.
///
/// `offset`, `size` and `stride` are the chunk's. Only whole frames are taken (a frame is
/// `stride` bytes, or one sample when the stride is not usable), and nothing outside `data` is
/// read, so a chunk the server filled badly yields fewer samples, never a panic.
pub(super) fn chunk_samples(data: &[u8], offset: u32, size: u32, stride: i32, out: &mut Vec<f32>) {
    const SAMPLE: usize = size_of::<f32>();
    let Some(available) = data.len().checked_sub(offset as usize) else {
        return;
    };
    let frame = match usize::try_from(stride) {
        Ok(s) if s >= SAMPLE && s.is_multiple_of(SAMPLE) => s,
        _ => SAMPLE,
    };
    let bytes = (size as usize).min(available) / frame * frame;
    let start = offset as usize;
    let (samples, _) = data[start..start + bytes].as_chunks::<SAMPLE>();
    out.extend(samples.iter().map(|b| f32::from_ne_bytes(*b)));
}

/// The failure a stream state stands for, if any.
///
/// `was_streaming` is whether the stream reached `Streaming` before: an unconnected stream is
/// only a failure after that, because before it, it is simply not connected yet.
/// An input that goes away leaves the stream unlinked, which shows as `Paused` and not as
/// `Unconnected`; nothing in this backend pauses a stream, so that too is a disconnect.
pub(super) fn state_failure(state: &StreamState, was_streaming: bool) -> Option<SourceError> {
    match state {
        StreamState::Error(message) if message.is_empty() => {
            Some(SourceError::stream_failed("the audio stream failed"))
        }
        StreamState::Error(message) => Some(SourceError::stream_failed(message.clone())),
        StreamState::Unconnected | StreamState::Paused if was_streaming => {
            Some(SourceError::stream_failed(DISCONNECTED))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hindsight_audio::SourceErrorKind;

    fn bytes(samples: &[f32]) -> Vec<u8> {
        samples.iter().flat_map(|s| s.to_ne_bytes()).collect()
    }

    fn node(class: &str) -> NodeInfo {
        NodeInfo {
            id: 1,
            media_class: class.into(),
            name: "n".into(),
        }
    }

    #[test]
    fn a_chunk_gives_its_samples() {
        let data = bytes(&[0.1, 0.2, 0.3, 0.4]);
        let mut out = Vec::new();
        chunk_samples(&data, 0, 16, 8, &mut out);
        assert_eq!(out, [0.1, 0.2, 0.3, 0.4]);
    }

    #[test]
    fn the_offset_skips_bytes_at_the_start() {
        let data = bytes(&[9.0, 0.2, 0.3]);
        let mut out = Vec::new();
        chunk_samples(&data, 4, 8, 4, &mut out);
        assert_eq!(out, [0.2, 0.3]);
    }

    #[test]
    fn an_empty_chunk_gives_nothing() {
        let data = bytes(&[0.1, 0.2]);
        let mut out = Vec::new();
        chunk_samples(&data, 0, 0, 8, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn a_size_that_is_not_a_whole_frame_drops_the_partial_frame() {
        let data = bytes(&[0.1, 0.2, 0.3, 0.4]);
        let mut out = Vec::new();
        // Stereo frames of 8 bytes; 14 bytes hold one whole frame.
        chunk_samples(&data, 0, 14, 8, &mut out);
        assert_eq!(out, [0.1, 0.2]);
    }

    #[test]
    fn a_size_past_the_buffer_is_cut_to_the_buffer() {
        let data = bytes(&[0.1, 0.2, 0.3]);
        let mut out = Vec::new();
        chunk_samples(&data, 4, 400, 4, &mut out);
        assert_eq!(out, [0.2, 0.3]);
    }

    #[test]
    fn an_offset_past_the_end_gives_nothing() {
        let data = bytes(&[0.1, 0.2]);
        let mut out = Vec::new();
        chunk_samples(&data, 9, 8, 4, &mut out);
        assert!(out.is_empty());
        chunk_samples(&data, u32::MAX, u32::MAX, 4, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn an_unusable_stride_counts_single_samples() {
        let data = bytes(&[0.1, 0.2, 0.3]);
        for stride in [0, -4, 3, 6] {
            let mut out = Vec::new();
            chunk_samples(&data, 0, 12, stride, &mut out);
            assert_eq!(out, [0.1, 0.2, 0.3], "stride {stride}");
        }
    }

    #[test]
    fn sources_and_virtual_sources_are_inputs() {
        let nodes = [
            node("Audio/Sink"),
            node("Audio/Source"),
            node("Audio/Source/Virtual"),
        ];
        assert_eq!(count_inputs(&nodes), 2);
        assert!(require_input(&nodes).is_ok());
    }

    #[test]
    fn sinks_streams_and_video_are_not_inputs() {
        let nodes = [
            node("Audio/Sink"),
            node("Stream/Output/Audio"),
            node("Stream/Input/Audio"),
            node("Video/Source"),
            node("Audio/Duplex"),
        ];
        assert_eq!(count_inputs(&nodes), 0);
        let error = require_input(&nodes).expect_err("no input");
        assert_eq!(error.kind, SourceErrorKind::Unavailable);
        assert_eq!(error.message, "no audio input found");
    }

    #[test]
    fn no_nodes_is_no_input() {
        let error = require_input(&[]).expect_err("no input");
        assert_eq!(error.message, "no audio input found");
    }

    #[test]
    fn a_stream_error_carries_the_servers_message() {
        let error = state_failure(&StreamState::Error("no such node".into()), false).unwrap();
        assert_eq!(error.kind, SourceErrorKind::StreamFailed);
        assert_eq!(error.message, "no such node");
    }

    #[test]
    fn an_error_without_a_message_still_says_something() {
        let error = state_failure(&StreamState::Error(String::new()), true).unwrap();
        assert_eq!(error.kind, SourceErrorKind::StreamFailed);
        assert!(!error.message.is_empty());
    }

    #[test]
    fn unconnected_after_streaming_is_a_disconnect() {
        let error = state_failure(&StreamState::Unconnected, true).unwrap();
        assert_eq!(error.kind, SourceErrorKind::StreamFailed);
        assert_eq!(error.message, "the audio input was disconnected");
    }

    #[test]
    fn paused_after_streaming_is_a_disconnect() {
        let error = state_failure(&StreamState::Paused, true).unwrap();
        assert_eq!(error.message, "the audio input was disconnected");
    }

    #[test]
    fn states_on_the_way_up_are_no_failure() {
        assert!(state_failure(&StreamState::Unconnected, false).is_none());
        assert!(state_failure(&StreamState::Paused, false).is_none());
        for state in [StreamState::Connecting, StreamState::Streaming] {
            assert!(state_failure(&state, true).is_none(), "{state:?}");
        }
    }
}
