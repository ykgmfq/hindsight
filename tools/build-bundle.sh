#!/bin/sh
# Usage: build-bundle.sh <arch> <version>
# Builds the app in the SDK and writes hindsight-<version>-<arch>.flatpak and its .sha256 into the current directory.
# The checks (metadata, desktop entry, media decode and Opus encode) are Meson tests in meson.build, which the manifest runs after the build (run-tests).
# Each step prints its name, so a failed run says which one failed.
set -eu

[ $# -eq 2 ] || { echo "usage: $0 <arch> <version>" >&2; exit 2; }
arch=$1
version=$2

root=$(cd "$(dirname "$0")/.." && pwd)
id=io.github.ykgmfq.Hindsight
dir=$root/packaging/flatpak
bundle=hindsight-$version-$arch.flatpak

echo "== build"
flatpak-builder --force-clean --arch="$arch" --repo=repo build-dir "$dir/$id.json"

echo "== bundle"
flatpak build-bundle --arch="$arch" \
    --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
    repo "$bundle" "$id"
sha256sum "$bundle" > "$bundle.sha256"
echo "$bundle"
