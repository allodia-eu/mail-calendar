#!/usr/bin/env bash
# Build and launch the GTK4/libadwaita client.
#
#   clients/linux/build-and-run.sh            # against the GNOME runtime the Flatpak ships on
#   clients/linux/build-and-run.sh --host     # against this distribution's GTK (faster loop)
#   clients/linux/build-and-run.sh --detach   # return once the window is up, app left running
#   clients/linux/build-and-run.sh --headless # the same, on a private compositor of our own
#   clients/linux/build-and-run.sh --release  # optimised, still a development core: for timing it
#
# The client runs in the foreground: the script holds the terminal until the app quits, and Ctrl+C
# stops it. `--detach` is for a caller that wants to drive the app rather than watch it. It waits
# for the client to say its window is on screen, prints READY, and returns with the app still
# running, and says how to stop it. The wait is a real barrier, so a
# launch that dies on the way up is reported as that rather than as a client that is up.
#
# `--headless` implies `--detach` and is **what to reach for when you mean to photograph or drive
# the client**. It puts the app on a private headless compositor instead of the desktop, which is
# the only way to capture the window rather than the whole screen: GNOME offers a script no
# per-window capture at all. `screenshot.sh linux` and `control.sh linux` find that session by
# themselves afterwards. It also keeps the run off the developer's screen, so a long flow does not
# fight them for focus. scripts/dev/linux_session.sh carries the reasoning.
#
# The default is the runtime, because that is what a user gets. The development baseline tracks the
# same GNOME generation, so the two are close; but they are separate builds on separate schedules
# and only the runtime's version is pinned, so it is the one worth validating against.
#
# `--host` is the fast inner loop: it reuses target/ and the incremental cache instead of the
# separate one an SDK build needs; and it is the right choice while iterating on logic that has
# nothing to do with the toolkit. Neither is a substitute for the other; each prints which it used.
#
# The Rust build script generates the typed localisation catalog into OUT_DIR, so the source tree
# remains free of generated files.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
source "$ROOT/scripts/dev/lib.sh"
source "$ROOT/scripts/dev/sdk.sh"
source "$ROOT/scripts/dev/linux_session.sh"

TARGET=sdk
DETACH=0
HEADLESS=0
PROFILE=debug
CARGO_PROFILE=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --host) TARGET=host; shift ;;
    --sdk) TARGET=sdk; shift ;;
    --detach) DETACH=1; shift ;;
    --headless) HEADLESS=1; DETACH=1; shift ;;
    --release) PROFILE=release; CARGO_PROFILE=(--release); shift ;;
    -h|--help) sed -n '2,31p' "$0"; exit 0 ;;
    *) die "unknown argument '$1' (--host|--sdk|--detach|--headless|--release)" ;;
  esac
done

require_cmd cargo

# The client compiles clients/composer/dist/editor.html straight into the binary with include_str!,
# and that bundle is committed rather than generated per build; so rebuild it from its TypeScript
# sources before cargo reads it.
bash "$ROOT/scripts/dev/composer-bundle.sh"

log="${XDG_DATA_HOME:-$HOME/.local/share}/mailcal/mailcal.log"
launch_log="$(dirname "$log")/mailcal-launch.log"

# How long `--detach` waits for the window. Generous on purpose: a cold start, the first after a
# build, or one on a machine that is busy compiling something else can take many seconds, and the
# cost of too short a wait is not a slow run but a healthy launch reported as a broken one.
READY_TIMEOUT=120

