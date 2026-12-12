#!/usr/bin/env bash
# A private headless Wayland session for the Linux client: start it, photograph it, type into it,
# take it away again. Sourced by screenshot.sh, control.sh, showcase.sh, test-linux-ui.sh and
# clients/linux/build-and-run.sh; not run directly.
#
# **Why a compositor of our own, rather than the developer's desktop.** GNOME's compositor offers
# a Wayland client no way to read pixels: `wayland-info` on a GNOME session lists no capture
# protocol at all, neither `zwlr_screencopy_manager_v1` nor `ext_image_copy_capture_v1`, and that
# is a decision rather than a version, so no newer grim reaches it. The D-Bus doors are shut too:
# `org.gnome.Shell.Screenshot.Screenshot`, `.ScreenshotWindow` and
# `org.gnome.Shell.Introspect.GetWindows` all answer `AccessDenied`. What is left there is the
# desktop portal, which hands back the **whole screen** and nothing smaller.
#
# sway on its headless backend has all of it: it tiles one client full-bleed with no border, so
# its output *is* the window, `grim` reads that over `wlr-screencopy` with no portal permission
# and no focus, and `swaymsg -t get_tree` states the geometry GNOME will not. The app runs on the
# Wayland backend with the GL renderer, which is what ships.
#
# ⚠️ **grim reads the output, so it sees popovers.** A menu, an autosuggest list, a dropdown and a
# tooltip are each a surface of their own, which is why a *window* capture misses them; an output
# capture does not. A popover missing from a capture taken here is a real finding about the app.

if [[ ${BASH_VERSION%%.*} -lt 5 ]]; then
  echo "error: ${0##*/} needs bash 5 or newer, and got ${BASH_VERSION:-no bash at all}" >&2
  exit 1
fi

# A session another invocation can find, addressed by a marker: `build-and-run.sh --headless`
# starts it and exits, and the `screenshot.sh` and `control.sh` calls after it have no other way to
# know it is there. It carries the compositor's pid, so a marker left behind by a run that was
# killed is detectably stale rather than quietly wrong.
#
# One per checkout, because those calls come from a checkout and mean its client: two worktrees can
# each keep a session up, and neither drives the other's app. Resolved when it is used rather than
# when this file is sourced, so a run that gives itself a private `XDG_RUNTIME_DIR` afterwards keeps
# its marker there. Only `linux_session_publish` writes one: a run that drives its own session
# (the acceptance suite, the showcase, the widget tests) has its variables already and publishes
# nothing, so it can neither replace a developer's session nor take its marker away on exit.
linux_session_marker() {
  local checkout
  checkout="$(printf '%s' "${REPO_ROOT:-$PWD}" | cksum | cut -d' ' -f1)"
  printf '%s\n' "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/mailcal-linux-session-$checkout"
}

# The socket this checkout's app answers its test agent on (`clients/linux/src/agent.rs`), one per
# checkout for the reason the marker above is. It lives in a directory of its own under the runtime
# directory, short enough for a socket path, and the one directory the SDK sandbox is given
# (`linux_agent_sandbox_args`), so a client inside the sandbox and a script outside it meet there.
linux_agent_socket() {
  local checkout
  checkout="$(printf '%s' "${REPO_ROOT:-$PWD}" | cksum | cut -d' ' -f1)"
  printf '%s\n' "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/mailcal-agent/$checkout.sock"
}

# The process holding the app's id on the session bus, as "<pid> <command line>", or nothing.
# The client is single-instance (`clients/linux/src/main.rs`, no `NON_UNIQUE`), so a launch while
# any copy holds the id, the installed app included, is handed to that copy and never opens a
# window of its own. Prints nothing without `gdbus`.
linux_app_id_holder() {
  local answer pid
  command -v gdbus >/dev/null 2>&1 || return 0
  answer="$(gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus \
    --method org.freedesktop.DBus.GetConnectionUnixProcessID "$MAILCAL_APP_ID" 2>/dev/null)" ||
    return 0
  pid="$(sed -n 's/.*uint32 \([0-9][0-9]*\).*/\1/p' <<<"$answer")"
  [[ -n "$pid" ]] || return 0
  printf '%s %s\n' "$pid" "$(ps -o args= -p "$pid" 2>/dev/null)"
}

# The flatpak arguments that let a sandboxed client listen where `linux_agent_socket` says.
linux_agent_sandbox_args() {
  printf '%s\n' "--filesystem=xdg-run/mailcal-agent:create"
}

