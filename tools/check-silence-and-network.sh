#!/bin/sh
# usage: tools/check-silence-and-network.sh [--self-test] [path to the built ui test binary]
#
# Research R16 layer 3 (SC-001, SC-007). Runs the scripted `silence::` UI test (quickstart
# scenarios 1, 9, 14) under `strace -f` and fails on an AF_INET, AF_INET6, AF_PACKET or other
# non-local socket (AF_NETLINK included), an open of /dev/snd/*, /dev/video* or the like, and a
# connect to a PipeWire or PulseAudio socket. Only AF_UNIX (the private bus and Wayland socket)
# is allowed. The one AF_NETLINK socket in a run (a udev monitor) belongs to mutter, outside the
# judged tree, so no netlink allowlist is needed.
#
# The harness starts a private dbus-daemon and mutter, then re-runs itself with
# HINDSIGHT_UI_TESTS_CHILD=1 as the process that holds the tests. strace traces everything
# (-ff, one file per task), and only the tasks reachable by clone/fork from the process whose
# execve carries that variable are judged, so the compositor's own startup cannot pollute the
# result.
#
# The self-test runs first on every run: it must see violations in tiny commands, must not see
# them outside the traced tree, and must accept the allowed calls. Exit status: 0 clean, 1 a
# violation or a failed session, 2 the checker itself is blind or broken.

set -eu

MARKER=HINDSIGHT_UI_TESTS_CHILD=1
TEST=silence::open_score_add_take_read_report
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT INT TERM

trace() { # trace DIR command...
    dir=$1
    shift
    mkdir -p "$dir"
    strace -f -ff -qq -s 512 -e abbrev=!execve \
        -e trace=socket,socketpair,connect,openat,open,openat2,execve,clone,clone3,fork,vfork \
        -o "$dir/t" "$@"
}

# The traced tasks that descend from the test process, as file names.
tree() {
    roots=$(grep -l "^execve(.*\"$MARKER\"" "$1"/t.* 2>/dev/null || true)
    [ -n "$roots" ] || return 2
    set=$roots
    while :; do
        new=$set
        for f in $set; do
            for pid in $(grep -E '^(clone3?|v?fork)\(' "$f" | sed -n 's/.*) = \([0-9][0-9]*\)$/\1/p'); do
                [ -f "$1/t.$pid" ] && new="$new $1/t.$pid"
            done
        done
        new=$(printf '%s\n' $new | sort -u)
        [ "$new" = "$(printf '%s\n' $set | sort -u)" ] && break
        set=$new
    done
    printf '%s\n' $set
}

