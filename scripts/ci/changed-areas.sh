#!/usr/bin/env bash
# Decide which CI areas a change set can possibly affect, so the expensive per-platform jobs run
# only when something they actually build has moved.
#
# Why a script instead of `on.<event>.paths`: a path-filtered workflow is *skipped*, which reports
# no status at all (and would hang a required check), and the mapping is not a plain path prefix,
# the Rust core and the shared l10n catalog feed every client, so one directory fans out to several
# areas. This runs once in a cheap Linux job; each expensive job gates on its output.
#
# Fail-open by design: a path this script does not recognise turns on EVERY area. A new top-level
# directory therefore over-builds rather than silently skipping its gate.
#
# Usage:
#   changed-areas.sh              # resolve the change set from the GitHub event, write $GITHUB_OUTPUT
#   changed-areas.sh --files -    # classify a newline-separated path list on stdin (local/testing)
#
# Env:
#   FORCE_AREAS   "all", or a comma-separated subset of rust,apple,windows,android,linux. Skips
#                 detection entirely; the manual-dispatch escape hatch for a trigger that missed
#                 a build.

# Bash 5 or newer, like every script in this tree (AGENTS.md, "Building & verifying").
if [[ ${BASH_VERSION%%.*} -lt 5 ]]; then
  echo "error: ${0##*/} needs bash 5 or newer, and got ${BASH_VERSION:-no bash at all}" >&2
  echo "       macOS ships bash 3.2 as /bin/bash: \`brew install bash\` puts 5 ahead of it" >&2
  exit 1
fi

set -euo pipefail

rust=false
apple=false
windows=false
android=false
linux=false

enable_all() {
  rust=true
  apple=true
  windows=true
  android=true
  linux=true
}

enable() {
  case "$1" in
    all) enable_all ;;
    rust) rust=true ;;
    apple) apple=true ;;
    windows) windows=true ;;
    android) android=true ;;
    linux) linux=true ;;
    *)
      echo "changed-areas: unknown area '$1' (want: all, rust, apple, windows, android, linux)" >&2
      exit 2
      ;;
  esac
}