# The Wayland socket the compositor at <pid> listens on. The compositor names its own socket
# (`wl_display_add_socket_auto`): the developer's session already owns wayland-0, a stale
# compositor from an interrupted run can own more, and a stopped one's name is handed out again.
#
# ⚠️ **Never take "a socket that was not there before".** Another compositor started at the same
# moment (a second gate, `test-linux-ui.sh`, a screenshot run) creates one too, and which of the
# two a glob lists first is not which is ours. The command then connects to the other's socket and
# is refused once that compositor stops, while its own is still running: one GTK test failing with
# "Connection refused". So the socket is the one the compositor itself holds open: its descriptors'
# socket inodes, matched against the bound `wayland-N` paths in `/proc/net/unix`.
linux_session_new_socket() { # <compositor pid>
  local waited=0 fd child line inodes inode path
  while [[ "$waited" -lt 40 ]]; do
    kill -0 "$1" 2>/dev/null || return 1
    inodes=" "
    # The pid itself and its direct children: the shell that started it may still stand between.
    for fd in /proc/"$1"/fd/* $(for child in $(pgrep -P "$1" || true); do printf '/proc/%s/fd/* ' "$child"; done); do
      line="$(readlink "$fd" 2>/dev/null || true)"
      [[ "$line" == "socket:["*"]" ]] || continue
      line="${line#socket:[}"
      inodes+="${line%]} "
    done
    while read -r _ _ _ _ _ _ inode path; do
      [[ "$path" == */wayland-[0-9]* && "$path" != *.lock ]] || continue
      case "$inodes" in *" $inode "*) printf '%s\n' "${path##*/}"; return 0 ;; esac
    done </proc/net/unix
    sleep 0.5
    waited=$((waited + 1))
  done
  return 1
}

linux_session_requirements() {
  require_cmd sway
  require_cmd swaymsg
  require_cmd grim
}

# Wait until the compositor at <pid> has read its config and is running, which it says by answering
# on its IPC socket <swaysock>. Returns non-zero when it exits first or never answers.
#
# ⚠️ **sway opens its Wayland socket before it reads its config**, so the socket appearing says
# nothing about the config. Take the file away then and sway exits with "Unable to open … for
# reading", leaving the command it was started for with no display: a race a fast machine wins and
# a loaded runner loses. It answers IPC only once its event loop runs, which is after the config.
linux_session_wait_ready() { # <pid> <swaysock>
  local waited=0
  while [[ "$waited" -lt 80 ]]; do
    kill -0 "$1" 2>/dev/null || return 1
    timeout 5 swaymsg -s "$2" -t get_version >/dev/null 2>&1 && return 0
    sleep 0.25
    waited=$((waited + 1))
  done
  return 1
}

