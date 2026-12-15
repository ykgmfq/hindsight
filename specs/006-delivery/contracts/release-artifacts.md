# Contract: Release Artifacts

What a player, a packager or a script may rely on for every release.

## Files on the release page

For each release `v<version>`, and for each of `x86_64` and `aarch64`:

| File | Meaning |
|---|---|
| `hindsight-<version>-<arch>.flatpak` | The Flatpak bundle. |
| `hindsight-<version>-<arch>.flatpak.sha256` | One line, `sha256sum` format, checked with `sha256sum -c`. |

The release page text states the covered machine types, the install command (`flatpak install --user hindsight-<version>-<arch>.flatpak`), that the first install fetches the GNOME runtime from Flathub, and the release notes.
No other file is attached.
There is no command-line tool, no source archive beyond what the hosting adds on its own, and no signature.

## What the installed app provides

- Application id `io.github.ykgmfq.Hindsight`, launched by `flatpak run io.github.ykgmfq.Hindsight` or from the application menu.
- A desktop entry named "Hindsight" in the Music category, and a full-colour and a symbolic icon under the application id.
- Metainfo that passes `appstreamcli validate --no-net` with no error and no warning.
- Licence texts and a third-party list under `/app/share/licenses/io.github.ykgmfq.Hindsight/`.
- The permissions in [permission set](../data-model.md#permission-set), and no others.

## Rules the release run enforces

1. The tag is `v<workspace version>`, and the newest metainfo release has the same version.
2. Both machine types are built from that tag.
3. Every check of the [check result](../data-model.md#check-result) list passes for both, or nothing is attached.
4. The bundle's permissions equal `permissions.expected`.
5. File names and checksums follow the table above.

## Not promised

Update through a remote, Flathub, signing, reproducible bit-identical bundles, other machine types, other runtimes.
