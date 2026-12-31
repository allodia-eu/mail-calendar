#!/usr/bin/env bash
# Boot a client on a platform against the local Stalwart harness (the default), then hand off to
# the platform's existing build-and-run script; which honours the MAILCAL_DEV_ACCOUNT env this
# sets. This is the dev-account-aware entry point; it adds host-OS gating and (for stalwart) an
# up-front harness check on top of the plain build-and-run scripts.
#
#   scripts/dev/boot.sh <platform> [--account stalwart|stalwart-multi|stalwart-imap|stalwart-linked|stalwart-stored|personal|demo] [-- <extra build-run args>]
#
#   platform : macos | iphone | ipad | android | windows | linux
#   --account  stalwart (default); the local seeded harness over JMAP (brought up separately; run
#                                    scripts/dev/harness.sh up first)
#              stalwart-multi    ; the same harness over JMAP as TWO accounts (alice + bob), which
#                                    is what proves contact dedup ACROSS accounts; one account
#                                    cannot show it
#              stalwart-imap     ; the same harness over IMAP (full mail actions + IDLE push)
#              stalwart-linked   ; alice's mailbox for mail alone, beside alice's and bob's calendar
#                                    and contacts as accounts of their own: what linking accounts
#                                    is verified against (every client but Android)
#              stalwart-stored   ; alice's account read from the Keychain, as the shipped app reads
#                                    its accounts, rather than injected (Apple)
#              personal          ; the developer's stored accounts (today's behaviour)
#              demo              ; the in-memory demo provider (Apple)
#              first-run         ; an EMPTY namespace of its own: no accounts, no consent answered,
#                                    so the app opens on the screens a person sees once
#                                    (Apple, Windows and Linux)
#              first-run-2, -3   ; two more empty namespaces, for comparing one first sync with
#                                    another (Apple; scripts/dev/first-sync-trial.sh)
#
# Anything after `--` passes through to the client build-and-run script (e.g. --simulator "iPhone
# 16", --no-core). The Android script takes no flags.
#
# On Linux, pass `-- --headless` when you mean to photograph or drive the client: it runs on a
# private compositor, which is the only way `screenshot.sh linux` can hand back the window rather
# than the whole screen (clients/linux/README.md, "Capture and control the window").
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib.sh"

[[ $# -ge 1 ]] || die "usage: boot.sh <macos|iphone|ipad|android|windows|linux> [--account stalwart|stalwart-multi|stalwart-imap|stalwart-linked|stalwart-stored|personal|demo] [-- <extra args>]"
platform_raw="$1"; shift

ACCOUNT="stalwart"
PASSTHRU=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --account) ACCOUNT="${2:?missing value for --account}"; shift 2 ;;
    --) shift; while [[ $# -gt 0 ]]; do PASSTHRU+=("$1"); shift; done ;;
    *) PASSTHRU+=("$1"); shift ;;
  esac
done

case "$ACCOUNT" in
  stalwart|stalwart-multi|stalwart-imap|stalwart-linked|stalwart-stored|personal|demo|first-run|first-run-2|first-run-3) ;;
  *) die "unknown --account '$ACCOUNT' (stalwart|stalwart-multi|stalwart-imap|stalwart-linked|stalwart-stored|personal|demo|first-run|first-run-2|first-run-3)" ;;
esac

platform="$(normalize_platform "$platform_raw")"

# Export the switch the build-and-run scripts read. `personal` leaves it unset so the client uses
# its stored accounts unchanged.
if [[ "$ACCOUNT" != "personal" ]]; then
  export MAILCAL_DEV_ACCOUNT="$ACCOUNT"
fi

# Hand the harness's certificates to the app, which a debug core adds as custom roots
# (MAILCAL_EXTRA_CA): the seeded server's IMAP listener, and the sign-in server's IMAP listener and
# HTTPS front. Apple and Windows debug cores trust them via debug_assertions; the Android dev build
# via the `dev-harness` Cargo feature. How the file reaches the app differs per platform.
deliver_harness_ca() {
  case "$platform" in
    macos|iphone|ipad|linux)
      # The app (macOS) / sim reads the cert file directly via MAILCAL_EXTRA_CA (a host path).
      export MAILCAL_EXTRA_CA="$HARNESS_CA" ;;
    android)
      # The emulator can't read a host path, so pass the cert base64 as an intent extra; the app
      # writes it into its sandbox and points the core at it (see clients/android/build-and-run.sh).
      # An already-exported value wins: that is how the client is pointed at something standing in
      # front of the harness with its own certificate (`imap-fault-proxy.py`).
      require_cmd base64
      if [[ -n "${MAILCAL_EXTRA_CA_PEM:-}" ]]; then
        info "using the MAILCAL_EXTRA_CA_PEM already in the environment, not the harness's own cert"
      else
        export MAILCAL_EXTRA_CA_PEM="$(base64 < "$HARNESS_CA" | tr -d '\n')"
      fi ;;
    windows)
      # Also a host path; but a *Windows* one: the core opens it with the Win32 file APIs, which
      # don't understand the MSYS `/d/repos/...` form this bash sees. The variable rides the
      # bash -> pwsh -> Start-Process hop by plain inheritance (MSYS passes unrecognised env vars
      # through verbatim; Start-Process hands the parent's environment to the child), and
      # build-and-run.ps1 asserts the file is readable before it launches.
      export MAILCAL_EXTRA_CA="$(to_win_path "$HARNESS_CA")" ;;
  esac
}

