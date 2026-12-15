# Data Model: Delivery

No data is stored. These are the things the pipeline names and checks.

## Release

- **tag**: `v<version>`, for example `v0.1.0`.
- **version**: the workspace version in `Cargo.toml`. Must equal the tag without `v`, the newest metainfo `<release>` version, and the version the About dialog shows.
- **notes**: the metainfo `<release>` description for that version, reused on the release page.
- **files**: for each machine type, one bundle and one checksum file.
- **state**: *draft* (checks running or failed, nothing attached) or *published* (all files attached). There is no half-attached state: files are attached in one job after every check passed.

## Bundle

- **name**: `hindsight-<version>-<arch>.flatpak`.
- **arch**: `x86_64` or `aarch64`.
- **application id**: `io.github.ykgmfq.Hindsight`, fixed.
- **runtime**: `org.gnome.Platform//50`, with the repository hint for Flathub.
- **contents**: the `hindsight-app` executable, the desktop entry, the metainfo, two icons, the licence texts and the third-party list. No FFmpeg, no CLI, no translations yet.
- **checksum**: SHA-256 of the file, in `hindsight-<version>-<arch>.flatpak.sha256`, in the `sha256sum` format.

## Permission set

The `[Context]` section that `flatpak info --show-permissions` prints for the installed app, committed as `packaging/flatpak/permissions.expected`:

```text
[Context]
shared=ipc;
sockets=fallback-x11;wayland;
devices=dri;
```

No filesystem entry, no network share, no bus talk or own-name entry.
A change to this file is a change to what the app may reach and needs review as such.

## App identity

Name, summary, description, icon, categories, licence, content rating, project links, screenshots and release notes, held in the desktop entry and the metainfo file.
The description states the silence rule, local-only operation and the file formats taken (audio and video files, MusicXML scores).

## Check result

Each check in the run reports pass or fail with the step name, so a failed release run says which step failed (spec, User Story 3 scenario 4): `version`, `metadata`, `build`, `decode`, `install`, `permissions`, `sandbox`, `start`.
