# 0024. UI tests run against a private headless Wayland compositor

- Status: Accepted
- Date: 2026-12-15
- Feature: 002-desktop-app

## Context
The app's behaviour that matters most is in real widgets: the provenance dialog, the take queue, the ear-training gate, keyboard-only reachability and the quit dialog.
These tests must run in CI and on a developer machine without touching the developer's desktop.
The app opens no network listener (FR-025), and a test setup should not need an exception to that.

## Decision
Logic that needs no display (plain-word states, error sentences, the gate, quit counts, mark computation) sits in a GTK-free `present` module and is tested with plain `cargo test`.

The widget tests are one `harness = false` test binary that runs on the GTK main thread.
It starts a private session bus and a headless `mutter` (`mutter --headless --wayland --virtual-monitor`) in a temporary runtime directory, then re-runs itself as a child against them, because the environment of a running process cannot be changed safely.

Checks that need a person stay manual: the HIG review, Orca reading the Notes table, and the note-deviation usability test.

## Alternatives considered
- **GTK's Broadway backend**: it opens a TCP listener, which the local-only design rules out.
- **The developer's own compositor**: tests would open windows on the desktop and depend on its settings.
- **Testing only the pure logic**: it would leave wiring, focus order and dialogs untested.

## Consequences
- CI and the devcontainer need `mutter` and a D-Bus daemon in addition to the GTK and libadwaita development packages.
- Tests drive real widgets, but a `GtkFileDialog` cannot be driven, so the file-choosing actions are tested from the paths they hand over.
- Every `AdwAlertDialog` logs a `Gtk-WARNING` about label measuring in this compositor; check it on a real compositor.
