#!/usr/bin/env bash
# See how a first sync of a real account performs: start this host's client, optimised, on an empty
# profile of its own, and record what it costs until it quits (docs/debugging.md, "What a first sync
# costs, on a real account").
#
#   scripts/dev/first-sync-trial.sh drawn               # the mail list drawn from the list feed
#   scripts/dev/first-sync-trial.sh off                 # drawn from the snapshot, as it ships
#   scripts/dev/first-sync-trial.sh build               # macOS: build the app, once, before either
#   scripts/dev/first-sync-trial.sh drawn -- --headless # Linux: after --, for build-and-run.sh
#
# Add the account by hand in the app; your stored accounts, their mail and their settings are not
# opened. Each feed has a profile of its own, and the same command again opens the same profile,
# account included. To start from empty again, clear the profile (docs/debugging.md, section 2).
#
# Profiles:
#   Linux   ~/.local/state/mailcal-trial/<drawn|off>/, its accounts in `first-run`'s keyring namespace
#   macOS   `first-run-2` (drawn) and `first-run-3` (off)
# Results, on both (another root: MAILCAL_TRIAL_DIR):
#   ~/.local/state/mailcal-trial/results/<feed>-<time>/   summary.txt, samples.jsonl; Linux: app.log
#
# On macOS, MAILCAL_EXTRA_CA and MAILCAL_TEST_AGENT reach the app when set, for a run against the
# local harness; nothing else in the environment does.
set -euo pipefail
# shellcheck source=scripts/dev/lib.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib.sh"

usage="usage: first-sync-trial.sh <drawn|off> [-- <build-and-run.sh args, Linux>], or build (macOS)"

prepare_results() {
  mkdir -p "$out"
  chmod 700 "$root"
}

# The app is recorded by record-load.py: /proc for the threads, the test agent for the main loop.
trial_linux() { # <build-and-run.sh args...>
  local profile="$root/$feed" settings log offset holder status=0
  # shellcheck source=scripts/dev/linux_session.sh
  source "$DEV_LIB_DIR/linux_session.sh"
  prepare_results

  export XDG_DATA_HOME="$profile/data" XDG_CONFIG_HOME="$profile/config" XDG_CACHE_HOME="$profile/cache"
  export MAILCAL_LIST_FEED="$feed"
  MAILCAL_TEST_AGENT="$(linux_agent_socket)"
  export MAILCAL_TEST_AGENT

  # The host's stored log level, which Settings -> Diagnostics writes
  # (clients/linux/src/preferences.rs). The `folder switch:` lines need debug.
  settings="$XDG_CONFIG_HOME/mailcal/host.json"
  if [[ ! -f "$settings" ]]; then
    mkdir -p "$(dirname "$settings")"
    printf '{"diagnostics_debug": true}\n' >"$settings"
  fi

  log="$(linux_log_path)"
  offset="$(log_size "$log")"
  "$DEV_LIB_DIR/boot.sh" linux --account first-run -- --release "$@"

  holder="$(linux_app_id_holder)"
  [[ -n "$holder" ]] || die "the app is not on the session bus, so there is no pid to record"
  info "recording pid ${holder%% *} into $out"
  info "add the account in the app; quit the app (or press Ctrl+C here, which quits it too) when you have seen enough"
  python3 "$DEV_LIB_DIR/record-load.py" --pid "${holder%% *}" --out "$out" \
    --agent "$MAILCAL_TEST_AGENT" --log "$log" --log-from "$offset" || status=$?
  { python3 "$DEV_LIB_DIR/timings.py" "$out/app.log" || true; } | tee -a "$out/summary.txt"
  info "the result: $out/summary.txt"
  exit "$status"
}

# The app is recorded by thread_recorder.py: libproc for the threads, the app's own main-thread trace.
trial_macos() {
  local apple_dir="$REPO_ROOT/clients/apple" tmp_root="${TMPDIR:-/tmp}"
  local app bin others profile store name pid="" app_env
  tmp_root="${tmp_root%/}"
  app="$apple_dir/build/DerivedDataOptimised/Build/Products/Debug/$APPLE_PRODUCT_NAME.app"
  bin="$app/Contents/MacOS/$APPLE_PRODUCT_NAME"

  case "$feed" in
    build) exec "$apple_dir/Scripts/build-and-run.sh" --macos --optimised --no-run ;;
    drawn) profile=first-run-2 ;;
    off)   profile=first-run-3 ;;
  esac

  [[ -x "$bin" ]] || die "no optimised build yet: run scripts/dev/first-sync-trial.sh build"
  others="$(pgrep -fl "/$APPLE_PRODUCT_NAME.app/Contents/MacOS/$APPLE_PRODUCT_NAME" || true)"
  [[ -z "$others" ]] || die "a copy of the app is running and would share the processor and perhaps the log; quit it first:
$others"

  store="$(dev_store_dir macos "dev-$profile")"
  if [[ -e "$store/mailcal.sqlite" ]]; then
    warn "this profile was opened before: what follows is a first sync only if it holds no account yet"
  fi

  app_env=(--env "MAILCAL_DEV_ACCOUNT=$profile" --env "MAILCAL_LIST_FEED=$feed"
           --env MAILCAL_MAIN_THREAD_TRACE=1)
  for name in MAILCAL_EXTRA_CA MAILCAL_TEST_AGENT; do
    [[ -z "${!name:-}" ]] || app_env+=(--env "$name=${!name}")
  done

  prepare_results
  # From an empty environment, because `open` passes the caller's on (scripts/dev/calendar-perf-apple.sh).
  env -i HOME="$HOME" PATH="$PATH" TMPDIR="$tmp_root" \
    open -n "${app_env[@]}" --stdout "$tmp_root/allodia-mail-launch.log" \
    --stderr "$tmp_root/allodia-mail-launch.log" "$app"
  for _ in $(seq 1 100); do
    pid="$(pgrep -f "$bin" | head -1 || true)"
    [[ -n "$pid" ]] && break
    sleep 0.1
  done
  [[ -n "$pid" ]] || die "the app did not start; see $tmp_root/allodia-mail-launch.log"

  info "recording pid $pid into $out"
  info "add the account in the app; quit the app when you have seen enough"
  exec python3 "$DEV_LIB_DIR/thread_recorder.py" --pid "$pid" --out "$out" \
    --log "$(macos_log_path)" --label "First sync, list feed $feed, profile $profile"
}

feed="${1:-}"
case "$feed" in
  -h|--help) sed -n '2,22p' "$0"; exit 0 ;;
  drawn|off|build) shift ;;
  *) die "$usage" ;;
esac
[[ "${1:-}" != "--" ]] || shift

root="${MAILCAL_TRIAL_DIR:-$HOME/.local/state/mailcal-trial}"
out="$root/results/$feed-$(date +%Y%m%d-%H%M%S)"

case "$(host_desktop_client)" in
  linux)
    [[ "$feed" != build ]] || die "on Linux, drawn and off build the app themselves"
    trial_linux "$@" ;;
  macos)
    [[ $# -eq 0 ]] || die "$usage"
    trial_macos ;;
  *) die "a trial runs on Linux or macOS; this host is $(host_os)" ;;
esac
