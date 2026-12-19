# 0020. The desktop app is GTK 4 with libadwaita, with widgets built in Rust code

- Status: Accepted
- Date: 2026-12-15
- Feature: 002-desktop-app

## Context
The desktop app must follow the GNOME Human Interface Guidelines (FR-028), adapt from a phone-like width to a full screen (FR-029), and work from the keyboard and with a screen reader (FR-030).
The engine is a Rust library called in the same process (ADR 0002), so the GUI should be Rust too.
Three views must also fit one toolkit: the score canvas, the report tables and the dialogs.

## Decision
The app uses GTK 4 and libadwaita through the gtk-rs bindings (`gtk4`, `libadwaita`, with `glib` and `gio` from the same release line).
The minimum versions are GTK 4.16 and libadwaita 1.6, which bring `AdwBreakpoint`, `AdwOverlaySplitView`, `AdwAlertDialog`, accent colours and `Accessible::announce`.

Widgets are built in code.
There are no `.ui` files, no Blueprint and no GResource bundle, so there is one way to write a string (`gettext`) and one extraction path for the translation template.

The layout uses the standard adaptive patterns.
An `AdwViewStack` holds the pages of a score, with a view switcher in the header when wide and a switcher bar when narrow.
A take opens as a pushed navigation page, whose side panel is an `AdwOverlaySplitView` that collapses over the notation below 720 sp ([0027](0027-take-page-is-one-view-with-a-side-panel.md)).
The app holds one loaded score at a time, so there is no score list ([0028](0028-an-engine-lives-exactly-as-long-as-its-score.md)).
The minimum width is 360 px, and only the score canvas scrolls horizontally.

The canvas takes its ink from the widget's foreground colour and its accent from `AdwStyleManager`, and redraws when the dark, high-contrast or accent property changes.

## Alternatives considered
- **Relm4**: a useful Elm-style layer, but it adds an architectural layer and a dependency that a handful of pages does not need.
- **iced, egui, Slint**: none follows the GNOME HIG or the system style and accent, so the HIG review would mean imitating libadwaita by hand.
- **Composite templates or Blueprint**: idiomatic, but they need `glib-compile-resources` (and for Blueprint a Python compiler) at build time, plus a second gettext extraction path for UI files.
- **A web view with a JavaScript renderer**: a second runtime and a bridge to the engine, against the in-process design (ADR 0013 records why the renderer is native).

## Consequences
- The app is a workspace member that needs the GTK 4 and libadwaita development packages, so the devcontainer and the CI setup install them.
- Builds on the image-based host run in a toolbox, and the sandbox check builds in the GNOME SDK.
- Libadwaita's own widgets give the system light, dark and high-contrast styles, the portal-aware file chooser and the standard dialogs without extra code.
- Without composite templates, widget code is longer than a UI file would be, and the layout is read in Rust.
