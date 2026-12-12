#!/usr/bin/env bash
# Run a command on a D-Bus session of its own, in a runtime directory of its own, and take both
# away again, with everything the bus started.
#
#   scripts/dev/with-private-bus.sh <command> [args...]
#
# A private bus gives a run its own GApplication name, so a copy of the app already running (the
# installed one included) neither takes the launch over nor is stopped by it. Every dev script that
# wants one comes here; `cargo xtask check-private-bus` refuses `dbus-run-session` anywhere else.
#
# ⚠️ **A private bus in the developer's own `XDG_RUNTIME_DIR` breaks the desktop.** The app's first
# portal call activates `xdg-desktop-portal` on the private bus, which starts an
# `xdg-document-portal`, and that unmounts whatever FUSE file system it finds at
# `$XDG_RUNTIME_DIR/doc` and mounts its own. From then on every Flatpak and snap on the desktop
# reads the document store of a process whose bus is gone: a file picked or dropped there resolves
# to a `/run/user/<uid>/doc/...` path that does not exist, and the app shows it as 0 bytes. An
# accessibility bus started on it takes over `$XDG_RUNTIME_DIR/at-spi/bus` the same way. So the
# run gets a runtime directory of its own, and the compositor's socket is named by its full path.
#
# ⚠️ **Stopping the command must not stop `dbus-run-session`.** Killed, it leaves its daemon and
# every service the daemon started running for good. This script reaps by the runtime directory
# instead, which every process the bus started inherits, so nothing outlives the run however it
# ended.
#
# lib.sh is deliberately not sourced: it exports the brand values, and a cargo run inside that sees
# them rebuilds everything above mailcal-l10n (see with-headless-session.sh).
if [[ ${BASH_VERSION%%.*} -lt 5 ]]; then
  echo "error: ${0##*/} needs bash 5 or newer, and got ${BASH_VERSION:-no bash at all}" >&2
  exit 1
fi
set -euo pipefail

die() { printf 'error: %s\n' "$*" >&2; exit 1; }
warn() { printf 'warning: %s\n' "$*" >&2; }

[[ $# -ge 1 ]] || die "usage: with-private-bus.sh <command> [args...]"
[[ "$(uname -s)" == "Linux" ]] || die "a private session bus needs a Linux host"
command -v dbus-run-session >/dev/null 2>&1 || die "'dbus-run-session' is required but not found in PATH"

outer_runtime="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
if [[ -n "${WAYLAND_DISPLAY:-}" && "$WAYLAND_DISPLAY" != /* ]]; then
  export WAYLAND_DISPLAY="$outer_runtime/$WAYLAND_DISPLAY"
fi

RUNTIME="$(mktemp -d "${TMPDIR:-/tmp}/mailcal-bus.XXXXXX")"
chmod 700 "$RUNTIME"
BUS_PID=""

# Every process still carrying this run's runtime directory: the daemon, what it activated, and
# the command itself if it is still there.
holders() {
  grep -lzxF "XDG_RUNTIME_DIR=$RUNTIME" /proc/[0-9]*/environ 2>/dev/null |
    sed -n 's|^/proc/\([0-9][0-9]*\)/environ$|\1|p' || true
}

reap() {
  local pids waited
  if [[ -n "$BUS_PID" ]]; then kill -TERM "$BUS_PID" 2>/dev/null || true; fi
  mapfile -t pids < <(holders)
  if [[ ${#pids[@]} -gt 0 ]]; then
    kill -TERM "${pids[@]}" 2>/dev/null || true
    for waited in {1..30}; do
      mapfile -t pids < <(holders)
      [[ ${#pids[@]} -eq 0 ]] && break
      [[ "$waited" -eq 30 ]] && kill -KILL "${pids[@]}" 2>/dev/null || true
      sleep 0.1
    done
  fi
  # The document portal mounts with auto_unmount, so its mount goes with it; a lazy unmount covers
  # one that outlived it all the same.
  if grep -qF " $RUNTIME/doc " /proc/self/mounts 2>/dev/null; then
    fusermount3 -u -z "$RUNTIME/doc" 2>/dev/null || fusermount -u -z "$RUNTIME/doc" 2>/dev/null || true
  fi
  rm -rf -- "$RUNTIME" 2>/dev/null || warn "could not remove the private runtime directory $RUNTIME"
}
trap reap EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# In the background and waited for, so an interrupt reaches the trap at once instead of after the
# command has finished.
XDG_RUNTIME_DIR="$RUNTIME" dbus-run-session -- "$@" &
BUS_PID=$!
status=0
wait "$BUS_PID" || status=$?
BUS_PID=""
exit "$status"
