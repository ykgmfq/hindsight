#!/bin/sh
# Usage: build-bundle.sh <arch> <version>
# Validates the metadata, builds the app in the SDK (the manifest sets run-tests, so the media decode tests run in the build) and writes
# hindsight-<version>-<arch>.flatpak and its .sha256 into the current directory.
# Each step prints its name, so a failed run says which one failed.
set -eu

[ $# -eq 2 ] || { echo "usage: $0 <arch> <version>" >&2; exit 2; }
arch=$1
version=$2

root=$(cd "$(dirname "$0")/.." && pwd)
id=io.github.ykgmfq.Hindsight
dir=$root/packaging/flatpak
bundle=hindsight-$version-$arch.flatpak

echo "== metadata"
appstreamcli validate --no-net --pedantic "$dir/$id.metainfo.xml"
desktop-file-validate "$dir/$id.desktop"
for icon in "$id.svg" "$id-symbolic.svg"; do
    [ -f "$dir/icons/$icon" ] || { echo "metadata: missing icon packaging/flatpak/icons/$icon" >&2; exit 1; }
done

echo "== build"
flatpak-builder --force-clean --arch="$arch" --repo=repo build-dir "$dir/$id.json"

echo "== bundle"
flatpak build-bundle --arch="$arch" \
    --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
    repo "$bundle" "$id"
sha256sum "$bundle" > "$bundle.sha256"
echo "$bundle"
