#!/bin/sh
# Usage: release-notes.sh <version>
# Prints the text of the release page: machine types, install command, checksum check and the notes of
# that version from the metainfo.
set -eu

cd "$(dirname "$0")/.."

[ $# -eq 1 ] || { echo "usage: $0 <version>" >&2; exit 2; }
version=$1
metainfo=packaging/flatpak/io.github.ykgmfq.Hindsight.metainfo.xml

notes=$(awk -v v="$version" '
    index($0, "<release version=\"" v "\"") { inside = 1; next }
    inside && /<\/release>/ { exit }
    inside {
        gsub(/^[ \t]+/, "")
        if ($0 ~ /^<\/?(description|ul)>$/) next
        if ($0 ~ /^<li>/) { sub(/^<li>/, "- "); sub(/<\/li>$/, ""); print; next }
        if ($0 ~ /^<p>/) { sub(/^<p>/, ""); sub(/<\/p>$/, ""); print; next }
        print
    }' "$metainfo")
[ -n "$notes" ] || { echo "no release notes for $version in $metainfo" >&2; exit 1; }

cat <<TEXT
Hindsight $version as a Flatpak bundle, one file per machine type: \`x86_64\` (Intel and AMD) and \`aarch64\` (ARM).

## Install

Download the bundle for your machine and install it:

\`\`\`sh
flatpak install --user hindsight-$version-<arch>.flatpak
\`\`\`

The first install fetches the GNOME runtime from Flathub, so it needs a network connection once. The installed app has no network access.

Hindsight needs a Wayland session, the default on current GNOME desktops. It has no X11 access.

## Check a score

The bundle includes the \`hindsight\` command-line tool. In the folder of the score, run:

\`\`\`sh
flatpak run --filesystem="\$PWD":ro --command=hindsight io.github.ykgmfq.Hindsight verify score.mxl --pretty
\`\`\`

It analyses nothing. If the file cannot be read or its measures do not add up, it says what is wrong and exits with an error.

## Check the download

Download the matching \`.sha256\` file into the same folder and run:

\`\`\`sh
sha256sum -c hindsight-$version-<arch>.flatpak.sha256
\`\`\`

## What is new

$notes
TEXT
