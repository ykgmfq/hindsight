# Manual check: the Flatpak bundle of a release candidate

Run this on a machine with a real desktop session, once per release candidate, after `tools/check-bundle.sh` passed.
The file chooser portal cannot be driven in CI ([ADR 0025](../../../../docs/adr/0025-one-flatpak-manifest-for-release-and-sandbox-check.md)).

## 1. Install

- [ ] Install the bundle from the file: `flatpak install --user hindsight-<version>-<arch>.flatpak`. No other command was needed.
- [ ] Hindsight is in the application menu with its icon, and the window switcher shows the same name and icon.
- [ ] About shows the version of the release.
- [ ] GNOME Software, if available, shows the summary, description, licence and release notes.

## 2. Files through the file chooser

Fixtures: `crates/hindsight-core/tests/fixtures/scores/scale_g_major.musicxml` and, in `crates/hindsight-io/tests/fixtures/media/`, `tone.mp3`, `scale_g_major.m4a`, `video_audio.mp4`, `two_audio_tracks.mkv`.

- [ ] Open Score… opens the system file chooser, and the score imports.
- [ ] Add Takes… with the audio file, the video file and the multi-track file: each take is analysed and its report reads as in the app built from source.
- [ ] Nothing is shown or sounded while a take is playing or analysed.
- [ ] Record, Stop and save a few seconds of playing as in the HIG review (section 6): the recording says nothing about PipeWire not running, and the saved file becomes a take.
- [ ] `flatpak info --show-permissions io.github.ykgmfq.Hindsight` matches `packaging/flatpak/permissions.expected`: the only filesystem entry is `xdg-run/pipewire-0`.

## 3. Uninstall

- [ ] `flatpak uninstall --user io.github.ykgmfq.Hindsight` removes the menu entry, and the fixture files are unchanged.

## Results

| Date | Version | Machine type | Tester | Result |
|---|---|---|---|---|
| 2026-12-15 | 0.1.0 | x86_64 | maintainer | Section 1: menu entry, icon and window switcher confirmed on GNOME (search shows "Hindsight" with its icon; the running window shows it in the dock and overview). About shows 0.1.0. GNOME Software and sections 2 and 3 not done. |
| 2026-12-18 | 0.1.0 | x86_64 | maintainer (scripted, no desktop interaction) | Section 1: install from the file needed no other command; About version equals Cargo.toml (0.1.0, from `flatpak info`); desktop entry and both icons exported. Section 2: `flatpak info --show-permissions` lists no filesystem entry. Section 3: uninstall removed the desktop entry and icons; fixtures unchanged (git status clean). Not done: file chooser, take analysis, GNOME Software, menu and window switcher by eye. |
| 2026-12-18 | 0.1.0 | x86_64 | maintainer | Sections 1 to 3 done by hand on GNOME, including the file chooser with the fixture score and the audio, video and multi-track takes: all steps pass. |
| 2026-12-18 | 0.1.0 (GNOME 51 runtime) | x86_64 | maintainer | Sections 1 to 3 done by hand on the bundle built on GNOME 51: all steps pass. |
