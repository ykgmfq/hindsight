//! `FileSource` on its own, without an engine: its lifecycle, what `prepare` reads,
//! which paths it accepts and what it leaves alone.
mod support;

use hindsight_io::{
    AudioSource, FileSource, Limits, SelectionReason, SourceContext, SourceErrorKind, SourceKind,
    decoder_versions,
};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use support::*;

/// A context with generous limits and a store path inside `dir`.
fn context(dir: &Path) -> SourceContext {
    SourceContext {
        limits: Limits {
            max_bytes: 1 << 30,
            max_seconds: 1800,
        },
        store_path: dir.join("take.media"),
    }
}

/// Everything that identifies a file and its directory: content, times, inode and the names beside it.
fn fingerprint(path: &Path) -> (String, std::time::SystemTime, u64, Vec<String>) {
    let meta = std::fs::metadata(path).unwrap();
    let mut names: Vec<String> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    (
        sha256_file(path),
        meta.modified().unwrap(),
        meta.ino(),
        names,
    )
}

#[test]
fn the_description_holds_what_the_probe_found() {
    let dir = tempfile::tempdir().unwrap();
    let path = media_fixture("two_audio_tracks.mkv");
    let source = FileSource::new(&path);
    let ctx = context(dir.path());
    let d = source.prepare(&ctx).unwrap();

    assert_eq!(d.kind, SourceKind::File);
    assert_eq!(d.label, path.display().to_string());
    assert!(d.container.contains("matroska"), "{}", d.container);
    assert!((d.duration_seconds - 2.0).abs() < 0.1);
    assert!(!d.has_video);
    assert_eq!(d.audio_track_count, 2);
    assert_eq!(d.exact_samples, None);
    let track = d.audio_track.unwrap();
    assert_eq!(track.stream_index, 1);
    assert_eq!(track.selection_reason, SelectionReason::DefaultDisposition);
    let stored = d.stored.unwrap();
    assert_eq!(stored.path, ctx.store_path);
    assert_eq!(stored.size_bytes, std::fs::metadata(&path).unwrap().len());
    assert_eq!(stored.sha256, sha256_file(&path));

    let video = FileSource::new(media_fixture("video_audio.mp4"));
    assert!(
        video
            .prepare(&context(tempfile::tempdir().unwrap().path()))
            .unwrap()
            .has_video
    );
}

#[test]
fn the_decoder_version_is_the_libavcodec_version_and_the_stream_reports_it() {
    let prepared = prepare_file(&media_fixture("tone.flac")).unwrap();
    let version = decoder_versions().libavcodec;
    assert_eq!(prepared.source.decoder_version(), version);
    assert_eq!(prepared.source.open().unwrap().info().decoder, version);
    assert_eq!(
        prepared.source.open().unwrap().info().announced_samples,
        None
    );
}

/// Overwrite the payload of the `mdat` box of an MP4 with a pattern, leaving every other box alone.
fn corrupt_mdat(bytes: &mut [u8]) {
    let mut at = 0;
    while at + 8 <= bytes.len() {
        let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        if &bytes[at + 4..at + 8] == b"mdat" {
            for (i, b) in bytes[at + 8..at + size].iter_mut().enumerate() {
                *b = (i * 7 + 3) as u8;
            }
            return;
        }
        assert!(size >= 8, "unexpected box");
        at += size;
    }
    panic!("no mdat box");
}

#[test]
fn prepare_reads_no_audio() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = std::fs::read(media_fixture("tone.m4a")).unwrap();
    corrupt_mdat(&mut bytes);
    let path = dir.path().join("broken_audio.m4a");
    std::fs::write(&path, &bytes).unwrap();

    // The container and the codec are intact, so it can be described.
    let prepared = prepare_file(&path).expect("describes without decoding");
    assert_eq!(prepared.description.audio_track.unwrap().codec, "aac");
    // The audio itself is not what the intact file holds, so decoding was never needed.
    let intact = prepare_file(&media_fixture("tone.m4a")).unwrap();
    assert_ne!(
        read_all(&prepared.source).unwrap_or_default(),
        read_all(&intact.source).unwrap()
    );
}

#[test]
fn a_file_source_serves_one_take_and_opens_only_after_prepare() {
    let dir = tempfile::tempdir().unwrap();
    let source = FileSource::new(media_fixture("tone.flac"));
    let e = source.open().err().unwrap();
    assert_eq!(e.kind, SourceErrorKind::Internal);

    source.prepare(&context(dir.path())).unwrap();
    let other = tempfile::tempdir().unwrap();
    let e = source.prepare(&context(other.path())).unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::Internal);
    assert!(e.message.contains("one take"), "{}", e.message);
    assert!(!other.path().join("take.media").exists());
    assert!(source.open().is_ok(), "the first preparation is untouched");
}

#[test]
fn a_failed_prepare_leaves_no_copy_and_the_source_unusable() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path());
    let source = FileSource::new(media_fixture("corrupt.m4a"));
    let e = source.prepare(&ctx).unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::UndecodableMedia);
    assert!(!ctx.store_path.exists(), "the copy is deleted");
    assert_eq!(
        source.prepare(&ctx).unwrap_err().kind,
        SourceErrorKind::Internal
    );
    assert_eq!(source.open().err().unwrap().kind, SourceErrorKind::Internal);
}

#[test]
fn only_absolute_local_paths_are_opened() {
    let dir = tempfile::tempdir().unwrap();
    for (what, path) in [
        ("an URL", PathBuf::from("http://example.invalid/take.flac")),
        ("a file URL", PathBuf::from("file:///tmp/take.flac")),
        ("a relative path", PathBuf::from("tone.flac")),
        ("a missing file", dir.path().join("nope.flac")),
        ("a directory", dir.path().to_path_buf()),
    ] {
        let ctx = context(dir.path());
        let e = FileSource::new(&path).prepare(&ctx).unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::InvalidPath, "{what}: {e}");
        assert!(
            e.message.contains(&path.display().to_string()),
            "{what}: {}",
            e.message
        );
        assert!(!ctx.store_path.exists(), "{what}");
    }
}

#[test]
fn a_playlist_cannot_make_the_decoder_open_the_network() {
    // A local file that names an http URL must not make FFmpeg connect.
    // The demuxers refuse these playlists on their own too,
    // so this pins the outcome, not the whitelist alone.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/segment.wav", listener.local_addr().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let playlists = [
        (
            "remote.ffconcat",
            format!("ffconcat version 1.0\nfile '{url}'\n"),
        ),
        (
            "remote.m3u8",
            format!("#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2,\n{url}\n#EXT-X-ENDLIST\n"),
        ),
    ];
    for (name, text) in playlists {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        let outcome = prepare_file(&path);
        assert!(outcome.is_err(), "{name} must not be accepted as audio");
    }
    assert!(
        matches!(listener.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock),
        "something connected to the address named in a playlist"
    );
}

#[test]
fn the_source_file_is_never_modified_renamed_or_removed() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "tone.flac",
        "scale_g_major.m4a",
        "video_audio.mp4",
        "corrupt.m4a",
    ] {
        let path = dir.path().join(name);
        std::fs::copy(media_fixture(name), &path).unwrap();
        let before = fingerprint(&path);
        let store = tempfile::tempdir().unwrap();
        let source = FileSource::new(&path);
        let _ = source.prepare(&context(store.path()));
        let _ = read_all(&source);
        let _ = read_all(&source);
        assert_eq!(fingerprint(&path), before, "{name}");
    }
}
