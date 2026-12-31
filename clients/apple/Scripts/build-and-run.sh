#!/usr/bin/env bash
# Apple dev loop: rebuild the shared Rust core/bindings, build the app through Xcode, then launch
# it on macOS, a connected iPhone/iPad, or a simulator. The app renders the configured real
# account, so this script does not capture screenshots or dump UI logs.
set -euo pipefail

HERE="$(cd "$(dirname "$0")/.." && pwd)" # clients/apple
ROOT="$(cd "$HERE/../.." && pwd)"        # repo root
# Physical-device detection, the signing team, the Developer-Mode precondition and the devicectl
# launch live in scripts/dev/lib.sh, which scripts/dev/device.sh drives too, one copy of those
# traps rather than a second that drifts.
# shellcheck source=scripts/dev/lib.sh
source "$ROOT/scripts/dev/lib.sh"
# The provisioning-profile resolver --sandboxed needs, shared with Scripts/package.sh.
# shellcheck source=clients/apple/Scripts/provisioning.sh
source "$HERE/Scripts/provisioning.sh"
# The socket the debug build's test agent listens on, one per checkout and platform.
# shellcheck source=scripts/dev/apple_agent.sh
source "$ROOT/scripts/dev/apple_agent.sh"

PROJECT="$HERE/AllodiaMail.xcodeproj"
DERIVED_DATA="${DERIVED_DATA:-$HERE/build/DerivedData}"
CONFIGURATION="${CONFIGURATION:-Debug}"
BUNDLE_ID="$APPLE_BUNDLE_ID"   # from lib.sh, which resolves the brand (docs/branding.md)
PLATFORM="${PLATFORM:-macos}"
SIMULATOR="${SIMULATOR:-}"
# Where an iPhone/iPad build runs: auto (a connected device wins over a simulator), or pinned by
# --device / --simulator.
DESTINATION="auto"
DEVICE=""
BUILD_CORE=1
RUN_APP=1
SANDBOXED=0
OPTIMISED=0
LIST_SIMULATORS=0
LIST_DEVICES=0

usage() {
  cat <<'USAGE'
Usage: Scripts/build-and-run.sh [options]

On iphone/ipad the app runs on a CONNECTED iPhone/iPad when there is one, and on a simulator
otherwise. --device and --simulator pin that choice. --no-run always builds the simulator slice
unless --device says otherwise, so the gate's iOS build stays the one CI links.

Options:
  --platform <target>      Build target: macos, iphone, or ipad (default: macos).
  --macos                  Shortcut for --platform macos.
  --iphone                 Shortcut for --platform iphone.
  --ipad                   Shortcut for --platform ipad.
  --device [<udid>]        Use a physical iPhone/iPad (default: the only connected one).
  --simulator [<name|udid>] Use a simulator (default: first booted match of the platform's family).
  --list-devices           List connected iPhones/iPads and exit.
  --list-simulators        List available simulators and exit.
  --sandboxed               macOS only: build with the Mac App Store sandbox, signed against a
                            development provisioning profile that grants the app group, and one for
                            the Share Extension's App ID. Needs both installed; the error says how
                            to make them if not.
  --optimised               macOS only: the Debug configuration compiled with optimisation, on a
                            release core that keeps the development switches, so a launch hook
                            works at close to the shipped app's speed. Builds into
                            clients/apple/build/DerivedDataOptimised.
  --no-core                 Skip rebuilding the Rust XCFramework and generated Swift bindings.
  --no-run                  Build only; do not launch/install the app.
  --configuration <name>    Xcode configuration to build (default: Debug).
  --derived-data <path>     DerivedData path (default: clients/apple/build/DerivedData).
  -h, --help                Show this help.

Environment:
  PLATFORM                  Same as --platform.
  SIMULATOR                 Same as --simulator.
  MAILCAL_DEVICE            Same as --device <udid> (also read by scripts/dev/device.sh).
  CONFIGURATION             Same as --configuration.
  DERIVED_DATA              Same as --derived-data.
  MACOS_DEV_PROVISIONING_PROFILE, MACOS_DEV_SHARE_PROVISIONING_PROFILE
                            --sandboxed: the app's and the Share Extension's development profile,
                            when they are not installed where Xcode keeps them.

Examples:
  Scripts/build-and-run.sh
  Scripts/build-and-run.sh --iphone
  Scripts/build-and-run.sh --iphone --simulator            # a simulator even with a device plugged in
  Scripts/build-and-run.sh --ipad --simulator "iPad Pro 13-inch (M4)"
USAGE
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --platform)
      PLATFORM="${2:?missing value for --platform}"
      shift 2
      ;;
    --macos)
      PLATFORM="macos"
      shift
      ;;
    --iphone)
      PLATFORM="iphone"
      shift
      ;;
    --ipad)
      PLATFORM="ipad"
      shift
      ;;
    # Both take an OPTIONAL value: with one they name the destination, without one they only say
    # which kind to use, which is how a simulator is asked for while a device is plugged in.
    --device)
      DESTINATION="device"
      if [[ $# -ge 2 && "$2" != -* ]]; then DEVICE="$2"; shift 2; else shift; fi
      ;;
    --simulator)
      DESTINATION="simulator"
      if [[ $# -ge 2 && "$2" != -* ]]; then SIMULATOR="$2"; shift 2; else shift; fi
      ;;
    --list-devices)
      LIST_DEVICES=1
      shift
      ;;
    --list-simulators)
      LIST_SIMULATORS=1
      shift
      ;;
    --sandboxed)
      SANDBOXED=1
      shift
      ;;
    --optimised)
      OPTIMISED=1
      DERIVED_DATA="$HERE/build/DerivedDataOptimised"
      shift
      ;;
    --no-core)
      BUILD_CORE=0
      shift
      ;;
    --no-run)
      RUN_APP=0
      shift
      ;;
    --configuration)
      CONFIGURATION="${2:?missing value for --configuration}"
      shift 2
      ;;
    --derived-data)
      DERIVED_DATA="${2:?missing value for --derived-data}"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