# Run the client in the background, wait for its window, and return with it still running.
#
# Its own streams go to a file rather than to the caller's. This script returns while the app is
# still writing, so a caller reading our output through a pipe would never see it close: the hang
# this whole flag exists to remove. GTK's warnings and criticals reach the diagnostic log on their
# own (crate::crash); what only lands here is a panic on the way up.
#
# ⚠️ The pid is the *wrapper* on the SDK path, because the client runs inside flatpak. It is a
# liveness hint and nothing more: killing it leaves the app running, which is why stopping the
# client is `pkill` here and `flatpak kill` in scripts/dev/test-linux-ui.sh, never this pid. The
# pattern is this checkout's binary, never the bare name, which matches every other checkout's
# client too, an acceptance run's included. On the headless compositor the client goes with it.
launch_detached() { # <binary> <command...>
  local binary="$1" offset pid outcome=0
  shift
  mkdir -p "$(dirname "$launch_log")"
  offset="$(log_size "$log")"
  "$@" >"$launch_log" 2>&1 &
  pid=$!
  wait_for_log_marker "$log" "$offset" "$LINUX_READY_LOG_MARKER" "$READY_TIMEOUT" "$pid" || outcome=$?
  case "$outcome" in
    0)
      if [[ "$HEADLESS" == 1 ]]; then
        info "READY on the private compositor.
     See it:   scripts/dev/control.sh linux agent dump
     Act:      scripts/dev/control.sh linux agent press text=<label>
     Picture:  scripts/dev/screenshot.sh linux
     Stop:     scripts/dev/control.sh linux stop"
      else
        info "READY: the window is on screen.
     See it:   scripts/dev/control.sh linux agent dump
     Stop:     scripts/dev/control.sh linux stop"
      fi
      ;;
    2) die "the client exited before its window appeared. What it printed: $launch_log" ;;
    *) die "no window after ${READY_TIMEOUT}s. The client is still running as pid $pid.
     What it printed: $launch_log
     What it logged:  $log" ;;
  esac
}

# Put the run on a private compositor, when asked. Called before the environment the client is
# launched with is assembled, because that is read from this shell: the session's socket has to be
# in `WAYLAND_DISPLAY` by then, and `DISPLAY` has to be gone, or GDK finds the developer's desktop
# through XWayland and the app opens there instead.
#
# The size is a desktop-shaped one rather than a store-shaped one; the showcase set states its own.
start_headless_session() {
  [[ "$HEADLESS" == 1 ]] || return 0
  export LINUX_SESSION_LOG="$(dirname "$launch_log")/mailcal-compositor.log"
  mkdir -p "$(dirname "$LINUX_SESSION_LOG")"
  linux_session_start "${MAILCAL_HEADLESS_SIZE:-1440x900}" "${MAILCAL_HEADLESS_SCALE:-1}"
  linux_session_publish
  export WAYLAND_DISPLAY="$LINUX_SESSION_DISPLAY"
  unset DISPLAY
  info "headless compositor up on $LINUX_SESSION_DISPLAY (pid $LINUX_SESSION_PID)"
}

# The Allodia sign-in, when this build was given the registration that turns it on -- derived from
# that registration rather than asked for separately, so the two halves cannot disagree
# (scripts/dev/lib.sh, BUILDING.md). It resolves to nothing in a build from source, and the
# Settings card is then absent. The Flatpak build deliberately stays on default features; that gap
# is recorded in the entitlement contract that ships beside the Allodia Licence.
# Each name is package-qualified because the build asks cargo for two packages, and a bare feature
# name is ambiguous across them.
# The test agent listens on this checkout's socket, so `control.sh linux agent` finds the app
# without being told where. A caller that names a socket of its own keeps it.
export MAILCAL_TEST_AGENT="${MAILCAL_TEST_AGENT:-$(linux_agent_socket)}"

FEATURES="mailcal-linux/dev-harness"
ALLODIA_FEATURE="$(core_cargo_features)"
if [[ -n "$ALLODIA_FEATURE" ]]; then
  FEATURES="$FEATURES,mailcal-linux/$ALLODIA_FEATURE"
fi

