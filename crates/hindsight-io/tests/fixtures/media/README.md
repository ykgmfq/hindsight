# Media fixtures

Tiny media files for the take tests of `hindsight-io` and `hindsight-cli`.
They are committed, so the tests need no `ffmpeg` binary, and `make_fixtures.sh` regenerates them.
`golden_split.rs` treats every file here except this README and the script as a take, so put other fixtures elsewhere (`../seam/`).
Apart from the two `scale_g_major` takes, nothing here is a performance: the tones only give the probe something to read.

| File | What it is | Used for |
|---|---|---|
| `tone.flac` | 220 Hz sine, FLAC | audio files of every container are stored intact |
| `tone.mp3` | 220 Hz sine, MP3 | the same |
| `tone.m4a` | 220 Hz sine, AAC in MP4 | the same |
| `tone.webm` | 220 Hz sine, Opus in WebM | the same |
| `video_audio.mp4` | grey MPEG-4 video plus a 220 Hz AAC track | a video file is used for its audio track only |
| `video_only.mp4` | the same video with no audio | `no_audio_track` |
| `two_audio_tracks.mkv` | two FLAC tracks: 220 Hz (stream 0) and 330 Hz (stream 1, flagged `default`) | the default-flagged track is chosen |
| `corrupt.m4a` | `tone.m4a` cut short (the `moov` index is at the end) | `undecodable_media` |
| `not_audio.flac` | one line of text with an audio extension | `undecodable_media` |
| `scale_g_major.m4a` | synthesised clean take of `scores/scale_g_major.musicxml` | `hindsight run` walkthrough, `cli_run.rs` |
| `scale_g_major_restart.webm` | synthesised take that stumbles in bar 9 and restarts from there | `hindsight run` walkthrough, `cli_run.rs` |

The two `scale_g_major` takes are performances, synthesised by an ignored test of the engine and transcoded by `make_fixtures.sh`.
`../seam/rate_change.mp3` is a file whose sample rate changes mid-stream, for `seam_conversion.rs`.
Re-running the script re-encodes every file, and the bytes of some change with the FFmpeg version, so commit only the files you mean to change.