case "$PLATFORM" in
  macos|iphone|ipad) ;;
  ios)
    PLATFORM="iphone"
    ;;
  ipados)
    PLATFORM="ipad"
    ;;
  *)
    echo "Unknown platform: $PLATFORM" >&2
    usage >&2
    exit 2
    ;;
esac

if [[ "$PLATFORM" == "macos" && "$DESTINATION" != "auto" ]]; then
  echo "error: --device and --simulator apply to --iphone/--ipad, not --macos" >&2
  exit 2
fi

print_simulators() {
  printf 'Available simulators:\n'
  list_available_simulators | awk -F '\t' '{printf "  %-38s %-8s %s\n", $1, $3, $2}'
}

print_devices() {
  local devices
  devices="$(list_connected_devices)"
  if [[ -z "$devices" ]]; then
    printf 'No iPhone/iPad is connected.\n'
    return
  fi
  printf 'Connected devices:\n'
  printf '%s\n' "$devices" | awk -F '\t' '{printf "  %-42s %s\n", $1, $2}'
}

simulator_field_for_udid() {
  local udid="$1"
  local field="$2"
  list_available_simulators | awk -F '\t' -v udid="$udid" -v field="$field" '
    $1 == udid {
      if (field == "name") print $2;
      else if (field == "state") print $3;
      exit;
    }
  '
}

select_simulator_udid() {
  local family="$1"
  local requested="$2"
  local uuid
  local name
  local state

  if [[ -n "$requested" && "$requested" =~ ^[0-9A-Fa-f-]{36}$ ]]; then
    printf '%s\n' "$requested"
    return
  fi

  while IFS=$'\t' read -r uuid name state; do
    if [[ -n "$requested" ]]; then
      [[ "$name" == "$requested" || "$name" == *"$requested"* ]] || continue
      [[ "$state" == "Booted" ]] || continue
    else
      case "$family" in
        iphone) [[ "$name" == *iPhone* ]] || continue ;;
        ipad) [[ "$name" == *iPad* ]] || continue ;;
      esac
      [[ "$state" == "Booted" ]] || continue
    fi
    printf '%s\n' "$uuid"
    return
  done < <(list_available_simulators)

  while IFS=$'\t' read -r uuid name state; do
    if [[ -n "$requested" ]]; then
      [[ "$name" == "$requested" || "$name" == *"$requested"* ]] || continue
    else
      case "$family" in
        iphone) [[ "$name" == *iPhone* ]] || continue ;;
        ipad) [[ "$name" == *iPad* ]] || continue ;;
      esac
    fi
    printf '%s\n' "$uuid"
    return
  done < <(list_available_simulators)

  return 1
}

ensure_simulator_booted() {
  local udid="$1"
  local state

  state="$(simulator_field_for_udid "$udid" state)"
  if [[ "$state" != "Booted" ]]; then
    echo "==> Booting simulator: $(simulator_field_for_udid "$udid" name) ($udid)"
    xcrun simctl boot "$udid" >/dev/null 2>&1 || true
    xcrun simctl bootstatus "$udid" -b
  fi

  # Device Hub, Xcode's window for showing and driving a simulator, opened behind whatever is in
  # front: nothing here needs it frontmost, since simctl and idb drive the device without it.
  open -g -b com.apple.dt.Devices >/dev/null 2>&1 || true
  # A phone has no keyboard attached, so neither does its simulator: otherwise the first key typed
  # from the Mac hides the on-screen keyboard for good (scripts/dev/sim-keyboard.swift).
  xcrun swift "$ROOT/scripts/dev/sim-keyboard.swift" "$udid" off >/dev/null 2>&1 || true
}

