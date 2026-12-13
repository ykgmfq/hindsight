# Media fixtures

Tiny media files (2 s each) for the take tests. They are committed, so the tests need no `ffmpeg`
binary. `make_fixtures.sh` regenerates them; it needs an `ffmpeg` with FLAC, libmp3lame, AAC,
libopus and MPEG-4 video, and the flac, mp3, mp4, webm and matroska muxers. Nothing here is a
performance: the tones only give the probe something to read.

| File | What it is | Used for |
|---|---|---|
| `tone.flac` | 220 Hz sine, FLAC | scenario 2.1 |
| `tone.mp3` | 220 Hz sine, MP3 (libmp3lame, 64 kbit/s) | scenario 2.1 |
| `tone.m4a` | 220 Hz sine, AAC in MP4 | scenario 2.1 |
| `tone.webm` | 220 Hz sine, Opus in WebM | scenario 2.1 |
| `video_audio.mp4` | grey 64x48 MPEG-4 video plus a 220 Hz AAC track | scenario 2.2 |
| `video_only.mp4` | the same video with no audio | `no_audio_track` (scenario 2.4) |
| `two_audio_tracks.mkv` | two FLAC tracks: 220 Hz (stream 0) and 330 Hz (stream 1, flagged `default`) | scenario 2.3 |
| `corrupt.m4a` | `tone.m4a` cut to its first 2 KiB (the `moov` index is at the end) | `undecodable_media` (scenario 2.4) |
| `not_audio.flac` | one line of text with an audio extension | `undecodable_media` |

## Commands

`make_fixtures.sh` runs exactly these (`-hide_banner -loglevel error -y` omitted here):

```sh
ffmpeg -f lavfi -i "sine=frequency=220:duration=2:sample_rate=44100" -c:a flac tone.flac
ffmpeg -f lavfi -i "sine=frequency=220:duration=2:sample_rate=44100" -c:a libmp3lame -b:a 64k tone.mp3
ffmpeg -f lavfi -i "sine=frequency=220:duration=2:sample_rate=44100" -c:a aac -b:a 64k tone.m4a
ffmpeg -f lavfi -i "sine=frequency=220:duration=2:sample_rate=44100" -c:a libopus -b:a 48k tone.webm

ffmpeg -f lavfi -i "color=c=gray:size=64x48:rate=5:duration=2" \
       -f lavfi -i "sine=frequency=220:duration=2:sample_rate=44100" \
       -c:v mpeg4 -c:a aac -b:a 64k -shortest video_audio.mp4
ffmpeg -f lavfi -i "color=c=gray:size=64x48:rate=5:duration=2" -c:v mpeg4 video_only.mp4

ffmpeg -f lavfi -i "sine=frequency=220:duration=2:sample_rate=44100" \
       -f lavfi -i "sine=frequency=330:duration=2:sample_rate=44100" \
       -map 0:a -map 1:a -c:a flac -disposition:a:0 0 -disposition:a:1 default \
       -metadata:s:a:0 title=first -metadata:s:a:1 title=second two_audio_tracks.mkv

head -c 2048 tone.m4a > corrupt.m4a
echo "this is not audio" > not_audio.flac
```

The takes the analysis tests need (`scale_g_major.m4a` and friends) are added with the
`hindsight run` walkthrough fixtures, not here.
