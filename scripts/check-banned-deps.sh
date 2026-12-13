#!/usr/bin/env bash
# Fail if the normal (shipped) dependency tree contains a networking or telemetry crate.
# Hindsight keeps all data on the user's machine (constitution Principle V, research R19), so the
# engine, the CLI and the later GUI must not link an HTTP client or server, an async runtime with
# networking, or a telemetry or crash-reporting crate.
#
# Only `cargo tree -e normal` is checked: dev-dependencies (tests) and build-dependencies are not
# shipped, so they are not counted.
#
# Usage: scripts/check-banned-deps.sh   (from anywhere; it changes to the repository root)
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

# The deny-list: one crate name per line. Add a name here to ban it.
BANNED="
# HTTP clients
reqwest
ureq
isahc
surf
curl
curl-sys
attohttpc
minreq
awc
hyper-tls
hyper-rustls
hyper-util
# HTTP servers and protocol stacks
hyper
h2
http-body
axum
actix-web
actix-http
actix-server
warp
rocket
tide
tiny_http
tonic
tungstenite
tokio-tungstenite
# Async runtimes and reactors with networking
tokio
async-std
smol
async-io
mio
socket2
# TLS stacks that only make sense with a network
native-tls
rustls
openssl-sys
# Telemetry and crash reporting
sentry
sentry-core
sentry-backtrace
sentry-panic
opentelemetry
opentelemetry-otlp
opentelemetry_sdk
tracing-opentelemetry
rollbar
bugsnag
posthog-rs
segment
metrics-exporter-prometheus
minidumper
crash-handler
breakpad-handler
"

if ! command -v cargo >/dev/null 2>&1; then
    echo "check-banned-deps: cargo not found" >&2
    exit 2
fi

# Crate names only, one per line, for every package in the normal dependency tree of the workspace.
deps="$(cargo tree -e normal --workspace --prefix none --format '{p}' --color never \
    | awk '{print $1}' | sort -u)"

if [ -z "$deps" ]; then
    echo "check-banned-deps: cargo tree printed nothing" >&2
    exit 2
fi

status=0
while IFS= read -r name; do
    # Skip blank lines and comments in the deny-list.
    name="${name%%#*}"
    name="$(echo "$name" | tr -d '[:space:]')"
    [ -z "$name" ] && continue
    if grep -Fxq -- "$name" <<<"$deps"; then
        echo "BANNED dependency in the normal dependency tree: $name" >&2
        echo "  path (inverted tree):" >&2
        cargo tree -e normal --workspace -i "$name" --color never 2>/dev/null | sed 's/^/    /' >&2 || true
        status=1
    fi
done <<<"$BANNED"

if [ "$status" -ne 0 ]; then
    echo "FAIL: banned networking or telemetry crates found (research R19)." >&2
    exit 1
fi
echo "OK: no banned networking or telemetry crates in the normal dependency tree ($(wc -l <<<"$deps") crates checked)."