if [[ "$LIST_DEVICES" -eq 1 ]]; then
  print_devices
  exit 0
fi

if [[ "$LIST_SIMULATORS" -eq 1 ]]; then
  print_simulators
  exit 0
fi

# Decide between a connected iPhone/iPad and a simulator. A device that is plugged in is the one
# the developer meant, so it wins, but only when the app is actually going to be launched:
# `--no-run` is what `cargo xtask gate` builds, and that must stay the SIMULATOR slice CI links.
# --iphone/--ipad pick the simulator FAMILY; a physical device is whichever one is connected (a
# device's name is user-chosen, so it says nothing reliable about which family it belongs to).
resolve_destination() {
  [[ "$PLATFORM" != "macos" && "$DESTINATION" == "auto" ]] || return 0
  if [[ "$RUN_APP" -eq 0 ]]; then DESTINATION="simulator"; return 0; fi
  local udid
  if udid="$(device_udid)"; then
    DEVICE="$udid"
    DESTINATION="device"
    echo "==> Connected device: $(device_name "$udid"), targeting it (--simulator overrides)"
  else
    DESTINATION="simulator"
  fi
}

# The team a device build signs with, written where an Xcode build can read it too (project.yml
# reads MAILCAL_DEVELOPMENT_TEAM from clients/apple/signing.xcconfig). Xcode cannot run the
# detection this script does, so without this file its Run button fails on "requires a provisioning
# profile" however often the script has succeeded. Git-ignored: a team id is public, but per-machine.
write_signing_local_xcconfig() { # <team>
  local file="$HERE/signing.local.xcconfig" body
  body="// Written by Scripts/build-and-run.sh: the signing team a physical-device build uses.
// Git-ignored and per-machine; delete it to go back to no team (macOS and the simulator never
// read it). clients/apple/signing.local.sh holds the same id for packaging.
MAILCAL_DEVELOPMENT_TEAM = $1"
  # Only on a change: moving an xcconfig's mtime invalidates every build setting behind it, and
  # Xcode answers that by rebuilding everything.
  [[ -f "$file" && "$(cat "$file")" == "$body" ]] && return 0
  printf '%s\n' "$body" >"$file"
  echo "==> Wrote signing.local.xcconfig (team $1), Xcode's own device builds sign with it too"
}

if [[ "$SANDBOXED" -eq 1 && "$PLATFORM" != "macos" ]]; then
  echo "error: --sandboxed is macOS only; iOS is sandboxed on every build." >&2
  exit 1
fi

if [[ "$OPTIMISED" -eq 1 && ( "$PLATFORM" != "macos" || "$CONFIGURATION" != "Debug" ) ]]; then
  echo "error: --optimised is the macOS Debug configuration, compiled with optimisation." >&2
  exit 1
fi

resolve_destination

CORE_ARGS=()
# `device` beside `macos` because the Mac slice alone races on a cold cache (build-core.sh).
[[ "$OPTIMISED" -eq 0 ]] || CORE_ARGS=(--release --dev-harness --slices device,macos)
if [[ "$BUILD_CORE" -eq 1 ]]; then
  "$HERE/Scripts/build-core.sh" "${CORE_ARGS[@]}"
else
  "$HERE/Scripts/composer-resource.sh"
fi

if command -v xcodegen >/dev/null 2>&1; then
  echo "==> Regenerating the Xcode project"
  (cd "$HERE" && xcodegen generate)
  brand_assert_expanded "$PROJECT/project.pbxproj"
  brand_assert_expanded "$HERE/App/Info.plist"
elif [[ ! -d "$PROJECT" ]]; then
  echo "error: $PROJECT is missing and xcodegen is not installed" >&2
  echo "Install XcodeGen or run this from a checkout that already has the generated project." >&2
  exit 1
fi

# Picks the STABLE local identity the built app is re-signed with. This is a Keychain concern, not
# a distribution one: a keychain ACL grant ("Always Allow") is bound to the accessing app's
# designated requirement, and an ad-hoc signature's requirement is its cdhash, which changes on
# every single rebuild. So an ad-hoc dev build re-prompts for every stored account, every time.
# Signing with a persistent certificate keeps one requirement across rebuilds, making the grant
# a one-off. The first "Apple Development" or "Developer ID" identity in the keychain is used;
# CODESIGN_IDENTITY pins a particular one, and CODESIGN_IDENTITY=- opts out deliberately.
find_codesign_identity() {
  local requested="${CODESIGN_IDENTITY:-}"
  local identities

  if [[ "$requested" == "-" ]]; then
    return
  fi

  identities="$(security find-identity -v -p codesigning 2>/dev/null || true)"

  if [[ -n "$requested" ]]; then
    if grep -qF "$requested" <<<"$identities"; then
      printf '%s\n' "$requested"
      return
    fi
    echo "warning: CODESIGN_IDENTITY was not found: $requested" >&2
  fi

  awk -F'"' '/Apple Development|Developer ID/ {print $2; exit}' <<<"$identities"
}