# Start an empty compositor. The caller launches the client against it afterwards:
#
#   linux_session_start <width>x<height> <scale>
#   WAYLAND_DISPLAY="$LINUX_SESSION_DISPLAY" <the client>
#
# Sets LINUX_SESSION_DISPLAY, LINUX_SESSION_SWAYSOCK and LINUX_SESSION_PID in the caller. A
# session later invocations should find is then published with `linux_session_publish`.
#
# Empty rather than `exec`ing the client from sway's config, because on the default build the
# client runs **inside the Flatpak sandbox**, reached through a shell function rather than a
# command line a config can hold. Connecting afterwards works for both builds, and flatpak binds
# whatever `$WAYLAND_DISPLAY` names, so the sandboxed client lands on this compositor unchanged.
# The client exits by itself when the compositor goes away.
#
# `--unsupported-gpu` is required: sway refuses to start under the proprietary Nvidia driver, over
# a GPU the headless backend never touches. `WLR_RENDERER=pixman` drops it to software rendering
# for a runner with no GPU at all; the capture is the same size and the same pixels.
#
# ⚠️ **sway runs with no file capabilities (`setpriv --no-new-privs`).** Distributions install it
# with `cap_sys_nice`, so it gives itself realtime scheduling whatever `RLIMIT_RTPRIO` says, and the
# kernel then holds it to `RLIMIT_RTTIME`. A desktop can hand the terminals it launches a hard
# limit of 0 µs (Omarchy's does, `ulimit -R` reads 0), and sway is then SIGKILLed during startup,
# printing nothing. A headless compositor has no use for realtime scheduling.
#
# ⚠️ **A tiling compositor puts a second window beside the first, not over it**, and this one
# tiles everything it is not told to float: two half-width windows side by side, which is not what
# a desktop puts on screen. sway floats and centres a window that has a **transient parent** on its
# own, with no rule, so Settings, the signature editor and the first-account screen all land over
# the app. A reading or composer window has no parent by design (`docs/reading-window.md`), so on
# this compositor it tiles beside the mailbox; a caller that opens one and means to photograph it
# has to float it itself.
linux_session_start() { # <resolution> <scale>
  local resolution="$1" scale="$2"
  linux_session_requirements

  local config runtime="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
  config="$(mktemp)"
  cat >"$config" <<CONFIG
output HEADLESS-1 resolution $resolution scale $scale
default_border none
default_floating_border none
gaps inner 0
gaps outer 0
xwayland disable
swaybg_command -
CONFIG
  local -a no_realtime=()
  command -v setpriv >/dev/null 2>&1 && no_realtime=(setpriv --no-new-privs)
  # sway's pid and, once it ends, its wait status, so a failure can say how it ended rather than
  # only that it did. setpriv and env exec, so the pid is sway's own.
  LINUX_SESSION_STATUS="$(mktemp -p "$runtime" mailcal-sway-status.XXXXXX)"
  (
    linux_session_env "${no_realtime[@]}" sway --unsupported-gpu -c "$config" &
    printf '%s\n' "$!" >"$LINUX_SESSION_STATUS.pid"
    status=0
    wait "$!" || status=$?
    [[ -e "$LINUX_SESSION_STATUS" ]] && printf '%s\n' "$status" >"$LINUX_SESSION_STATUS"
  ) >"${LINUX_SESSION_LOG:-/dev/null}" 2>&1 &
  # Detach it, so a later pkill does not print a "Terminated" job notice over the log.
  disown
  local waited=0
  until [[ -s "$LINUX_SESSION_STATUS.pid" ]]; do
    [[ "$waited" -lt 100 ]] || die "sway did not start: no process came up within 5 s"
    sleep 0.05
    waited=$((waited + 1))
  done
  LINUX_SESSION_PID="$(<"$LINUX_SESSION_STATUS.pid")"
  rm -f "$LINUX_SESSION_STATUS.pid"

  LINUX_SESSION_DISPLAY="$(linux_session_new_socket "$LINUX_SESSION_PID")" || {
    rm -f "$config"
    linux_session_fail "sway opened no Wayland socket, so it did not start"
  }
  LINUX_SESSION_SWAYSOCK="$runtime/sway-ipc.$(id -u).$LINUX_SESSION_PID.sock"
  linux_session_wait_ready "$LINUX_SESSION_PID" "$LINUX_SESSION_SWAYSOCK" || {
    rm -f "$config"
    linux_session_fail "sway opened its Wayland socket and then never answered, so it did not finish starting"
  }
  rm -f "$config"
  export LINUX_SESSION_DISPLAY LINUX_SESSION_SWAYSOCK LINUX_SESSION_PID LINUX_SESSION_STATUS
}

# Run a command with the compositor's environment: the few variables sway needs, and nothing of the
# developer's session. A layout in `XKB_DEFAULT_LAYOUT` would change what every typed key means, a
# `SWAYSOCK` would point `swaymsg` at the developer's own sway, and `DISPLAY` and `WAYLAND_DISPLAY`
# would hand the developer's desktop to anything sway starts. What does pass is what picks the
# renderer and its driver (`WLR_*`, Mesa's, EGL's, Vulkan's) and the dynamic loader's path.
linux_session_env() { # <command> [args...]
  local -a keep=(
    "PATH=$PATH"
    "HOME=$HOME"
    "XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
    "LANG=C.UTF-8"
    "WLR_BACKENDS=headless"
    "WLR_LIBINPUT_NO_DEVICES=1"
  )
  local name
  while IFS= read -r name; do
    case "$name" in
      WLR_BACKENDS | WLR_LIBINPUT_NO_DEVICES) ;;
      WLR_* | MESA_* | LIBGL_* | GALLIUM_* | __EGL_* | __GLX_* | VK_* | LD_LIBRARY_PATH)
        keep+=("$name=${!name}") ;;
    esac
  done < <(compgen -e)
  env -i "${keep[@]}" "$@"
}