# A copy already holding the app's id would take this launch over (`linux_app_id_holder`). The
# script stops no copy of its own accord: it may be the developer's installed app.
holder="$(linux_app_id_holder)"
if [[ -n "$holder" ]]; then
  die "another copy of the app is running and would take this launch over:
       pid ${holder}
     Quit it and run this again (this checkout's own: scripts/dev/control.sh linux stop)."
fi

if [[ "$TARGET" == sdk ]]; then
  if ! sdk_available; then
    die "the GNOME $(sdk_runtime_version) runtime is not installed. Either install it once,
       $(sdk_install_hint)
    : or build against this distribution's GTK with --host, knowing that is not what ships."
  fi
  info "building inside the GNOME $(sdk_runtime_version) SDK: $(sdk_versions)"
  sdk_cargo build -p mailcal-linux -p mailcal-mcp-shim "${CARGO_PROFILE[@]}" --features "$FEATURES"
  info "Launching Allodia Mail & Calendar (GNOME $(sdk_runtime_version) runtime)"
  info "Logs: $log (rotates .1-.3, ~4 MB cap): read them: scripts/dev/logs.sh linux --dump"
  # The binary links the runtime's libraries, including a newer libc than the host's, so it starts
  # only inside the sandbox.
  start_headless_session
  # Every launch hook reaches the sandbox: a `MAILCAL_*` variable left behind here would be a hook
  # the client never saw, which reads exactly like a hook that does not work.
  exec_env=()
  mapfile -t agent_args < <(linux_agent_sandbox_args)
  exec_env+=("${agent_args[@]}")
  for name in $(compgen -e | grep '^MAILCAL_') \
    XDG_DATA_HOME XDG_CONFIG_HOME XDG_CACHE_HOME WAYLAND_DISPLAY DISPLAY; do
    [[ -n "${!name:-}" ]] && exec_env+=("--env=$name=${!name}")
  done
  if [[ "$DETACH" == 1 ]]; then
    launch_detached "$(sdk_target_dir)/$PROFILE/mailcal-linux" \
      sdk_exec "${exec_env[@]}" "$(sdk_target_dir)/$PROFILE/mailcal-linux"
    exit 0
  fi
  # A shell function, so no `exec`: the launcher waits on flatpak instead of replacing itself.
  sdk_exec "${exec_env[@]}" "$(sdk_target_dir)/$PROFILE/mailcal-linux"
  exit $?
fi

require_cmd pkg-config
# The crate's feature gates, which are the compile-time floor: what the code may call. They match
# the development baseline and the Flatpak's runtime, and move with this check and Cargo.toml.
pkg-config --atleast-version=4.22 gtk4 ||
  die "GTK 4.22 or newer is required (pkg-config package: gtk4)"
pkg-config --atleast-version=1.9 libadwaita-1 ||
  die "libadwaita 1.9 or newer is required (pkg-config package: libadwaita-1)"
pkg-config --atleast-version=2.52 webkitgtk-6.0 ||
  die "WebKitGTK 2.52 or newer is required (pkg-config package: webkitgtk-6.0)"

warn "building against this distribution's GTK $(pkg-config --modversion gtk4) / libadwaita $(pkg-config --modversion libadwaita-1),
     a different build from the GNOME $(sdk_runtime_version) runtime the Flatpak links, however close the versions read.
     Drop --host to run against the runtime."
info "Building the Linux client"
(cd "$ROOT" && cargo build -p mailcal-linux -p mailcal-mcp-shim "${CARGO_PROFILE[@]}" --features "$FEATURES")
info "Launching Allodia Mail & Calendar (distribution GTK)"
info "Logs: $log (rotates .1-.3, ~4 MB cap): read them: scripts/dev/logs.sh linux --dump"
start_headless_session
if [[ "$DETACH" == 1 ]]; then
  launch_detached "$ROOT/target/$PROFILE/mailcal-linux" "$ROOT/target/$PROFILE/mailcal-linux"
  exit 0
fi
exec "$ROOT/target/$PROFILE/mailcal-linux"