# --sandboxed: the same entitlements the Mac App Store build carries, on the dev loop. Two of
# them, keychain-access-groups and application-groups, are RESTRICTED, so a profile has to grant
# them; without one the build stops at '"AllodiaMail" requires a provisioning profile'. So this
# resolves the profile FIRST and signs with the cert that profile authorises, and the build system
# does the rest: it resolves $(AppIdentifierPrefix), injects the application-identifier and
# team-identifier pair codesign would not, and embeds the profile in the bundle.
#
# Everything is passed as a build setting rather than baked into project.yml, because an ordinary
# build must stay ad-hoc and profile-free (a fresh checkout has no team and no profile, and
# AGENTS.md's rule that such a build is legitimate covers signing as much as it covers OAuth).
SANDBOX_ARGS=()
if [[ "$SANDBOXED" -eq 1 ]]; then
  SANDBOX_TEAM="$(signing_team || true)"
  [[ -n "$SANDBOX_TEAM" ]] || { echo "error: --sandboxed needs a signing team: install an Apple Development certificate, or set DEVELOPMENT_TEAM=<id>." >&2; exit 1; }
  # The group is read out of the helper's entitlements rather than written again here, one literal,
  # so what we demand of the profile cannot drift from what we actually sign (package.sh reads it
  # from the same file for the same reason).
  SANDBOX_GROUP="$(/usr/libexec/PlistBuddy -c 'Print :com.apple.security.application-groups:0' \
    "$HERE/App/AllodiaMailMcpHelper.appstore.entitlements" 2>/dev/null || true)"
  SANDBOX_GROUP="${SANDBOX_GROUP//\$(PRODUCT_BUNDLE_IDENTIFIER)/$BUNDLE_ID}"
  [[ -n "$SANDBOX_GROUP" ]] || { echo "error: could not read the app group from App/AllodiaMailMcpHelper.appstore.entitlements." >&2; exit 1; }
  # EVERY cert with this name, not the first: a renewed certificate sits in the keychain beside its
  # predecessor under the SAME common name, and only one of them is the one this profile lists.
  SANDBOX_CANDIDATES="$(security find-identity -v -p codesigning \
    | awk -F'"' '$2 ~ /^Apple Development: / { split($1, a, " "); print a[2] }')"
  SANDBOX_MATCH="$(resolve_profile "$SANDBOX_TEAM.$BUNDLE_ID" "$SANDBOX_CANDIDATES" \
                    "${MACOS_DEV_PROVISIONING_PROFILE:-}" "$SANDBOX_GROUP" OSX development)"
  SANDBOX_PROFILE="$(printf '%s' "$SANDBOX_MATCH" | cut -f1)"
  # Sign by FINGERPRINT, never by name: two valid certs can share a common name, `codesign --sign
  # "<name>"` then fails "ambiguous", and if it did not it would be a coin toss between a cert this
  # profile authorises and one it does not.
  SIGNING_IDENTITY="$(printf '%s' "$SANDBOX_MATCH" | cut -f2)"
  SANDBOX_UUID="$(printf '%s' "$SANDBOX_MATCH" | cut -f3)"
  if [[ -z "$SANDBOX_PROFILE" ]]; then
    echo "error: no macOS DEVELOPMENT provisioning profile for $SANDBOX_TEAM.$BUNDLE_ID grants the" >&2
    echo "       app group '$SANDBOX_GROUP', lists this Mac, and authorizes an" >&2
    echo "       'Apple Development' certificate in this keychain." >&2
    echo "       Xcode's own 'Mac Team Provisioning Profile' will never do: it grants no app" >&2
    echo "       group, which is the one thing this build is for. Make one in the developer" >&2
    echo "       portal: Identifiers ▸ $BUNDLE_ID ▸ enable 'App Groups' ▸ assign" >&2
    echo "       '$SANDBOX_GROUP' ▸ Save, then Profiles ▸ + ▸ macOS App Development ▸ that App" >&2
    echo "       ID ▸ your Apple Development certificate ▸ this Mac. Download it and either" >&2
    echo "       double-click it or copy it into" >&2
    echo "       ~/Library/Developer/Xcode/UserData/Provisioning Profiles/, or point" >&2
    echo "       MACOS_DEV_PROVISIONING_PROFILE=<path> at the download." >&2
    echo "       This Mac's device id is the 'Provisioning UDID' in: system_profiler SPHardwareDataType" >&2
    echo "       (More: clients/apple/README.md, docs/debugging.md.)" >&2
    exit 1
  fi
  # The Share Extension takes the group set too, under a profile of its own App ID that authorises
  # the same certificate. Without it the extension keeps the home-directory grant while the app
  # reads the group container, and `ShareBox.shared` sends the two to different boxes.
  SHARE_BUNDLE_ID="$BUNDLE_ID.share"
  SHARE_MATCH="$(resolve_profile "$SANDBOX_TEAM.$SHARE_BUNDLE_ID" "$SIGNING_IDENTITY" \
                  "${MACOS_DEV_SHARE_PROVISIONING_PROFILE:-}" "$SANDBOX_GROUP" OSX development)"
  SHARE_PROFILE="$(printf '%s' "$SHARE_MATCH" | cut -f1)"
  SHARE_UUID="$(printf '%s' "$SHARE_MATCH" | cut -f3)"
  if [[ -z "$SHARE_PROFILE" ]]; then
    echo "error: no macOS DEVELOPMENT provisioning profile for $SANDBOX_TEAM.$SHARE_BUNDLE_ID grants" >&2
    echo "       the app group '$SANDBOX_GROUP', lists this Mac, and authorizes the certificate the" >&2
    echo "       app's profile does ($SIGNING_IDENTITY)." >&2
    echo "       In the developer portal: Identifiers ▸ $SHARE_BUNDLE_ID ▸ enable 'App Groups' ▸" >&2
    echo "       assign '$SANDBOX_GROUP' ▸ Save, then Profiles ▸ + ▸ macOS App Development ▸ that" >&2
    echo "       App ID ▸ the same certificate ▸ this Mac. Install it as above, or point" >&2
    echo "       MACOS_DEV_SHARE_PROVISIONING_PROFILE=<path> at the download." >&2
    exit 1
  fi
  echo "==> Sandboxed build: profile $(basename "$SANDBOX_PROFILE") (grants $SANDBOX_GROUP)"
  echo "    share extension profile: $(basename "$SHARE_PROFILE")"
  echo "    signing cert: $SIGNING_IDENTITY"
  # CODE_SIGN_STYLE=Manual reaches every target, deliberately: the MailcalKit package targets are
  # automatically signed by default and reject a manual identity ("has conflicting provisioning
  # settings"). The PROFILE is the one setting that cannot be passed this way, which is why
  # project.yml indirects it through MACOS_PROVISIONING_PROFILE, scoped to the app target.
  SANDBOX_ARGS=("DEVELOPMENT_TEAM=$SANDBOX_TEAM"
                "MACOS_ENTITLEMENTS=App/AllodiaMail.appstore.entitlements"
                "MACOS_PROVISIONING_PROFILE=$SANDBOX_UUID"
                "MACOS_SHARE_ENTITLEMENTS=App/AllodiaMailShare.entitlements"
                "MACOS_SHARE_PROVISIONING_PROFILE=$SHARE_UUID"
                "CODE_SIGN_STYLE=Manual"
                "CODE_SIGN_IDENTITY=$SIGNING_IDENTITY")
