"""Rules the workflows have to keep that no run of them would report.

Each is an agreement between two places in the YAML, or between the YAML and `changed-areas.sh`, and
breaking one leaves CI green: a job missing from `CI OK` fails unseen, a path wrongly excluded skips
the iOS suite.

Read as text, because the standard library has no YAML parser and these checks install nothing.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "dev"))
from bashtools import bash_argv, bash_problem  # noqa: E402

ROOT = Path(__file__).resolve().parents[3]
CI = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
SIMULATOR = (ROOT / ".github/workflows/ios-simulator.yml").read_text(encoding="utf-8")


def block(text: str, key: str) -> str:
    """The lines indented under a top-level `key:`, without comments and blank lines."""
    body = re.search(rf"^{key}:\n((?:[ \t#].*\n|\n)*)", text, re.MULTILINE)
    assert body, f"no top-level {key}:"
    return "\n".join(
        line for line in body[1].splitlines() if line.strip() and not line.lstrip().startswith("#")
    )


class Workflows(unittest.TestCase):
    def test_ci_ok_waits_for_every_job(self) -> None:
        jobs = set(re.findall(r"^  ([\w-]+):$", block(CI, "jobs"), re.MULTILINE))
        self.assertIn("apple", jobs)
        needs = re.search(r"^  ci-ok:\n(?:    .*\n)*?    needs: \[(.*)\]", CI, re.MULTILINE)
        assert needs, "ci-ok has no needs list"
        self.assertEqual(jobs - {"ci-ok"}, set(re.split(r",\s*", needs[1])))

    def test_the_simulator_builds_with_the_same_placeholders(self) -> None:
        self.assertIn("MAILCAL_GOOGLE_IOS_CLIENT_ID", block(CI, "env"))
        self.assertEqual(block(CI, "env"), block(SIMULATOR, "env"))

    def test_kache_comes_after_the_cache_of_the_dependencies(self) -> None:
        """Before it, `RUSTC_WRAPPER` would be in that cache's key, and every restore would miss."""
        every = f"{block(CI, 'jobs')}\n{block(SIMULATOR, 'jobs')}"
        jobs = re.split(r"^  (?=[\w-]+:$)", every, flags=re.MULTILINE)
        both = [job for job in jobs if "Swatinem/rust-cache@" in job and "actions/kache" in job]
        self.assertGreater(len(both), 5)
        for job in both:
            with self.subTest(job=job.split(":")[0]):
                self.assertLess(job.index("Swatinem/rust-cache@"), job.index("actions/kache"))

    @unittest.skipIf(bash_problem() != "", bash_problem())
    def test_the_simulator_ignores_only_what_cannot_reach_the_ios_app(self) -> None:
        push = block(SIMULATOR, "on").split("pull_request:")[0]
        excluded = re.findall(r"- '!(.+)'", push)
        self.assertIn("docs/**", excluded)
        for pattern in excluded:
            path = pattern.replace("**/*", "any/file").replace("**", "any/file")
            with self.subTest(pattern=pattern):
                result = subprocess.run(
                    bash_argv(str(ROOT / "scripts/ci/changed-areas.sh"), "--files", "-"),
                    check=True,
                    capture_output=True,
                    text=True,
                    input=f"{path}\n",
                    env={**os.environ, "FORCE_AREAS": "", "GITHUB_OUTPUT": "", "GITHUB_STEP_SUMMARY": ""},
                )
                self.assertRegex(result.stdout, r"apple\s+false")


if __name__ == "__main__":
    unittest.main()
