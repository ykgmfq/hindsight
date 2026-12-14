#!/usr/bin/env bash
# Regenerates the small committed media fixtures for the take tests.
# Needs an `ffmpeg` with FLAC, MP3 (libmp3lame), AAC, Opus (libopus), MPEG-4 video and the
# flac/mp3/mp4/webm/matroska muxers.
set -euo pipefail
cd "$(dirname "$0")"

FF=(ffmpeg -hide_banner -loglevel error -y)
TONE_A="sine=frequency=220:duration=2:sample_rate=44100"   # A3
TONE_B="sine=frequency=330:duration=2:sample_rate=44100"   # E4
VIDEO="color=c=gray:size=64x48:rate=5:duration=2"

# Audio-only files, one per container/codec the tests must accept.
"${FF[@]}" -f lavfi -i "$TONE_A" -c:a flac tone.flac
"${FF[@]}" -f lavfi -i "$TONE_A" -c:a libmp3lame -b:a 64k tone.mp3
"${FF[@]}" -f lavfi -i "$TONE_A" -c:a aac -b:a 64k tone.m4a
"${FF[@]}" -f lavfi -i "$TONE_A" -c:a libopus -b:a 48k tone.webm

# MP4 with video and audio, and MP4 with video only.
"${FF[@]}" -f lavfi -i "$VIDEO" -f lavfi -i "$TONE_A" -c:v mpeg4 -c:a aac -b:a 64k -shortest video_audio.mp4
"${FF[@]}" -f lavfi -i "$VIDEO" -c:v mpeg4 video_only.mp4

# MKV with two audio tracks, the second flagged default.
"${FF[@]}" -f lavfi -i "$TONE_A" -f lavfi -i "$TONE_B" \
  -map 0:a -map 1:a -c:a flac \
  -disposition:a:0 0 -disposition:a:1 default \
  -metadata:s:a:0 title="first" -metadata:s:a:1 title="second" \
  two_audio_tracks.mkv

# A corrupt file: real media truncated to 2 KiB. ffmpeg writes the MP4 `moov` index at the end,
# so the cut file has no index and cannot be opened.
head -c 2048 tone.m4a > corrupt.m4a

# Plain text with an audio extension.
echo "this is not audio" > not_audio.flac

# The walkthrough takes: a clean take of scale_g_major.musicxml, and one with a restart
# in bar 9. The raw mono f32le sources at the seam rate (22 050 Hz) are synthesised by an
# ignored test of the engine, which writes them into $HINDSIGHT_FIXTURE_OUT (they are not
# committed; the transcoded files are):
#   HINDSIGHT_FIXTURE_OUT=/some/dir cargo test -p hindsight-core --test gen_media_sources -- --ignored
# Without that variable this step is skipped, so the rest of the script still works.
if [ -n "${HINDSIGHT_FIXTURE_OUT:-}" ]; then
  RAW=(-f f32le -ar 22050 -ac 1)
  "${FF[@]}" "${RAW[@]}" -i "$HINDSIGHT_FIXTURE_OUT/scale_g_major.f32" -c:a aac -b:a 32k scale_g_major.m4a
  "${FF[@]}" "${RAW[@]}" -i "$HINDSIGHT_FIXTURE_OUT/scale_g_major_restart.f32" -c:a libopus -b:a 24k scale_g_major_restart.webm
fi

# A file whose sample rate changes in the middle (../seam/rate_change.mp3): 220 Hz at 44.1 kHz,
# then 330 Hz at 24 kHz, as two MP3 streams glued together. It lives outside this directory
# (see the README).
"${FF[@]}" -f lavfi -i "sine=frequency=220:duration=1:sample_rate=44100" -c:a libmp3lame -b:a 64k -write_xing 0 -id3v2_version 0 part_a.mp3
"${FF[@]}" -f lavfi -i "sine=frequency=330:duration=1:sample_rate=24000" -c:a libmp3lame -b:a 32k -write_xing 0 -id3v2_version 0 part_b.mp3
mkdir -p ../seam
cat part_a.mp3 part_b.mp3 > ../seam/rate_change.mp3
rm part_a.mp3 part_b.mp3

ls -l
