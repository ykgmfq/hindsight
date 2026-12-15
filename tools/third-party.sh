#!/bin/sh
# Prints crate, version and licence of every package in Cargo.lock, one tab-separated line each, sorted.
# Fails when a package declares no licence, so the shipped list is never silently incomplete.
set -eu

cd "$(dirname "$0")/.."

cargo metadata --locked --format-version 1 \
    | jq -r '.packages[] | [.name, .version, (.license // "")] | @tsv' \
    | LC_ALL=C sort \
    | awk -F '\t' '
        $3 == "" { print "no licence declared: " $1 " " $2 > "/dev/stderr"; bad = 1 }
        { print }
        END { exit bad }'
