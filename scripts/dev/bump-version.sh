#!/usr/bin/env bash
# Bump the one app version: write /VERSION and update its committed mirrors in lockstep, then
# verify with the drift guard. Everything else (Android versionCode/name, the Windows assembly
# version + Store package version, the Apple marketing version + build number) is DERIVED from
# /VERSION at build time, so this touches only the source of truth, the two files that cannot read
# it, and the Android versionCode written out for F-Droid's update check. See docs/versioning.md.
#
#     scripts/dev/bump-version.sh 0.3.0
#
# Committing and tagging are left to you on purpose; a `vX.Y.Z` tag is what triggers the Windows
# release workflow (.github/workflows/windows-release.yml), so you tag when you mean to release:
#
#     git commit -am "Bump version to 0.3.0" && git tag v0.3.0

# Bash 5 or newer, like every script in this tree (AGENTS.md, "Building & verifying").
if [[ ${BASH_VERSION%%.*} -lt 5 ]]; then
  echo "error: ${0##*/} needs bash 5 or newer, and got ${BASH_VERSION:-no bash at all}" >&2
  echo "       macOS ships bash 3.2 as /bin/bash: \`brew install bash\` puts 5 ahead of it" >&2
  exit 1
fi

set -euo pipefail

new="${1:-}"
if [[ -z "$new" ]]; then
  echo "usage: scripts/dev/bump-version.sh X.Y.Z" >&2
  exit 2
fi
if [[ ! "$new" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "error: version must be MAJOR.MINOR.PATCH (got '$new')." >&2
  exit 2
fi

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

old="$(tr -d '[:space:]' <VERSION 2>/dev/null || true)"

# 1. The source of truth.
printf '%s\n' "$new" >VERSION

# 2. Cargo.toml [workspace.package] version; the `^version = "…"` line is unique to that section
#    (dependencies use inline `{ version = … }` or the `name = "x"` shorthand, never a line-start
#    `version =`). sed -i.bak works on both BSD (macOS) and GNU sed.
sed -i.bak -E 's/^version = "[0-9]+\.[0-9]+\.[0-9]+"/version = "'"$new"'"/' Cargo.toml && rm -f Cargo.toml.bak

# 3. project.yml MARKETING_VERSION (the `$(MARKETING_VERSION)` Info.plist reference has no
#    colon-space-quote, so this rewrites only the real setting).
sed -i.bak -E 's/(MARKETING_VERSION:[[:space:]]*)"[0-9]+\.[0-9]+\.[0-9]+"/\1"'"$new"'"/' \
  clients/apple/project.yml && rm -f clients/apple/project.yml.bak

# 4. The Android versionCode, written out for F-Droid's update check, which reads a number from a
#    file and cannot compute one. The same formula as app/build.gradle.kts; 10# keeps a part with a
#    leading zero decimal.
IFS=. read -r major minor patch <<<"$new"
printf '%d\n' $((10#$major * 10000000 + 10#$minor * 100000 + 10#$patch * 1000)) \
  >clients/android/version-code
# 5. Cargo.lock records a version for every workspace member, so bumping Cargo.toml without it
#    leaves the two disagreeing. Nothing notices until a build passes `--locked`, which refuses to
#    update the lock and stops with "cannot update the lock file". The only build that does is the
#    Flatpak, and it only runs on a tag, so the failure appears at the release and nowhere before it.
#
#    `--workspace` restricts the update to our own crates: an external dependency is not what
#    changed, and a release is the wrong moment to pick up new ones.
cargo update --workspace --offline --quiet 2>/dev/null ||
  cargo update --workspace --quiet ||
  { echo "bump-version.sh: could not refresh Cargo.lock; a --locked build will fail" >&2; exit 1; }

# 6. Prove it.
cargo xtask check-version-sync

echo "Bumped ${old:-<none>} -> $new. Review 'git diff', then commit and tag (e.g. git tag v$new) when releasing."
