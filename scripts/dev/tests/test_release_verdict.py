"""Tests for `release_verdict.py`: every way a tag can look green without having been tested."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from release_verdict import NotReleasable, verdict  # noqa: E402

GREEN = {"id": 7, "status": "completed", "conclusion": "success", "html_url": "https://run/7"}
JOBS = [
    {"name": "CI OK", "conclusion": "success"},
    {"name": "iOS simulator / iOS simulator suite", "conclusion": "success"},
    {"name": "Windows client (x64, UI shard 1/3)", "conclusion": "success"},
    {"name": "Windows client (x64, native code, UI shard 1/3)", "conclusion": "success"},
]


def ask(run=GREEN, jobs=JOBS):
    asked = []

    def api(path):
        asked.append(path)
        if "/commits/" in path:
            return {"sha": "a" * 40}
        if path.endswith("per_page=1"):
            return {"workflow_runs": [run] if run else []}
        return {"jobs": jobs}

    return verdict("v1.2.3", "owner/name", api), asked


class Verdict(unittest.TestCase):
    def test_a_green_run_with_the_simulator_clears_the_tag(self) -> None:
        url, asked = ask()
        self.assertEqual(url, "https://run/7")
        # The commit's push to main has a run of its own, which the tag must not be judged by.
        self.assertIn("branch=v1.2.3", asked[1])
        self.assertIn("head_sha=" + "a" * 40, asked[1])

    def test_anything_less_does_not(self) -> None:
        for reason, change in {
            "no run": {"run": None},
            "running": {"run": {**GREEN, "status": "in_progress", "conclusion": None}},
            "failed": {"run": {**GREEN, "conclusion": "failure"}},
            "simulator absent": {"jobs": [JOBS[0], *JOBS[2:]]},
            "native Windows app absent": {"jobs": JOBS[:3]},
            "simulator skipped": {
                "jobs": [JOBS[0], *JOBS[2:], {"name": "iOS simulator", "conclusion": "skipped"}]
            },
            "a release build skipped": {
                "jobs": [*JOBS, {"name": "Linux snap (amd64)", "conclusion": "skipped"}]
            },
        }.items():
            with self.subTest(reason), self.assertRaises(NotReleasable):
                ask(**change)


if __name__ == "__main__":
    unittest.main()