# How the compositor ended, as a phrase: "is still running", "exited with status 1", or "was killed
# by SIGKILL" with what sends that signal to a process that printed nothing.
linux_session_exit_report() {
  [[ -n "${LINUX_SESSION_PID:-}" ]] || { printf 'was never started\n'; return 0; }
  local status="" waited=0
  while [[ -z "$status" && "$waited" -lt 20 ]]; do
    status="$(cat "${LINUX_SESSION_STATUS:-/nonexistent}" 2>/dev/null || true)"
    [[ -n "$status" ]] && break
    kill -0 "$LINUX_SESSION_PID" 2>/dev/null && { printf 'is still running\n'; return 0; }
    sleep 0.05
    waited=$((waited + 1))
  done
  if [[ -z "$status" ]]; then
    printf 'is gone, and how it ended was not recorded\n'
  elif [[ "$status" -gt 128 ]]; then
    local signal
    signal="SIG$(kill -l "$((status - 128))" 2>/dev/null || printf '%s' "$((status - 128))")"
    printf 'was killed by %s' "$signal"
    if [[ "$signal" == SIGKILL ]]; then
      printf ' (nothing here sends it before giving up: the kernel does, for the out-of-memory killer or a realtime process over `ulimit -R`, which reads %s here)' "$(ulimit -R 2>/dev/null || printf 'unknown')"
    fi
    printf '\n'
  else
    printf 'exited with status %s\n' "$status"
  fi
}

# Stop a compositor that failed to start, and die saying how it ended and what it printed last.
linux_session_fail() { # <what went wrong>
  local how log="${LINUX_SESSION_LOG:-}"
  how="$(linux_session_exit_report)"
  kill -KILL "$LINUX_SESSION_PID" 2>/dev/null || true
  rm -f "${LINUX_SESSION_STATUS:-}"
  if [[ -n "$log" && -s "$log" ]]; then
    die "$1. sway (pid $LINUX_SESSION_PID) $how. The last of what it printed ($log):
$(tail -n 15 "$log")"
  fi
  die "$1. sway (pid $LINUX_SESSION_PID) $how. It printed nothing${log:+ to $log}${log:-; set LINUX_SESSION_LOG to keep what it prints}."
}

# Leaves the session started above where this checkout's later `screenshot.sh` and `control.sh`
# calls find it.
linux_session_publish() {
  printf '%s\n%s\n%s\n' \
    "$LINUX_SESSION_PID" "$LINUX_SESSION_DISPLAY" "$LINUX_SESSION_SWAYSOCK" >"$(linux_session_marker)"
}

# Load a session started by an earlier invocation. Returns non-zero when there is none, so a caller
# can fall back rather than fail.
linux_session_attach() {
  local marker pid display swaysock
  marker="$(linux_session_marker)"
  [[ -f "$marker" ]] || return 1
  { read -r pid; read -r display; read -r swaysock; } <"$marker" || return 1
  # A marker whose compositor is gone is stale. Take it away rather than reporting it, so the next
  # caller sees no session instead of the same dead one.
  if ! kill -0 "$pid" 2>/dev/null; then
    rm -f "$marker"
    return 1
  fi
  LINUX_SESSION_PID="$pid"
  LINUX_SESSION_DISPLAY="$display"
  LINUX_SESSION_SWAYSOCK="$swaysock"
  export LINUX_SESSION_DISPLAY LINUX_SESSION_SWAYSOCK LINUX_SESSION_PID
  return 0
}

# ⚠️ SIGKILL the compositor. wlroots aborts inside `wl_display_terminate`, and each abort files an
# apport crash report: 49 of them across a full showcase set. Taking its client away first reaches
# the same call. SIGKILL has no core-dump action, and grim has already read the pixels.
linux_session_stop() {
  local marker
  marker="$(linux_session_marker)"
  if [[ -n "${LINUX_SESSION_PID:-}" ]]; then
    kill -KILL "$LINUX_SESSION_PID" 2>/dev/null || true
    rm -f "${LINUX_SESSION_STATUS:-}"
    # Only a marker naming this compositor: one naming another is a session someone else started.
    if [[ "$(head -n 1 "$marker" 2>/dev/null)" == "$LINUX_SESSION_PID" ]]; then
      rm -f "$marker"
    fi
  fi
  LINUX_SESSION_PID=""
  LINUX_SESSION_DISPLAY=""
  LINUX_SESSION_SWAYSOCK=""
  LINUX_SESSION_STATUS=""
  return 0
}