fi

# The Release configuration's code generation. DEBUG stays defined, because the dev accounts and
# launch hooks are compiled only then: a Release build ignores MAILCAL_DEV_ACCOUNT and opens the
# shipped app's own store.
OPTIMISE_ARGS=()
if [[ "$OPTIMISED" -eq 1 ]]; then
  OPTIMISE_ARGS=(SWIFT_OPTIMIZATION_LEVEL=-O SWIFT_COMPILATION_MODE=wholemodule
                 GCC_OPTIMIZATION_LEVEL=s ENABLE_TESTABILITY=NO)
fi

if [[ "$PLATFORM" == "macos" ]]; then
  [[ "$SANDBOXED" -eq 1 ]] || SIGNING_IDENTITY="$(find_codesign_identity)"

  APP="$DERIVED_DATA/Build/Products/$CONFIGURATION/$APPLE_PRODUCT_NAME.app"
  # The re-sign below rewrites the extension inside the app after Xcode has embedded it. Xcode
  # re-embeds only a copy it judges stale, and a re-signed copy it keeps fails the next build at
  # ValidateEmbeddedBinary: "Embedded binary is not signed with the same certificate as the parent
  # app". Without the copy every build embeds Xcode's own.
  rm -rf "$APP/Contents/PlugIns"

  echo "==> Building AllodiaMail for macOS ($CONFIGURATION)"
  xcodebuild \
    -project "$PROJECT" \
    -scheme AllodiaMail \
    -destination "platform=macOS" \
    -configuration "$CONFIGURATION" \
    -derivedDataPath "$DERIVED_DATA" \
    "${SANDBOX_ARGS[@]}" \
    "${OPTIMISE_ARGS[@]}" \
    build

  # Each item is re-signed carrying the entitlements the BUILD applied to it, read back off the
  # item itself, which is also the more correct source: it is what was actually applied, already
  # resolved, with no build-setting indirection to drift from (Scripts/package.sh reads the app's
  # the same way, for the same reason). Inner first and the app last, because the app's signature
  # seals its own directory and anything re-signed afterwards invalidates it.
  #
  # ⚠️ NOT `--deep`, which is what this was and what silently broke the Share Extension: `--deep`
  # signs nested code with NO entitlements, so the .appex came back unsandboxed, and an unsandboxed
  # app extension is one macOS will not load at all (docs/os-integration.md).
  resign() {
    local item="$1" ents="$DERIVED_DATA/$(basename "$item").entitlements"
    if codesign -d --entitlements - --xml "$item" >"$ents" 2>/dev/null && [[ -s "$ents" ]]; then
      codesign --force --sign "$SIGNING_IDENTITY" --entitlements "$ents" --timestamp=none "$item"
    else
      codesign --force --sign "$SIGNING_IDENTITY" --timestamp=none "$item"
    fi
  }
  # The relay is the one piece the build leaves behind: its bundle is assembled by a build phase
  # that ad-hoc signs it with no entitlements at all, so under --sandboxed it would be the only
  # unsandboxed process in an otherwise faithful copy, and the socket it opens in the group
  # container is exactly the kind of thing the sandbox decides. Give it the set the Store gives it.
  # Its own, not the app's: the app's keychain group and file grants are the app's, and Apple's
  # guidance for an embedded tool is that surplus entitlements cause launch failures.
  #
  # Deliberately NO application-identifier and no profile of its own, matching package.sh, which
  # carries the measurement. `resign` below then reads this set straight back off the bundle, so
  # the loop needs no special case and the app is re-sealed after it, in the same pass.
  if [[ "$SANDBOXED" -eq 1 && -d "$APP/Contents/Library/Helpers/$MAILCAL_MCP_RELAY_NAME.app" ]]; then
    RELAY_ENTS="$DERIVED_DATA/sandboxed.relay.entitlements"
    # codesign does not expand a build setting, so the token has to go before it gets there;
    # Scripts/package.sh resolves the same file the same way, and says more about why.
    sed -e "s/\$(PRODUCT_BUNDLE_IDENTIFIER)/$BUNDLE_ID/g" \
      "$HERE/App/AllodiaMailMcpHelper.appstore.entitlements" >"$RELAY_ENTS"
    plutil -convert xml1 "$RELAY_ENTS"
    plutil -lint "$RELAY_ENTS" >/dev/null \
      || { echo "error: the resolved relay entitlements are not a valid plist ($RELAY_ENTS)" >&2; exit 1; }
    codesign --force --sign "$SIGNING_IDENTITY" --entitlements "$RELAY_ENTS" --timestamp=none \
      "$APP/Contents/Library/Helpers/$MAILCAL_MCP_RELAY_NAME.app"
  fi

  if [[ -n "$SIGNING_IDENTITY" ]]; then
    echo "==> Re-signing with a stable identity: $SIGNING_IDENTITY"
    while IFS= read -r item; do
      resign "$item"
    done < <(find "$APP" -depth \( -name '*.appex' -o -name '*.app' -o -name '*.framework' \
                                   -o -name '*.bundle' -o -name '*.dylib' \) ! -path "$APP")
    resign "$APP"
  else
    echo "warning: no persistent signing identity found; keeping Xcode's ad-hoc signature." >&2
    echo "         Its code requirement changes every rebuild, so macOS will re-prompt for" >&2
    echo "         Keychain access on each run. Install an Apple Development certificate," >&2
    echo "         or set CODESIGN_IDENTITY, to make the grant stick." >&2
  fi

  echo "==> Built: $APP"

  if [[ "$RUN_APP" -eq 1 ]]; then
    # Replace any prior instance of THIS exact binary, so two processes never write one SQLite
    # store. A different-path instance, an installed Allodia Mail, is deliberately left alone.
    pkill -f "$APP/Contents/MacOS/$APPLE_PRODUCT_NAME" 2>/dev/null || true
    # Every MAILCAL_* dev var (the account switch, the deterministic launch hooks) has to reach the
    # app, and LaunchServices does not hand the caller's environment on. `open --env` is what
    # carries each one over that gap, one flag per variable.
    #
    # ⚠️ Never exec the bundle binary directly to get the environment across, which is what this
    # did before. A directly-exec'd process is not a registered application, and two things follow
    # that both read as a broken client rather than a broken launch: macOS opens **no window** for
    # it, so nothing ever connects, and `UNUserNotificationCenter` refuses authorisation outright
    # (`UNErrorDomain` 1, "Notifications are not allowed for this application"), which makes the
    # macOS new-mail notification impossible to exercise from this loop
    # ([`docs/background-sync.md`](../../../docs/background-sync.md)).
    # The test agent listens on this checkout's socket, so `control.sh macos agent` finds the app
    # without being told where. A caller that names a socket of its own keeps it.
    if [[ "$CONFIGURATION" == Debug ]]; then
      export MAILCAL_TEST_AGENT="${MAILCAL_TEST_AGENT:-$(apple_agent_socket macos)}"
    fi
    open_env=()
    while IFS= read -r assignment; do
      [[ "$assignment" == MAILCAL_* ]] && open_env+=(--env "$assignment")
    done < <(env)
    if [[ "${#open_env[@]}" -gt 0 ]]; then
      echo "==> Launching AllodiaMail (forwarding MAILCAL_* dev env)"
    else
      echo "==> Launching AllodiaMail"
    fi
    # `-n` is load-bearing. This bundle and an installed Allodia Mail share the identifier
    # `eu.allodia.mailcal`, and a plain `open <path>` asks LaunchServices for that identifier:
    # which can hand back the *installed* app. Observed exactly that: a run of this script left
    # /Applications/$APPLE_PRODUCT_NAME.app running and the freshly built binary not running at all, so
    # the "dev build" under test was silently the shipped one. `-n` launches a new instance of
    # this bundle.
    #
    # The app's own streams go to a file rather than to whatever ran this script: a GUI child that
    # inherits the caller's stdout holds it open for as long as the app is up, so a runner waiting
    # for the stream to close (CI, an agent) sits there for the whole session, the app being on
    # screen reading as a hang.
    launch_log="${TMPDIR:-/tmp}/allodia-mail-launch.log"
    open -n "${open_env[@]}" --stdout "$launch_log" --stderr "$launch_log" "$APP"
    echo "==> Launch output: $launch_log (the app's own log is below)"
    if [[ "$CONFIGURATION" == Debug ]]; then
      echo "==> See it: scripts/dev/control.sh macos agent dump"
    fi
    echo "==> Logs: $HOME/.local/share/$MAILCAL_DATA_DIR_NAME/mailcal.log (rotates .1-.3, ~4 MB cap)"
  fi