# Prints each offending line; status 2 when there is no test process to judge.
violations() {
    files=$(tree "$1") || return 2
    # shellcheck disable=SC2086
    awk '
        /^(socket|socketpair)\(AF_/ {
            d = $0; sub(/^[a-z]+\(/, "", d); sub(/[,)].*/, "", d)
            if (d == "AF_UNIX" || d == "AF_LOCAL") next
            print FILENAME ": " $0
        }
        /^connect\(.*sa_family=AF_(INET6?|PACKET)/ { print FILENAME ": " $0 }
        /^connect\(.*sun_path=@?"[^"]*(pipewire|pulse)/ { print FILENAME ": " $0 }
        /^(open|openat|openat2)\(.*"\/dev\/(snd\/|video|dsp|media)/ { print FILENAME ": " $0 }
    ' $files
}

# Counts the connects of the test process to the private Wayland socket.
wayland_connects() {
    # shellcheck disable=SC2046
    cat $(tree "$1") | grep -c '^connect(.*sun_path="[^"]*/hindsight-ui"' || true
}

expect() { # expect NAME DIR clean|dirty [PATTERN]
    out=$(violations "$2") && status=0 || status=$?
    case $3:$status in
    clean:0) [ -z "$out" ] && return 0 ;;
    dirty:0) [ -n "$out" ] && printf '%s\n' "$out" | grep -q "${4:-.}" && return 0 ;;
    esac
    echo "self-test FAILED: $1 (status $status)" >&2
    printf '%s\n' "$out" >&2
    exit 2
}

self_test() {
    command -v strace >/dev/null || { echo "strace is not installed" >&2; exit 2; }
    command -v bash >/dev/null || { echo "the self-test needs bash (its /dev/tcp)" >&2; exit 2; }

    trace "$WORK/st-inet" env "$MARKER" bash -c 'exec 3<>/dev/tcp/127.0.0.1/9' 2>/dev/null || true
    expect "an AF_INET socket is caught" "$WORK/st-inet" dirty 'socket(AF_INET,'

    # cat is a child of the traced process, so this also covers the walk down the tree.
    trace "$WORK/st-dev" env "$MARKER" bash -c 'cat /dev/video0 /dev/snd/timer; true' 2>/dev/null || true
    expect "opens of /dev/video0 are caught in a child" "$WORK/st-dev" dirty '/dev/video0'
    expect "opens of /dev/snd/ are caught in a child" "$WORK/st-dev" dirty '/dev/snd/timer'

    trace "$WORK/st-out" sh -c 'bash -c "exec 3<>/dev/tcp/127.0.0.1/9" 2>/dev/null; env '"$MARKER"' true' || true
    expect "a socket outside the test process tree is ignored" "$WORK/st-out" clean

    mkdir "$WORK/st-syn"
    cat >"$WORK/st-syn/t.100" <<EOF
execve("/x/ui", ["ui"], ["A=1", "$MARKER"]) = 0
socket(AF_UNIX, SOCK_STREAM|SOCK_CLOEXEC, 0) = 5
socketpair(AF_UNIX, SOCK_STREAM|SOCK_CLOEXEC, 0, [6, 7]) = 0
connect(5, {sa_family=AF_UNIX, sun_path="/run/u/hindsight-ui"}, 20) = 0
connect(5, {sa_family=AF_UNIX, sun_path="/run/u/bus"}, 20) = 0
openat(AT_FDCWD, "/dev/dri/renderD128", O_RDWR) = -1 ENOENT
EOF
    expect "AF_UNIX and DRI are allowed" "$WORK/st-syn" clean
    cat >>"$WORK/st-syn/t.100" <<EOF
connect(9, {sa_family=AF_UNIX, sun_path="/run/user/1000/pipewire-0"}, 27) = -1 ENOENT
connect(9, {sa_family=AF_UNIX, sun_path="/run/user/1000/pulse/native"}, 29) = -1 ENOENT
connect(9, {sa_family=AF_UNIX, sun_path=@"/tmp/pulse-x"}, 14) = -1 ENOENT
connect(9, {sa_family=AF_INET, sin_port=htons(53), sin_addr=inet_addr("1.1.1.1")}, 16) = 0
socket(AF_PACKET, SOCK_RAW, 768) = 10
socket(AF_NETLINK, SOCK_RAW|SOCK_CLOEXEC, NETLINK_ROUTE) = 11
EOF
    n=$(violations "$WORK/st-syn" | wc -l)
    [ "$n" -eq 6 ] || { echo "self-test FAILED: expected 6 synthetic violations, got $n" >&2; exit 2; }
    echo "self-test ok: the check fails on sockets, devices and audio sockets and ignores the rest"
}

session() {
    exe=${1:-}
    if [ -z "$exe" ]; then
        exe=$(cargo test -p hindsight-app --test ui --no-run --message-format=json |
            sed -n 's/.*"executable":"\([^"]*\)".*/\1/p' | tail -1)
    fi
    [ -x "$exe" ] || { echo "no ui test binary: $exe" >&2; exit 2; }

    echo "tracing $exe $TEST"
    status=0
    trace "$WORK/run" "$exe" silence >"$WORK/run.out" 2>&1 || status=$?
    cat "$WORK/run.out"
    if [ "$status" -ne 0 ] || ! grep -q "test $TEST ... ok" "$WORK/run.out"; then
        echo "FAIL: the scripted session did not pass (status $status)" >&2
        exit 1
    fi

    out=$(violations "$WORK/run") && vstatus=0 || vstatus=$?
    [ "$vstatus" -eq 0 ] || { echo "FAIL: the test process was not found in the trace" >&2; exit 2; }
    if [ "$(wayland_connects "$WORK/run")" -lt 1 ]; then
        echo "FAIL: the traced process never reached the compositor, so the trace is empty" >&2
        exit 2
    fi
    if [ -n "$out" ]; then
        echo "FAIL: network, capture or audio activity in the scripted session:" >&2
        printf '%s\n' "$out" >&2
        exit 1
    fi
    echo "ok: no network socket, capture device or audio server in the scripted session"
}

if [ "${1:-}" = --self-test ]; then
    self_test
    exit 0
fi
self_test
session "$@"