# Best-effort for a boot that does not dial the harness over TLS itself: with the certificates
# delivered, "Add account" can set up alice@localhost, whose sign-in the harness serves
# (docker/stalwart/README.md). Without the harness, the boot is unaffected.
offer_harness_sign_in() {
  harness_healthy || return 0
  extract_harness_ca || return 0
  deliver_harness_ca
}

case "$ACCOUNT" in
  stalwart)
    require_harness
    offer_harness_sign_in
    info "booting $platform against the local Stalwart harness over JMAP (alice@test.local)" ;;
  stalwart-multi)
    require_harness
    offer_harness_sign_in
    info "booting $platform against the harness over JMAP as TWO accounts (alice + bob@test.local)" ;;
  stalwart-imap)
    require_harness
    # IMAP fidelity (full mail actions + IDLE) needs the harness's self-signed IMAP cert trusted.
    extract_harness_ca || die "could not read the harness certificates: run: scripts/dev/harness.sh up"
    deliver_harness_ca
    info "booting $platform against the local Stalwart harness over IMAP (full mail actions + IDLE)" ;;
  stalwart-linked)
    require_harness
    extract_harness_ca || die "could not read the harness certificates: run: scripts/dev/harness.sh up"
    deliver_harness_ca
    info "booting $platform against the harness as alice's mailbox beside alice's and bob's calendar and contacts" ;;
  stalwart-stored)
    case "$platform" in
      macos|iphone|ipad) ;;
      *) die "--account stalwart-stored is for the Apple clients" ;;
    esac
    require_harness
    offer_harness_sign_in
    info "booting $platform against the harness over JMAP, its account read from the Keychain" ;;
  personal) info "booting $platform against your stored (personal) accounts" ;;
  demo)     info "booting $platform in demo mode (in-memory sample mailbox)" ;;
  first-run|first-run-2|first-run-3)
    # Nothing is injected and nothing is read: the namespace starts empty and stays empty unless
    # an account is added inside it. Clearing it is the directory AND the accounts, which live in
    # the platform keystore, so deleting the directory alone opens on a mailbox again.
    case "$platform" in
      macos|iphone|ipad) ;;
      windows|linux) [[ "$ACCOUNT" == first-run ]] || die "--account $ACCOUNT is for the Apple clients" ;;
      *) die "--account $ACCOUNT is not supported on $platform yet" ;;
    esac
    offer_harness_sign_in
    info "booting $platform on an EMPTY namespace: the welcome screen, then the first-account screen"
    if [[ "$platform" == "windows" ]]; then
      info "its store: %LOCALAPPDATA%\\${MAILCAL_WINDOWS_DATA_DIR//\//\\}\\dev-first-run, its accounts: Credential Manager"
      info 'to see the first run again: pwsh clients/windows/clear-dev-namespace.ps1 -Namespace dev-first-run'
    elif [[ "$platform" == "linux" ]]; then
      info "its store: $(dev_store_dir linux dev-first-run), its accounts: keyring items with the attribute namespace=dev-first-run (remove them in the app, then delete the directory, to see the first run again)"
    else
      info "its store: ~/.local/share/$MAILCAL_DATA_DIR_NAME-dev-$ACCOUNT, its accounts: the keychain service $MAILCAL_APP_ID.dev.$ACCOUNT (clear both to see the first run again)"
    fi ;;
esac

case "$platform" in
  macos)  exec "$REPO_ROOT/clients/apple/Scripts/build-and-run.sh" --macos "${PASSTHRU[@]}" ;;
  # `--simulator` pins these to a simulator even when an iPhone is plugged in (build-and-run.sh
  # would prefer the device): the harness this script boots against is loopback-only, so nothing on
  # a physical device can reach it; that path is scripts/dev/device.sh's. It comes BEFORE the
  # passthrough, so `boot.sh iphone -- --device` still overrides it.
  iphone) exec "$REPO_ROOT/clients/apple/Scripts/build-and-run.sh" --iphone --simulator "${PASSTHRU[@]}" ;;
  ipad)   exec "$REPO_ROOT/clients/apple/Scripts/build-and-run.sh" --ipad --simulator "${PASSTHRU[@]}" ;;
  android)
    [[ ${#PASSTHRU[@]} -eq 0 ]] || warn "ignoring extra args for android (build-and-run.sh takes none): ${PASSTHRU[*]}"
    if [[ "$ACCOUNT" == "demo" ]]; then
      warn "the Android client has no demo provider; it will fall back to your stored accounts"
    fi
    exec "$REPO_ROOT/clients/android/build-and-run.sh" ;;
  linux)
    # `--detach` because the Linux client runs in the foreground: without it this script holds the
    # terminal until someone quits the app, and a caller that was told boot.sh returns once the
    # window is up waits instead for the session to end. It returns when the client says its
    # window is on screen, and reports a launch that died on the way up as that.
    exec "$REPO_ROOT/clients/linux/build-and-run.sh" --detach "${PASSTHRU[@]}"
    ;;
  windows)
    # The WinUI client is a PowerShell build; drive it through pwsh on the Windows host (this case
    # is only reachable there; normalize_platform gates it). MAILCAL_DEV_ACCOUNT is already
    # exported above for a non-personal account, and the launched app reads it. Extra args after
    # `--` pass through to build-and-run.ps1 (e.g. -Arch x64, -Configuration Release, -NoRun).
    ps="$(pwsh_bin)"; [[ -n "$ps" ]] || die "no PowerShell (pwsh/powershell) found to build the Windows client"
    script="$(to_win_path "$REPO_ROOT/clients/windows/build-and-run.ps1")"
    exec "$ps" -NoProfile -ExecutionPolicy Bypass -File "$script" "${PASSTHRU[@]}" ;;
esac
