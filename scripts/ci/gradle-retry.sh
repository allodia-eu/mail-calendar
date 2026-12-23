#!/usr/bin/env bash
# Run Gradle, and again when it could not download a plugin.
#
#   scripts/ci/gradle-retry.sh --no-daemon :app:test      # from clients/android
#
# Gradle resolves its plugins before it configures anything, and a repository that refuses one
# answer fails the build in 20 seconds with nothing compiled. That failure alone is retried, after a
# pause. Any other, a failing test above all, is the answer and is passed on as it came: a retry
# there would hide a flaky test.
#
# Env: GRADLE_RETRY_PAUSE (15), for the tests.

# Bash 5 or newer, like every script in this tree (AGENTS.md, "Building & verifying").
if [[ ${BASH_VERSION%%.*} -lt 5 ]]; then
  echo "error: ${0##*/} needs bash 5 or newer, and got ${BASH_VERSION:-no bash at all}" >&2
  echo "       macOS ships bash 3.2 as /bin/bash: \`brew install bash\` puts 5 ahead of it" >&2
  exit 1
fi

set -euo pipefail

TRIES=3
log="$(mktemp)"
trap 'rm -f "$log"' EXIT

for ((n = 1; ; n++)); do
  status=0
  ./gradlew "$@" 2>&1 | tee "$log" || status=$?
  if ((status == 0 || n == TRIES)) ||
    ! grep -qE '^Plugin \[id: .*\] was not found in any of the following sources' "$log"; then
    exit "$status"
  fi
  echo "::warning::Gradle could not download a plugin (try $n of $TRIES)"
  sleep "${GRADLE_RETRY_PAUSE:-15}"
done