# Map each changed path onto the areas it can break. The first matching pattern wins, so the
# "no CI impact" arms come before the directory arms they overlap; a clients/apple/README.md is
# documentation, not an Apple build input.
classify() {
  local path
  while IFS= read -r path; do
    [[ -n "$path" ]] || continue
    case "$path" in
      # Prose that a test reads: mailcal-oauth holds the scopes this contract lists to the ones it
      # asks for.
      docs/provider-oauth.md) rust=true ;;
      # Prose, agent guidance, submodule pointers: nothing is compiled from these.
      *.md | .gitignore | .gitmodules | docs/* | .agents/* | .claude/*) ;;
      # Renovate's own config decides when dependency PRs are opened; nothing builds from it. The
      # PRs it opens are classified by the manifests they touch, like any other change.
      renovate.json) ;;
      # The headless compositor the Linux job's widget tests run on: the job starts it through
      # these, so a change to them is a change to that job, not to a script run by hand.
      scripts/dev/with-headless-session.sh | scripts/dev/linux_session.sh) linux=true ;;
      # What those two source, and so do the Apple job with its build scripts, and the Rust jobs'
      # live and native-fault suites. lib.sh sources brand.sh in turn.
      scripts/dev/lib.sh | scripts/dev/brand.sh)
        rust=true
        apple=true
        linux=true
        ;;
      # Run by the Apple build and by its UI suite: the check that the committed editor bundle is
      # current, and the switch for the simulator's on-screen keyboard.
      scripts/dev/composer-bundle.sh | scripts/dev/sim-keyboard.swift) apple=true ;;
      # Runs the live suites in the Rust job, and a live test calls it to deliver a message.
      scripts/dev/harness.sh) rust=true ;;
      # The other dev harness scripts are run by hand; nothing here is a *platform build* input, so
      # no area is turned on. Their own unit tests are not skipped by that: the `dev-scripts` job is
      # ungated and runs on every push, precisely because this arm would otherwise mean a change
      # to the helpers ran no test at all.
      scripts/dev/*) ;;
      # Brand source art. Nothing is derived from it at build time; each client's copy is
      # committed, and `scripts/dev/brand-icons.sh` / `brand-welcome.sh` are run by hand when a
      # source changes. So a change here compiles nothing; it is the *derived* files under clients/
      # that trigger a build. Only the art: `branding/*.env` carries the application id, which every
      # client builds against, and falls through to the catch-all that turns on everything.
      branding/*.png) ;;
      # Files under one area that another area's tests read, before the directories they are in. The
      # editor's fixtures are read by its own suite, which always runs, and by mailcal-composer and
      # mailcal-app; they are not in the bundle.
      clients/composer/tests/fixtures/*) rust=true ;;
      clients/android/app/src/main/res/xml/data_extraction_rules.xml)
        rust=true
        android=true
        ;;
      docker/stalwart/seed/mail/04-attachment.eml)
        rust=true
        linux=true
        ;;
      # The Android job runs the client's JVM unit suite (Robolectric + Compose), no emulator.
      clients/android/*) android=true ;;
      clients/apple/*) apple=true ;;
      clients/windows/*) windows=true ;;
      clients/linux/*) linux=true ;;
      # The rich-composer editor is bundled into the existing full clients; Linux included, which
      # compiles `editor.html` into the binary with `include_str!` and so must rebuild with it.
      clients/composer/*)
        apple=true
        windows=true
        android=true
        linux=true
        ;;
      # Every native client generates its localised strings from the shared inlang catalog, and
      # tests in mailcal-bindings and mailcal-l10n read it.
      messages/* | project.inlang/*) enable_all ;;
      # The seeded Stalwart server the gated JMAP live test runs against.
      docker/*) rust=true ;;
      # The nightly rustfmt pin. Its only readers are the `lint` job's fmt step and
      # `cargo xtask gate`; nothing is compiled from it, so a bump needs the Rust area rather
      # than a six-job fan-out. Reformatting it causes lands as crates/* edits, which fan out
      # below.
      rust-nightly.toml) rust=true ;;
      # The task runner. Nothing is compiled from it into a client, and the always-run `checks`
      # job builds and runs it whatever this says; what the Rust area adds is `cargo test
      # --workspace`, which is where its own suite lives. Without this arm it falls to the
      # catch-all below and turns on six client builds to test a check.
      xtask/*) rust=true ;;
      # The headless bench. No client links it and `cargo test --workspace` builds it; like the task
      # runner, it would otherwise turn on every client build.
      crates/mailcal-bench/*) rust=true ;;
      # The .NET SDK's settings for every `dotnet` command under the repository: the SDK it pins
      # and the test runner the Windows client's two test projects need. Only the Windows job runs
      # dotnet.
      global.json) windows=true ;;
      # The core, its lockfile and its toolchain pin are compiled into every client, so they fan
      # out to everything. /VERSION is embedded by every client (docs/versioning.md), so it does too.
      crates/* | Cargo.toml | Cargo.lock | rustfmt.toml | rust-toolchain.toml | VERSION) enable_all ;;
      # Anything unrecognised; including .github/ and scripts/ci/ itself: build everything.
      *) enable_all ;;
    esac
  done
}

# Resolve the change set from the event payload rather than from git, so the checkout can stay
# shallow. Prints one path per line; a non-zero exit means "cannot tell", and the caller fails open.
changed_files() {
  local before green
  # A tag builds everything, a tag that was moved included: its `before` names a commit, and an
  # earlier green run of the same tag would otherwise leave out the release builds.
  [[ "${GITHUB_REF:-}" == refs/tags/* ]] && return 1
  case "${GITHUB_EVENT_NAME:-}" in
    pull_request | pull_request_target)
      gh api --paginate \
        "repos/$GITHUB_REPOSITORY/pulls/$(jq -r '.pull_request.number' "$GITHUB_EVENT_PATH")/files" \
        --jq '.[].filename'
      ;;
    push)
      before=$(jq -r '.before' "$GITHUB_EVENT_PATH")
      # An all-zero `before` means the branch was just created; there is no diff base.
      [[ "$before" =~ ^0+$ ]] && return 1
      # Everything since the last push that ended green, not since the last push. A run waiting
      # behind another is replaced when a newer push arrives, and a failed one has proved nothing,
      # so either's changes are still untested and are this run's to test.
      green=$(gh api \
        "repos/$GITHUB_REPOSITORY/actions/workflows/ci.yml/runs?branch=$GITHUB_REF_NAME&event=push&status=success&per_page=1" \
        --jq '.workflow_runs[0].head_sha // empty') || return 1
      [[ -n "$green" ]] || return 1
      # Only a comparison that runs forward lists what this push adds. After a force push, or when
      # an old run is started again, it lists something else or nothing.
      gh api "repos/$GITHUB_REPOSITORY/compare/$green...$GITHUB_SHA" \
        --jq 'if .status == "ahead" then .files[]?.filename else error("not ahead") end'
      ;;
    *) return 1 ;;
  esac
}

files=
reason=

if [[ "${1:-}" == "--files" ]]; then
  files=$(cat -- "${2:--}")
elif [[ -n "${FORCE_AREAS:-}" ]]; then
  for area in ${FORCE_AREAS//,/ }; do enable "$area"; done
  reason="forced via FORCE_AREAS=$FORCE_AREAS"
elif ! files=$(changed_files); then
  enable_all
  reason="could not resolve the change set for '${GITHUB_EVENT_NAME:-?}'"
fi

if [[ -z "$reason" ]]; then
  count=0
  [[ -n "$files" ]] && count=$(printf '%s\n' "$files" | wc -l | tr -d ' ')
  if ((count == 0)); then
    enable_all
    reason="empty change set"
  # The compare API caps at 300 files and the pulls API at 3000, with no truncation flag. At that
  # size the change is sweeping anyway, so stop guessing and build everything.
  elif ((count >= 300)); then
    enable_all
    reason="$count files changed (at the API cap)"
  else
    classify <<<"$files"
    reason="$count file(s) changed"
  fi
fi

echo "changed-areas: $reason"
printf '  %-8s%s\n' rust "$rust" apple "$apple" windows "$windows" android "$android" linux "$linux"

if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
  printf 'rust=%s\napple=%s\nwindows=%s\nandroid=%s\nlinux=%s\n' \
    "$rust" "$apple" "$windows" "$android" "$linux" >>"$GITHUB_OUTPUT"
fi
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  printf '### Changed areas\n\n%s\n\n| area | build |\n|---|---|\n| rust | %s |\n| apple | %s |\n| windows | %s |\n| android | %s |\n| linux | %s |\n' \
    "$reason" "$rust" "$apple" "$windows" "$android" "$linux" >>"$GITHUB_STEP_SUMMARY"
fi
