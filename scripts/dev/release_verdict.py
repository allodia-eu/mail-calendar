#!/usr/bin/env python3
"""Say whether a release tag may be built: its own CI run is green, the iOS simulator suite included.

    scripts/dev/release_verdict.py v1.2.3

Exits 0 when it may and 1 when it may not, saying why. Run it before anything is packaged from the
tag (docs/versioning.md, "Cutting a release").

The run asked about is the one the *tag* started. The same commit has a run from its push to `main`
too, and that one builds no release variant and boots no simulator, so a green tick on the commit is
not this answer.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys

DEFAULT_REPOSITORY = "allodia-eu/mail-calendar"

# The jobs a release rests on, by the start of their names. `CI OK` counts a skipped job as passed,
# which is right for a pull request and would let a tag through that never ran the suite.
REQUIRED = ("CI OK", "iOS simulator")


class NotReleasable(Exception):
    """Why no release may be made from the tag yet."""


def gh_api(path):
    result = subprocess.run(["gh", "api", path], capture_output=True, text=True)
    if result.returncode:
        raise NotReleasable("could not ask GitHub: {}".format(result.stderr.strip()))
    return json.loads(result.stdout)


def verdict(tag, repository, api=gh_api):
    """The URL of the green run that clears `tag`, or `NotReleasable`."""
    base = "repos/{}".format(repository)
    sha = api("{}/commits/refs/tags/{}".format(base, tag))["sha"]
    runs = api(
        "{}/actions/workflows/ci.yml/runs?event=push&branch={}&head_sha={}&per_page=1".format(
            base, tag, sha
        )
    )["workflow_runs"]
    if not runs:
        raise NotReleasable("no CI run for {} at {}: was the tag pushed?".format(tag, sha[:9]))
    run = runs[0]
    if run["status"] != "completed":
        raise NotReleasable("CI is still running: {}".format(run["html_url"]))
    if run["conclusion"] != "success":
        raise NotReleasable("CI ended in {}: {}".format(run["conclusion"], run["html_url"]))
    jobs = api("{}/actions/runs/{}/jobs?filter=latest&per_page=100".format(base, run["id"]))["jobs"]
    for name in REQUIRED:
        results = [job["conclusion"] for job in jobs if job["name"].startswith(name)]
        if not results or any(result != "success" for result in results):
            raise NotReleasable(
                "{} did not run to success ({}): {}".format(
                    name, ", ".join(map(str, results)) or "absent", run["html_url"]
                )
            )
    return run["html_url"]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("tag", help="the release tag, vX.Y.Z")
    parser.add_argument("--repo", default=DEFAULT_REPOSITORY, help="owner/name on GitHub")
    args = parser.parse_args(argv)
    try:
        url = verdict(args.tag, args.repo)
    except NotReleasable as error:
        print("{} may not be released: {}".format(args.tag, error), file=sys.stderr)
        return 1
    print("{} may be released: {}".format(args.tag, url))
    return 0


if __name__ == "__main__":
    sys.exit(main())