# ⚠️ **An empty compositor photographs as a clean PNG of nothing**, at the right size, which reads
# like a pass: the client exited, or never started, and the capture says so only if someone looks
# at it. So the window list is checked first, and a capture with nothing on the output is an error
# rather than a file.
linux_session_capture() { # <out.png>
  [[ -n "${LINUX_SESSION_DISPLAY:-}" ]] || die "no headless session: call linux_session_start or linux_session_attach first"
  [[ -n "$(linux_session_windows)" ]] ||
    die "the headless compositor has no window on it: the client exited or never started.
     Its log: ${XDG_DATA_HOME:-$HOME/.local/share}/mailcal/mailcal-launch.log"
  mkdir -p "$(dirname "$1")"
  WAYLAND_DISPLAY="$LINUX_SESSION_DISPLAY" grim "$1" ||
    die "grim could not capture the compositor's output on $LINUX_SESSION_DISPLAY"
}

# What is on the compositor, as `app_id<TAB>title<TAB>WxH+X+Y`. This is the geometry GNOME refuses
# to give a script, and it is how a capture proves it photographed the client rather than an empty
# output.
linux_session_windows() {
  [[ -n "${LINUX_SESSION_SWAYSOCK:-}" ]] || die "no headless session to inspect"
  SWAYSOCK="$LINUX_SESSION_SWAYSOCK" swaymsg -t get_tree -r 2>/dev/null |
    "${MAILCAL_PYTHON:-/usr/bin/python3}" -c '
import json, sys


def walk(node):
    if node.get("app_id"):
        rect = node["rect"]
        geometry = "%dx%d+%d+%d" % (rect["width"], rect["height"], rect["x"], rect["y"])
        print("\t".join([node["app_id"], node.get("name") or "", geometry]))
    for child in node.get("nodes", []) + node.get("floating_nodes", []):
        walk(child)


walk(json.load(sys.stdin))
'
}

# Pointer input. One process per gesture on purpose: `mailcal-vpointer` holds a single virtual
# pointer open for the whole of it, which is the only shape that works on a seat with no physical
# pointer. Its own docs carry the measurements, and the reason `wlrctl` cannot stand in.
#
# Built on demand rather than by the client build: it is outside `default-members`, so nothing that
# ships links it, and a developer who never drives a pointer never compiles it.
linux_session_pointer() { # <move|click|drag|scroll> <args...>
  [[ -n "${LINUX_SESSION_DISPLAY:-}" ]] || die "no headless session to point at"
  local binary="$REPO_ROOT/target/debug/mailcal-vpointer"
  if [[ ! -x "$binary" ]]; then
    info "building mailcal-vpointer (once)"
    (cd "$REPO_ROOT" && cargo build -q -p mailcal-vpointer) ||
      die "could not build mailcal-vpointer"
  fi
  WAYLAND_DISPLAY="$LINUX_SESSION_DISPLAY" "$binary" "$@"
}

# Type into the session. `wtype` carries its own virtual keyboard, so this works where the
# developer's GNOME session offers nothing at all.
#
# ⚠️ **The first keystroke is dropped without a settle.** `wtype` creates the keyboard, uploads its
# keymap and sends the key in one run, and the compositor has not routed focus to the new device by
# the time the key arrives: measured here, a bare `wtype -k Escape` left the popover open and
# `wtype -s 300 -k Escape` closed it, and the first character of a bare `wtype "Hello"` was lost.
# So every call sleeps first. That is also why this is not a thin alias.
linux_session_type() { # <wtype args...>
  [[ -n "${LINUX_SESSION_DISPLAY:-}" ]] || die "no headless session to type into"
  require_cmd wtype
  WAYLAND_DISPLAY="$LINUX_SESSION_DISPLAY" wtype -s "${MAILCAL_WTYPE_SETTLE_MS:-300}" "$@"
}

# The `wtype` arguments for one key with its modifiers held: `ctrl+shift+Left` presses ctrl and
# shift, taps Left and releases both. The names are wtype's (`ctrl`, `shift`, `alt`, `altgr`,
# `logo`); the last part is an xkb keysym, so a bare `Escape` is a chord of one.
linux_session_chord_args() { # <chord>
  local -a parts=()
  IFS=+ read -r -a parts <<<"$1"
  [[ ${#parts[@]} -gt 0 && -n "${parts[-1]}" ]] || die "no key in '$1'"
  local key="${parts[-1]}" modifier
  local -a modifiers=("${parts[@]:0:${#parts[@]}-1}")
  for modifier in "${modifiers[@]}"; do printf '%s\n' -M "${modifier,,}"; done
  printf '%s\n' -k "$key"
  for modifier in "${modifiers[@]}"; do printf '%s\n' -m "${modifier,,}"; done
}
