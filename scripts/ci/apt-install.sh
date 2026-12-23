#!/usr/bin/env bash
# Install packages on a CI runner, giving up early on a slow mirror and asking again.
#
#   scripts/ci/apt-install.sh pkg-config libgtk-4-dev …
#
# A runner's image lists several Ubuntu mirrors and apt asks the first: Azure's on most runners,
# EC2's on some. Now and then that one serves a runner at some 60 kB/s: the 80 to 95 MB the Linux
# jobs need take 2 seconds on a good day and over 20 minutes on such a one. apt sees data arriving
# and never gives up, so each download gets a limit here. What a cut-off try has fetched stays in
# apt's cache and the next one goes on from there, at the next mirror in the list.
#
# Only the index and the downloads have a limit here. Installing reads the disk alone, and dpkg
# stopped halfway leaves a system nothing can be installed on.
#
# Env, for the tests: APT_TRY_SECONDS (90), APT_TRIES (3), APT_MIRRORS and APT_SOURCES (the image's
# mirror list and Ubuntu's own source file).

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
SOURCES="${APT_SOURCES:-/etc/apt/sources.list.d/ubuntu.sources}"

[[ $# -gt 0 ]] || { echo "usage: ${0##*/} <package>…" >&2; exit 2; }

# `Error-Mode=any` because `update` otherwise ends in success when it could fetch no index at all,
# and the downloads after it fail for a reason that was never reported.
OPTIONS=(-o Acquire::Retries=3 -o Acquire::http::Timeout=20 -o APT::Update::Error-Mode=any)
# Ubuntu's archive alone, where the image says which file that is. It lists other vendors' too, none
# of which hold anything installed here, and with the line above one of theirs being down would
# fail the job.
if [[ -f "$SOURCES" ]]; then
  OPTIONS+=(-o "Dir::Etc::SourceList=$SOURCES" -o Dir::Etc::SourceParts=/dev/null
    -o APT::Get::List-Cleanup=0)
fi

# Never the last one: with one mirror left, that is the mirror there is.
drop_first_mirror() {
  local lines
  [[ -f "$MIRRORS" ]] || return 0
  mapfile -t lines < <(grep -nE '^[[:space:]]*[^#[:space:]]' "$MIRRORS" | cut -d: -f1)
  if ((${#lines[@]} > 1)); then
    sudo sed -i "${lines[0]}d" "$MIRRORS"
  fi
}

# `timeout` inside `sudo`: outside it, it could not signal a process root owns.
bounded() {
  sudo timeout --kill-after=10 "$SECONDS_PER_TRY" apt-get "${OPTIONS[@]}" "$@"
}

try() {
  local n
  for ((n = 1; n <= TRIES; n++)); do
    if bounded "$@"; then return 0; fi
    echo "::warning::apt-get $1 failed or ran past ${SECONDS_PER_TRY}s (try $n of $TRIES)"
    drop_first_mirror
    # The next mirror's own index, before its packages: the two can be a publication apart. Without
    # it the next try still has the index it had.
    if [[ "$1" != update ]] && ((n < TRIES)); then bounded update || true; fi
  done
  echo "::error::apt-get $1 did not succeed in $TRIES tries" >&2
  return 1
}

try update
try install --yes --download-only "$@"
sudo apt-get "${OPTIONS[@]}" install --yes "$@"
