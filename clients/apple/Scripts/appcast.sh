#!/usr/bin/env bash
# The Mac download's update feed: the newest version, a delta from each earlier one given, and the
# EdDSA signature over all of it and over the feed itself (docs/updates.md).
#
#     clients/apple/Scripts/appcast.sh --new <dmg> [--old <dmg>]... --url <base> --out <dir> <key
#
#   --new   The .dmg being released, from Scripts/package.sh.
#   --old   An earlier released .dmg, once for each version an installation may update from by delta.
#           One that is on none of them downloads the whole .dmg.
#   --url   Where the new version's files will be served from, without a trailing slash.
#   --out   A directory to create, holding what to publish: appcast.xml, and the deltas beside it.
#
# The private key is read from standard input, so it is in no file, no argument and no log. The feed
# names one version, because every installation updates to the newest one in a single step.
#
# Sparkle's own tools do the work. They come with the framework the app links, so the feed is made
# by the version that will read it.

if [[ ${BASH_VERSION%%.*} -lt 5 ]]; then
  echo "error: ${0##*/} needs bash 5 or newer, and got ${BASH_VERSION:-no bash at all}" >&2
  echo "       macOS ships bash 3.2 as /bin/bash: \`brew install bash\` puts 5 ahead of it" >&2
  exit 1
fi

set -euo pipefail

HERE="$(cd "$(dirname "$0")/.." && pwd)"
fail() { echo "error: $*" >&2; exit 1; }

NEW="" OLD=() URL="" OUT=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --new) NEW="${2:?}" ;;
    --old) OLD+=("${2:?}") ;;
    --url) URL="${2:?}" ;;
    --out) OUT="${2:?}" ;;
    *) fail "unknown option '$1' (want: --new, --old, --url, --out)" ;;
  esac
  shift 2
done
[[ -f "$NEW" && -n "$URL" && -n "$OUT" ]] || fail "--new, --url and --out are all needed."
[[ ! -e "$OUT" ]] || fail "$OUT already exists."

# Where package.sh's archive resolved the Sparkle package.
TOOLS="${SPARKLE_BIN:-$HERE/build/SourcePackages/artifacts/sparkle/Sparkle/bin}"
[[ -x "$TOOLS/generate_appcast" ]] \
  || fail "Sparkle's tools are not in $TOOLS: run Scripts/package.sh first, or set SPARKLE_BIN."

KEY="$(cat)"
[[ -n "$KEY" ]] || fail "no private key on standard input."

WORK="$(mktemp -d)"
trap 'hdiutil detach -quiet "$WORK/mnt" 2>/dev/null || true; rm -rf "$WORK"' EXIT
mkdir -p "$WORK/mnt" "$WORK/updates"
cp "$NEW" "${OLD[@]}" "$WORK/updates/"

hdiutil attach -quiet -nobrowse -readonly -mountpoint "$WORK/mnt" "$NEW"
PLIST="$(find "$WORK/mnt" -maxdepth 3 -path '*.app/Contents/Info.plist' | head -1)"
BUILD="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$PLIST")"
PUBLIC="$(/usr/libexec/PlistBuddy -c 'Print :SUPublicEDKey' "$PLIST")"
hdiutil detach -quiet "$WORK/mnt"

"$TOOLS/generate_appcast" --ed-key-file - --versions "$BUILD" --maximum-deltas "${#OLD[@]}" \
  --download-url-prefix "$URL/" "$WORK/updates" <<<"$KEY"

FEED="$WORK/updates/appcast.xml"
[[ -f "$FEED" ]] || fail "no feed was written."
# An installation refuses all of this in silence, so what it will check is checked here first: the
# feed's own signature, and that the key which made it is the one this build carries.
"$TOOLS/sign_update" --verify --ed-key-file - "$FEED" <<<"$KEY" || fail "the feed's signature does not verify."
python3 -I - "$FEED" "$WORK/updates" "$URL" "$BUILD" "$PUBLIC" <<'PY'
import base64, os, sys, xml.etree.ElementTree as ET

feed, folder, url, build, public = sys.argv[1:]
S = "{http://www.andymatuschak.org/xml-namespaces/sparkle}"
items = ET.parse(feed).getroot().findall("./channel/item")
assert len(items) == 1, f"the feed names {len(items)} versions, not one"
assert items[0].findtext(S + "version") == build, "the feed names another build"
files = items[0].findall(".//enclosure")
assert files, "the feed offers nothing to download"
for file in files:
    name = file.get("url").rsplit("/", 1)[1]
    assert file.get("url") == f"{url}/{name}", f"{file.get('url')} is not under {url}"
    assert file.get(S + "edSignature"), f"{name} is not signed"
    assert int(file.get("length")) == os.path.getsize(os.path.join(folder, name)), f"{name} changed size"
assert len(base64.b64decode(public)) == 32, "the build carries no usable public key"
print(f"    feed: build {build}, {len(files) - 1} delta(s), every file signed")
PY
SIGNATURE="$("$TOOLS/sign_update" -p --ed-key-file - "$NEW" <<<"$KEY")"
swift - "$PUBLIC" "$SIGNATURE" "$NEW" <<'SWIFT' || fail "this key is not the one the build carries (MAILCAL_MAC_UPDATE_KEY), so every installation would refuse the update."
import CryptoKit
import Foundation
let a = CommandLine.arguments
let key = try! Curve25519.Signing.PublicKey(rawRepresentation: Data(base64Encoded: a[1])!)
exit(key.isValidSignature(Data(base64Encoded: a[2])!, for: try! Data(contentsOf: URL(fileURLWithPath: a[3]))) ? 0 : 1)
SWIFT

mkdir -p "$OUT"
cp "$FEED" "$OUT/appcast.xml"
find "$WORK/updates" -maxdepth 1 -name '*.delta' -exec cp {} "$OUT/" \;
echo "==> Ready to publish in $OUT:"
ls -l "$OUT"
