#!/usr/bin/env bash
# Whether a stored credential survives the app being killed while it writes one, in the
# data-protection keychain: a physical iPhone or iPad, or a sandboxed Mac build. The Mac's file
# keychain has a test of its own, KeychainKillTests.
#
#   scripts/dev/keychain-kill.sh [KILLS]                   # the connected device; default 80
#   scripts/dev/keychain-kill.sh [KILLS] --macos <app>     # a `build-and-run.sh --sandboxed` build
#
# Each launch of a Debug build says what the last kill left, then writes a 4 KiB test item until it
# sends itself SIGKILL (MAILCAL_KEYCHAIN_KILL, KeychainKillCheck.swift). Three rounds in four
# replace a value, the fourth saves a first one. No account is opened or touched, and the item is
# removed at the end. Install the build first (`device.sh build --core && device.sh install`), and
# keep a device unlocked.
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib.sh"
is_macos || die "this needs macOS"

KILLS=80 MAC_APP=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --macos) MAC_APP="${2:?--macos needs the path of an .app}"; shift ;;
    -h | --help) sed -nE '2,15{s/^# ?//p;}' "$0"; exit 0 ;;
    *[!0-9]*) die "unknown option '$1'" ;;
    *) KILLS="$1" ;;
  esac
  shift
done

if [[ -n "$MAC_APP" ]]; then
  codesign -d --entitlements - "$MAC_APP" 2>/dev/null | grep -q keychain-access-groups ||
    die "$MAC_APP has no keychain access group, so it would use the login keychain"
else
  DEVICE="$(device_udid)" || die "no physical iOS device found: connect one, or set MAILCAL_DEVICE=<udid>"
  require_dev_mode "$DEVICE"
  require_unlocked "$DEVICE"
fi

# One launch, waited for until it ends; prints what it said. A killed launch is not a failure.
round() { # <request>
  if [[ -n "$MAC_APP" ]]; then
    # In braces, so that the shell's own "Killed: 9" goes the same way as the app's stderr.
    { MAILCAL_KEYCHAIN_KILL="$1" "$MAC_APP/Contents/MacOS/$APPLE_PRODUCT_NAME" || true; } 2>/dev/null
  else
    timeout 60 xcrun devicectl device process launch --device "$DEVICE" --console --terminate-existing \
      --environment-variables "{\"MAILCAL_KEYCHAIN_KILL\":\"$1\"}" "$APPLE_BUNDLE_ID" 2>&1 || true
  fi | tr -d '\r' | sed -n 's/^keychain-kill: //p'
}

trap 'round end >/dev/null' EXIT
round end >/dev/null # what an interrupted run left
measured="$(round measure)"
[[ "$measured" =~ takes\ ([0-9]+) ]] || die "the app did not answer: is a Debug build with the hook installed? ($measured)"
info "$measured"
# Up to two writes long, so the kills cover a whole one wherever it starts.
span=$((BASH_REMATCH[1] * 2))

results="$(for ((i = 0; i < KILLS; i++)); do
  mode=replace; ((i % 4 == 3)) && mode=first
  round "$mode:$((span * i / KILLS))"
done; round end)"
sort <<<"$results" | uniq -c
[[ "$(wc -l <<<"$results")" -eq "$KILLS" ]] || die "$KILLS kills, but not as many answers"
! grep -qE 'OTHER|error' <<<"$results" || die "a kill left something other than a whole value"
info "every one of $KILLS kills left a whole value, or none where there was none"