elif [[ "$DESTINATION" == "device" ]]; then
  if [[ -z "$DEVICE" ]]; then
    DEVICE="$(device_udid)" ||
      die "no iPhone/iPad is connected, plug one in, name one with --device <udid>, or use --simulator"
  fi
  TEAM="$(signing_team)" ||
    die "no signing team for a device build, add an Apple Development identity (Xcode ▸ Settings ▸
Accounts ▸ Manage Certificates), or set DEVELOPMENT_TEAM=<id>"
  write_signing_local_xcconfig "$TEAM"
  TARGET_LABEL="$(device_name "$DEVICE")"
  TARGET_LABEL="${TARGET_LABEL:-$DEVICE}"

  # `id=<udid>` rather than `generic/platform=iOS` whenever the app will actually run: automatic
  # signing registers THAT device with the portal and reissues the development profile to include
  # it, which is what lets the install succeed on a device the portal has never seen. A build-only
  # pass needs none of that, and the generic destination does not wait for the device to be awake.
  if [[ "$RUN_APP" -eq 1 ]]; then
    require_dev_mode "$DEVICE" # otherwise xcodebuild only times out waiting for the destination
    BUILD_DESTINATION="id=$DEVICE"
  else
    BUILD_DESTINATION="generic/platform=iOS"
  fi

  echo "==> Building AllodiaMail for $TARGET_LABEL ($CONFIGURATION, team $TEAM)"
  # No CODE_SIGN_* on the command line: project.yml and signing.xcconfig carry them, so this build
  # and one started from Xcode's Run button are the same build, a signing problem cannot show up in
  # only one of them. -allowProvisioningUpdates is the one thing a command line has to add, so Xcode
  # may create or refresh the profile without a dialog nobody is there to answer.
  xcodebuild \
    -project "$PROJECT" \
    -scheme AllodiaMail \
    -destination "$BUILD_DESTINATION" \
    -configuration "$CONFIGURATION" \
    -derivedDataPath "$DERIVED_DATA" \
    -allowProvisioningUpdates \
    ARCHS=arm64 \
    build

  APP="$DERIVED_DATA/Build/Products/$CONFIGURATION-iphoneos/$APPLE_PRODUCT_NAME.app"
  echo "==> Built: $APP"

  if [[ "$RUN_APP" -eq 1 ]]; then
    # The local Stalwart harness is loopback-only, so nothing on the device can reach it, a device
    # session runs against a real account added in the app (docs/debugging.md).
    case "${MAILCAL_DEV_ACCOUNT:-}" in
      stalwart*)
        warn "MAILCAL_DEV_ACCOUNT=$MAILCAL_DEV_ACCOUNT but the harness is loopback-only: a physical
         device cannot reach it. Add a real account in the app, or run on a simulator (--simulator)."
        ;;
    esac
    echo "==> Installing on $TARGET_LABEL"
    xcrun devicectl device install app --device "$DEVICE" "$APP" >/dev/null
    # Terminate BEFORE launching: a launch over a live process only re-foregrounds it, so no fresh
    # onAppear fires and a MAILCAL_* launch hook is silently ignored.
    device_terminate "$DEVICE"
    echo "==> Launching AllodiaMail on $TARGET_LABEL"
    # Forward any MAILCAL_* dev var (the account switch + the deterministic launch hooks); devicectl
    # takes them as a JSON object, which device_launch assembles.
    dev_env=()
    while IFS='=' read -r name _; do
      # Not the test agent's socket: a path on this Mac, which nothing on the device can reach.
      [[ "$name" == MAILCAL_* && "$name" != MAILCAL_TEST_AGENT ]] && dev_env+=("$name=${!name}")
    done < <(env)
    device_launch "$DEVICE" "${dev_env[@]}"
    echo "==> Logs: scripts/dev/device.sh logs   (the log stays in the app's container on the device)"
  fi
