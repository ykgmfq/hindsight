//! The seam format: chunk rules and the constants that every source depends on.

use hindsight_audio::*;

#[test]
fn the_seam_is_mono_f32_at_22050_hz() {
    assert_eq!(SAMPLE_RATE, 22_050);
    assert_eq!(
        SEAM,
        SeamFormat {
            sample_rate: 22_050,
            channels: 1,
            sample: SampleType::F32
        }
    );
}

#[test]
fn a_finite_chunk_is_valid() {
    verify_chunk(&[0.0, -1.0, 1.0, 0.25]).unwrap();
}

#[test]
fn an_empty_chunk_is_a_format_mismatch() {
    let e = verify_chunk(&[]).unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::FormatMismatch);
}

#[test]
fn nan_and_infinity_are_format_mismatches_that_name_the_offset() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let e = verify_chunk(&[0.0, 0.5, bad]).unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::FormatMismatch);
        assert!(e.message.contains("offset 2"), "{}", e.message);
    }
}

#[test]
fn an_error_displays_its_reason_and_message() {
    let e = SourceError::stream_failed("the device went away");
    assert_eq!(e.to_string(), "stream_failed: the device went away");
}

#[test]
fn every_kind_has_a_distinct_snake_case_reason() {
    let kinds = [
        SourceErrorKind::InvalidPath,
        SourceErrorKind::TooLarge,
        SourceErrorKind::TooLong,
        SourceErrorKind::SourceChanged,
        SourceErrorKind::Interrupted,
        SourceErrorKind::UndecodableMedia,
        SourceErrorKind::NoAudioTrack,
        SourceErrorKind::StreamFailed,
        SourceErrorKind::StreamEndedEarly,
        SourceErrorKind::FormatMismatch,
        SourceErrorKind::StoredCopyChanged,
        SourceErrorKind::StillCapturing,
        SourceErrorKind::Unavailable,
        SourceErrorKind::Internal,
    ];
    let mut seen: Vec<&str> = kinds.iter().map(|k| k.reason()).collect();
    assert!(
        seen.iter()
            .all(|r| r.chars().all(|c| c.is_ascii_lowercase() || c == '_'))
    );
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), kinds.len());
}

#[test]
fn audio_track_keeps_the_serde_shape_of_the_engine() {
    let track = AudioTrack {
        stream_index: 1,
        codec: "flac".into(),
        channels: 2,
        sample_rate: 44_100,
        language: None,
        title: None,
        is_default: true,
        selection_reason: SelectionReason::DefaultDisposition,
    };
    let json = serde_json::to_value(&track).unwrap();
    assert_eq!(json["selection_reason"], "default_disposition");
    assert_eq!(json["stream_index"], 1);
    assert!(json["language"].is_null());
    assert_eq!(serde_json::from_value::<AudioTrack>(json).unwrap(), track);
}
