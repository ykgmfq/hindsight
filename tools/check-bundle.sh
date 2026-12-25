#!/bin/sh
# Usage: check-bundle.sh <app id>
# Checks the installed app (user installation, honouring FLATPAK_USER_DIR) in four steps that stop at the first failure:
#   permissions  the permission set equals packaging/flatpak/permissions.expected
#   sandbox      only the loopback interface exists, and the host home is not visible
#   cli          the command-line tool verifies a score from a folder granted for that run
#   start        under a private session bus and headless mutter the app owns its bus name and quits on app.quit
# Everything runs in a private runtime directory, session bus and compositor, so the check never touches the
# desktop session it runs in (a bus started with the real XDG_RUNTIME_DIR would remount the real document portal).
# Needs flatpak, dbus-daemon, mutter and gdbus.
set -eu

[ $# -eq 1 ] || { echo "usage: $0 <app id>" >&2; exit 2; }
id=$1
root=$(cd "$(dirname "$0")/.." && pwd)
expected=$root/packaging/flatpak/permissions.expected
timeout=20

fail() {
    echo "FAIL $1: $2" >&2
    exit 1
}

dir=$(mktemp -d)
chmod 700 "$dir"
pids=
cleanup() {
    # shellcheck disable=SC2086
    [ -z "$pids" ] || kill $pids 2>/dev/null || true
    # The private document portal mounts a FUSE file system here; never delete through it.
    fusermount3 -u -z "$dir/doc" 2>/dev/null || true
    sleep 0.5
    if mountpoint -q "$dir/doc" 2>/dev/null; then
        echo "left $dir in place: the document portal is still mounted" >&2
    else
        rm -rf --one-file-system "$dir"
    fi
}
trap cleanup EXIT
display=hindsight-check
export XDG_RUNTIME_DIR=$dir
export DBUS_SESSION_BUS_ADDRESS=unix:path=$dir/bus
unset WAYLAND_DISPLAY DISPLAY

dbus-daemon --session --nofork --address="$DBUS_SESSION_BUS_ADDRESS" >"$dir/bus.log" 2>&1 &
pids="$!"
mutter --headless --wayland --no-x11 --wayland-display="$display" --virtual-monitor 1280x800 \
    >/dev/null 2>&1 <&- &
pids="$pids $!"
tries=0
until [ -S "$dir/bus" ] && [ -S "$dir/$display" ]; do
    tries=$((tries + 1))
    [ "$tries" -lt $((timeout * 5)) ] || fail start "the private bus and compositor did not come up within ${timeout}s"
    sleep 0.2
done

echo "== permissions"
actual=$(flatpak info --user --show-permissions "$id" | sed '/^$/d')
[ "$actual" = "$(sed '/^$/d' "$expected")" ] || {
    echo "$actual" | diff -u "$expected" - >&2 || true
    flatpak --version >&2
    flatpak info --user --show-metadata "$id" >&2 || true
    fail permissions "differs from packaging/flatpak/permissions.expected"
}

echo "== sandbox"
interfaces=$(flatpak run --user --command=sh "$id" -c "sed -n 's/^ *\\([^:]*\\):.*/\\1/p' /proc/net/dev")
[ "$interfaces" = lo ] || fail sandbox "network interfaces other than lo: $(echo "$interfaces" | tr '\n' ' ')"
marker=$HOME/.hindsight-check-$$
touch "$marker"
visible=$(flatpak run --user --env=MARKER="$marker" --command=sh "$id" -c 'test -e "$MARKER" && echo yes || echo no')
rm -f "$marker"
[ "$visible" = no ] || fail sandbox "a file in the host home is visible inside the sandbox"

echo "== cli"
scores=$root/crates/hindsight-core/tests/fixtures/scores
out=$(flatpak run --user --filesystem="$scores":ro --command=hindsight "$id" verify "$scores/omr_piece.mxl") ||
    fail cli "hindsight verify failed: $out"
case $out in
    *'"omr_tool":"Audiveris"'*) ;;
    *) fail cli "hindsight verify did not report the OMR tool: $out" ;;
esac

echo "== start"
WAYLAND_DISPLAY=$display flatpak run --user "$id" >"$dir/app.log" 2>&1 &
app=$!
pids="$pids $app"

owns() {
    out=$(gdbus call --session --dest org.freedesktop.DBus \
        --object-path /org/freedesktop/DBus --method org.freedesktop.DBus.NameHasOwner "$id" 2>/dev/null) || return 1
    [ "$out" = "(true,)" ]
}
tries=0
until owns; do
    kill -0 "$app" 2>/dev/null || { cat "$dir/app.log" >&2; fail start "the app exited before it owned $id"; }
    tries=$((tries + 1))
    [ "$tries" -lt $((timeout * 5)) ] || { cat "$dir/app.log" >&2; fail start "the app did not own $id within ${timeout}s"; }
    sleep 0.2
done

path=/$(echo "$id" | tr . /)
gdbus call --session --dest "$id" --object-path "$path" \
    --method org.gtk.Actions.Activate quit '[]' '{}' >/dev/null

tries=0
while kill -0 "$app" 2>/dev/null; do
    tries=$((tries + 1))
    [ "$tries" -lt $((timeout * 5)) ] || fail start "the app did not quit within ${timeout}s"
    sleep 0.2
done
status=0
wait "$app" || status=$?
pids=$(echo "$pids" | sed "s/ $app\$//;s/ $app / /")
[ "$status" -eq 0 ] || { cat "$dir/app.log" >&2; fail start "the app exited with status $status"; }

echo "ok"