else
  SIMULATOR_UDID=""
  BUILD_DESTINATION="generic/platform=iOS Simulator"
  TARGET_LABEL="iOS Simulator"

  if [[ "$RUN_APP" -eq 1 ]]; then
    if ! SIMULATOR_UDID="$(select_simulator_udid "$PLATFORM" "$SIMULATOR")"; then
      echo "error: no matching $PLATFORM simulator found" >&2
      print_simulators >&2
      exit 1
    fi
    ensure_simulator_booted "$SIMULATOR_UDID"
    TARGET_LABEL="$(simulator_field_for_udid "$SIMULATOR_UDID" name)"
    BUILD_DESTINATION="platform=iOS Simulator,id=$SIMULATOR_UDID"
  fi

  echo "==> Building AllodiaMail for $TARGET_LABEL ($CONFIGURATION)"
  xcodebuild \
    -project "$PROJECT" \
    -scheme AllodiaMail \
    -destination "$BUILD_DESTINATION" \
    -configuration "$CONFIGURATION" \
    -derivedDataPath "$DERIVED_DATA" \
    ARCHS=arm64 \
    build

  APP="$DERIVED_DATA/Build/Products/$CONFIGURATION-iphonesimulator/$APPLE_PRODUCT_NAME.app"
  echo "==> Built: $APP"

  if [[ "$RUN_APP" -eq 1 ]]; then
    echo "==> Installing on $TARGET_LABEL"
    xcrun simctl install "$SIMULATOR_UDID" "$APP"
    echo "==> Launching AllodiaMail on $TARGET_LABEL"
    # The test agent listens on this checkout's socket, on the Mac, whose filesystem the simulator
    # shares: `control.sh iphone agent` finds it there.
    if [[ "$CONFIGURATION" == Debug ]]; then
      export MAILCAL_TEST_AGENT="${MAILCAL_TEST_AGENT:-$(apple_agent_socket "$PLATFORM")}"
    fi
    # Forward any MAILCAL_* dev var (the account switch + the deterministic launch hooks) into the
    # app: simctl passes SIMCTL_CHILD_-prefixed variables to the launched process (prefix stripped).
    child_env=()
    while IFS='=' read -r name _; do
      [[ "$name" == MAILCAL_* ]] && child_env+=("SIMCTL_CHILD_$name=${!name}")
    done < <(env)
    if [[ ${#child_env[@]} -gt 0 ]]; then
      env "${child_env[@]}" xcrun simctl launch "$SIMULATOR_UDID" "$BUNDLE_ID"
    else
      xcrun simctl launch "$SIMULATOR_UDID" "$BUNDLE_ID"
    fi
    if CONTAINER="$(xcrun simctl get_app_container "$SIMULATOR_UDID" "$BUNDLE_ID" data 2>/dev/null)"; then
      echo "==> Logs: $CONTAINER/Library/Application Support/$MAILCAL_DATA_DIR_NAME/mailcal.log (rotates .1-.3, ~4 MB cap)"
    fi
    if [[ "$CONFIGURATION" == Debug ]]; then
      echo "==> See it: scripts/dev/control.sh $PLATFORM agent dump"
    fi
  fi
fi
