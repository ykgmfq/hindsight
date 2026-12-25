# 0037. OMR origin and review status live in the MusicXML

- Status: Accepted
- Date: 2026-12-25
- Feature: 002-desktop-app

## Context
A converted score carried its OMR tool and review status in a second file, `<name>.omr.json`.
The sandbox hands the app only the file the player chose, so that file had to be picked separately, and it could be lost or parted from its score.

## Decision
The score carries them itself, as `omr-tool`, `omr-tool-version` and `reviewed-by` (`none`, `agent` or `human`) under `<identification><miscellaneous>`, MusicXML's place for custom data.
`<encoding><software>` is not used: it is free text that OMR tools fill in themselves.

## Consequences
- Choosing a score is enough to open it.
- Whoever reviews a score edits the MusicXML, unzipping and zipping an `.mxl`.
- Hindsight only reads the file, so a proofread marked in the app lasts as long as the loaded score.
