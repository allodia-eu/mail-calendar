#!/usr/bin/env bash
# Whether a stored credential survives the app being killed while it writes one, in the Android
# vault. The sibling of keychain-kill.sh, which asks the same of Apple's Keychain.
#
#   scripts/dev/vault-kill.sh [KILLS]      # the connected device (ANDROID_SERIAL); default 100
#
# Each launch of a debug build says what the last kill left, then writes a 4 KiB test value until it
# sends itself SIGKILL (MAILCAL_VAULT_KILL, VaultKillCheck.kt). Three rounds in four replace a value,
# the fourth saves a first one. The test has a vault file and a Keystore key of its own, no account
# is opened or touched, and both are removed at the end.
#
# Every launch force-stops the app first, so give the build an id of its own beside the installed
# app, and the same one here: export MAILCAL_APP_ID=<id>.vaultkill, then build with
# clients/android/build-and-run.sh. Remove that id, and only that one, afterwards.
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib.sh"

KILLS=100
case "${1:-}" in
  "") ;;
  -h | --help) sed -nE '2,15{s/^# ?//p;}' "$0"; exit 0 ;;
  *[!0-9]*) die "unknown option '$1'" ;;
  *) KILLS="$1" ;;
esac
ADB="$(adb_bin)"
[[ -n "$ADB" ]] || die "adb not found: install the Android SDK platform-tools (or set ANDROID_HOME)"

# One launch, waited for until it ends; prints what it said. A killed launch is not a failure.
round() { # <request>
  timeout 60 "$ADB" shell am instrument -w -r -e MAILCAL_VAULT_KILL "$1" \
    "$ANDROID_PKG/eu.allodia.mailcal.VaultKillCheck" </dev/null 2>&1 |
    tr -d '\r' | sed -n 's/^INSTRUMENTATION_STATUS: vault-kill=//p' || true
}

trap 'round end >/dev/null' EXIT
round end >/dev/null # what an interrupted run left
measured="$(round measure)"
[[ "$measured" =~ takes\ ([0-9]+) ]] ||
  die "$ANDROID_PKG did not answer: is a debug build with the hook installed? ($measured)"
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
inside="$(grep -c inside <<<"$results")" || die "no kill landed inside a write, so nothing was proved"
info "$inside of $KILLS kills landed inside a write"
info "every one of them left a whole value, or none where there was none"
