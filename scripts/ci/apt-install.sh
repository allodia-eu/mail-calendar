#!/usr/bin/env bash
# Install packages on a CI runner, giving up early on a slow mirror and asking again.
#
#   scripts/ci/apt-install.sh pkg-config libgtk-4-dev …
#
# A runner's image points apt at Azure's Ubuntu mirror. Now and then that mirror serves one runner at
# some 60 kB/s: the 80 to 95 MB the Linux jobs need take 2 seconds on a good day and over 20 minutes
# on such a one. apt sees data arriving and never gives up, so each download gets a limit here. What
# a cut-off try has fetched stays in apt's cache and the next one goes on from there. From the second
# try on it goes past Azure's mirror to the next in the image's own list.
#
# Only the index and the downloads are ever cut off. Installing reads the disk alone, and dpkg
# stopped halfway leaves a system nothing can be installed on.
#
# Env: APT_TRY_SECONDS (90), APT_TRIES (3) and APT_MIRRORS (the image's list), for the tests.

# Bash 5 or newer, like every script in this tree (AGENTS.md, "Building & verifying").
if [[ ${BASH_VERSION%%.*} -lt 5 ]]; then
  echo "error: ${0##*/} needs bash 5 or newer, and got ${BASH_VERSION:-no bash at all}" >&2
  echo "       macOS ships bash 3.2 as /bin/bash: \`brew install bash\` puts 5 ahead of it" >&2
  exit 1
fi

set -euo pipefail

SECONDS_PER_TRY="${APT_TRY_SECONDS:-90}"
TRIES="${APT_TRIES:-3}"
MIRRORS="${APT_MIRRORS:-/etc/apt/apt-mirrors.txt}"

[[ $# -gt 0 ]] || { echo "usage: ${0##*/} <package>…" >&2; exit 2; }

# The image's list names several mirrors in order. Never emptied: with one line left, that is the
# mirror there is.
skip_azure_mirror() {
  if [[ -f "$MIRRORS" ]] && grep -v 'azure\.' "$MIRRORS" | grep -q '[^[:space:]]'; then
    sudo sed -i '/azure\./d' "$MIRRORS"
  fi
}

try() {
  local n
  for ((n = 1; n <= TRIES; n++)); do
    # `timeout` inside `sudo`: outside it, it could not signal a process root owns.
    if sudo timeout --kill-after=10 "$SECONDS_PER_TRY" \
      apt-get -o Acquire::Retries=3 -o Acquire::http::Timeout=20 "$@"; then
      return 0
    fi
    echo "::warning::apt-get $1 failed or ran past ${SECONDS_PER_TRY}s (try $n of $TRIES)"
    skip_azure_mirror
  done
  echo "::error::apt-get $1 did not succeed in $TRIES tries" >&2
  return 1
}

try update
try install --yes --download-only "$@"
sudo apt-get install --yes "$@"
