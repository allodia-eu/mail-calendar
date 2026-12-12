#!/usr/bin/env bash
# Run a command against a private headless Wayland compositor, then take it away again.
#
#   scripts/dev/with-headless-session.sh cargo test -p mailcal-linux --all-features
#   scripts/dev/with-headless-session.sh scripts/dev/with-private-bus.sh <something needing a session bus too>
#
# What the GTK widget tests need is a display that is **not** the developer's. Left on the desktop
# they drive the live compositor: windows flash on screen, and a test that pumps the main loop
# dispatches Wayland events for surfaces an earlier test already destroyed, which segfaults inside
# libwayland-client. A pipeline has no session at all and needs one made for it either way.
#
# A compositor rather than a bare X server, for three reasons: the tests run on the backend and the
# GSK renderer that **ship**, rather than on X11 through the cairo fallback; `grim` can photograph
# the result, which is what the acceptance suite keeps as artifacts; and GNOME 50 has no X11
# session left, so X11 on this desktop is only ever XWayland, which is exactly the thing the tests
# must not find.
#
# ⚠️ `DISPLAY` is cleared for the command, not merely ignored. GDK prefers Wayland when
# `WAYLAND_DISPLAY` is set, but a GTK test that asks for X11 explicitly, or any tool that reads
# `DISPLAY` itself, would otherwise reach the developer's desktop through XWayland.
#
# ⚠️ The command runs without the brand values `lib.sh` exports, unless the caller set them. The
# brand build scripts watch those names, so a cargo that sees them and one that does not each
# rebuild everything above mailcal-l10n for the other, and the gate's other steps run without them.
set -euo pipefail
mapfile -t CALLER_ENV < <(compgen -e)
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib.sh"
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/linux_session.sh"

[[ $# -ge 1 ]] || die "usage: with-headless-session.sh <command> [args...]"
is_linux || die "a headless Wayland session needs a Linux host"

# The compositor's own output is kept, so a command that fails can say what the compositor was
# doing. A GTK test only learns that no display opened; whether sway had exited, and what it
# printed first, is otherwise lost with it.
export LINUX_SESSION_LOG="${LINUX_SESSION_LOG:-$(mktemp)}"

linux_session_start "${MAILCAL_HEADLESS_SIZE:-1440x900}" "${MAILCAL_HEADLESS_SCALE:-1}"
trap linux_session_stop EXIT INT TERM

declare -A caller_set=()
unbrand=()
for name in "${CALLER_ENV[@]}"; do caller_set[$name]=1; done
while IFS= read -r name; do
  [[ -v caller_set[$name] ]] || unbrand+=(-u "$name")
done < <(brand_keys)

# The toolkit's portal and accessibility settings come from `headless_toolkit_env` (lib.sh), which
# says what each does. GTK and libadwaita read them from the environment, so a test cannot set
# them itself; a caller's own values win.
mapfile -t toolkit < <(headless_toolkit_env)
status=0
WAYLAND_DISPLAY="$LINUX_SESSION_DISPLAY" env -u DISPLAY "${unbrand[@]}" "${toolkit[@]}" "$@" || status=$?
if [[ "$status" -ne 0 ]]; then
  runtime="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
  state="$(linux_session_exit_report)"
  if [[ -S "$runtime/$LINUX_SESSION_DISPLAY" ]]; then socket="is there"; else socket="is not"; fi
  warn "the command failed (exit $status). The compositor (pid $LINUX_SESSION_PID) $state, and its socket $runtime/$LINUX_SESSION_DISPLAY $socket. The last of what it printed:"
  tail -n 30 "$LINUX_SESSION_LOG" >&2 || true
fi
exit "$status"
