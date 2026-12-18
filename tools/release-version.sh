#!/bin/sh
# Usage: release-version.sh <tag>
# Fails unless the tag is v<workspace version> and the newest metainfo release has that version.
set -eu

cd "$(dirname "$0")/.."

[ $# -eq 1 ] || { echo "usage: $0 <tag>" >&2; exit 2; }
tag=$1
metainfo=packaging/flatpak/io.github.ykgmfq.Hindsight.metainfo.xml

version=$(awk '/^\[workspace\.package\]/ { in_section = 1; next }
               /^\[/ { in_section = 0 }
               in_section && $1 == "version" { gsub(/"/, "", $3); print $3; exit }' Cargo.toml)
[ -n "$version" ] || { echo "version: no [workspace.package] version in Cargo.toml" >&2; exit 1; }

newest=$(sed -n 's/.*<release [^>]*version="\([^"]*\)".*/\1/p' "$metainfo" | head -n 1)

if [ "$tag" != "v$version" ]; then
    echo "version: tag $tag does not match the workspace version v$version in Cargo.toml" >&2
    exit 1
fi
if [ "$newest" != "$version" ]; then
    echo "version: the newest release in $metainfo is '${newest:-none}', but the workspace version is $version" >&2
    exit 1
fi
echo "version: $tag"
