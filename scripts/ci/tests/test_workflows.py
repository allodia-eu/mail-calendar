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
import tempfile
import textwrap
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "dev"))
from bashtools import bash_argv, bash_problem  # noqa: E402

ROOT = Path(__file__).resolve().parents[3]
CI = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
SIMULATOR = (ROOT / ".github/workflows/ios-simulator.yml").read_text(encoding="utf-8")
INTEL = (ROOT / ".github/workflows/intel-mac.yml").read_text(encoding="utf-8")
KACHE = (ROOT / ".github/actions/kache/action.yml").read_text(encoding="utf-8")
KEY_NAMES = ("KACHE_S3_ACCESS_KEY", "KACHE_S3_SECRET_KEY")


def block(text: str, key: str) -> str:
    """The lines indented under a top-level `key:`, without comments and blank lines."""
    body = re.search(rf"^{key}:\n((?:[ \t#].*\n|\n)*)", text, re.MULTILINE)
    assert body, f"no top-level {key}:"
    return "\n".join(
        line for line in body[1].splitlines() if line.strip() and not line.lstrip().startswith("#")
    )


def jobs(text: str) -> dict[str, str]:
    parts = re.split(r"^  (?=[\w-]+:$)", block(text, "jobs"), flags=re.MULTILINE)
    return {part.split(":")[0]: part for part in parts if part.strip()}


def steps(text: str, indent: int) -> list[str]:
    """The steps of one job, or of an action: a list item each, at that indent."""
    return re.split(rf"^ {{{indent}}}- ", text, flags=re.MULTILINE)[1:]


def script(step: str) -> str:
    """A step's `run: |` body, which ends the step."""
    return textwrap.dedent(step.split("run: |\n", 1)[1])


class Workflows(unittest.TestCase):
    def test_ci_ok_waits_for_every_job(self) -> None:
        jobs = set(re.findall(r"^  ([\w-]+):$", block(CI, "jobs"), re.MULTILINE))
        self.assertIn("apple", jobs)
        needs = re.search(r"^  ci-ok:\n(?:    .*\n)*?    needs: \[(.*)\]", CI, re.MULTILINE)
        assert needs, "ci-ok has no needs list"
        self.assertEqual(jobs - {"ci-ok"}, set(re.split(r",\s*", needs[1])))

    def test_the_apple_suites_build_with_the_same_placeholders(self) -> None:
        self.assertIn("MAILCAL_GOOGLE_IOS_CLIENT_ID", block(CI, "env"))
        self.assertEqual(block(CI, "env"), block(SIMULATOR, "env"))
        self.assertEqual(block(CI, "env"), block(INTEL, "env"))

    def test_the_intel_build_runs_for_what_the_simulator_suite_runs_for(self) -> None:
        self.assertEqual(
            block(SIMULATOR, "on").split("schedule:")[0].strip(),
            block(INTEL, "on").split("workflow_dispatch:")[0].strip(),
        )

    def test_kache_comes_after_the_cache_of_the_dependencies(self) -> None:
        """Without that cache every dependency comes from the bucket, which limits requests. After
        kache, `RUSTC_WRAPPER` would be in its key, and every restore would miss."""
        shared = {
            name: job
            for name, job in (jobs(CI) | jobs(SIMULATOR) | jobs(INTEL)).items()
            if "actions/kache" in job
        }
        self.assertGreater(len(shared), 5)
        for name, job in shared.items():
            with self.subTest(job=name):
                self.assertIn("Swatinem/rust-cache@", job)
                self.assertLess(job.index("Swatinem/rust-cache@"), job.index("actions/kache"))

    def test_only_the_kache_step_is_given_the_bucket_key(self) -> None:
        """What another step runs can end up in a public artifact with its environment in it."""
        for path in sorted((ROOT / ".github").rglob("*.yml")):
            text = path.read_text(encoding="utf-8")
            if path.parent.name == "kache" or "KACHE" not in text:
                continue
            found = block(text, "jobs") + block(text, "env")
            for step in steps(block(text, "jobs"), 6):
                if "uses: ./.github/actions/kache\n" in step:
                    for line in ("access-key: ${{ secrets.KACHE_S3_ACCESS_KEY }}",
                                 "secret-key: ${{ secrets.KACHE_S3_SECRET_KEY }}"):
                        self.assertIn(line, step)
                        found = found.replace(line, "", 1)
            with self.subTest(workflow=path.name):
                self.assertNotRegex(found, r"KACHE\w*_(ACCESS|SECRET)_KEY|secrets\.KACHE|toJSON\(secrets")

    def test_the_kache_action_takes_the_key_back(self) -> None:
        """kache-action exports the key to the job, so blanking it has to come last and always."""
        parts = steps(block(KACHE, "runs"), 4)
        last = parts[-1]
        self.assertIn("if: always()", last)
        self.assertEqual(
            script(last).split(),
            ["{", *(word for name in KEY_NAMES for word in ("echo", f"'{name}='")), "}", '>>"$GITHUB_ENV"'],
        )
        uses = [step for step in parts if "uses:" in step]
        self.assertEqual(len(uses), 1, "another action may export the key under other names")

    @unittest.skipIf(bash_problem() != "", bash_problem())
    def test_the_kache_action_writes_the_key_nowhere(self) -> None:
        first = steps(block(KACHE, "runs"), 4)[0]
        with tempfile.TemporaryDirectory() as folder:
            files = {name: Path(folder) / name for name in ("GITHUB_ENV", "GITHUB_OUTPUT", "GITHUB_STEP_SUMMARY")}
            run = Path(folder) / "step.sh"
            run.write_text(script(first), encoding="utf-8", newline="\n")
            result = subprocess.run(
                bash_argv(str(run)),
                check=True,
                capture_output=True,
                text=True,
                env={
                    **os.environ,
                    **{name: str(path) for name, path in files.items()},
                    "GITHUB_REF": "refs/pull/1/merge",
                    "GITHUB_RUN_ID": "1",
                    "ACCESS_KEY": "the-access-key",
                    "SECRET_KEY": "the-secret-key",
                    "KACHE_S3_BUCKET": "bucket",
                    "KACHE_S3_ENDPOINT": "https://bucket.invalid",
                },
            )
            written = "".join(path.read_text(encoding="utf-8") for path in files.values() if path.exists())
        self.assertIn("use=true", written)
        self.assertNotRegex(result.stdout + result.stderr + written, "the-(access|secret)-key")

    @unittest.skipIf(bash_problem() != "", bash_problem())
    def test_the_simulator_ignores_only_what_cannot_reach_the_ios_app(self) -> None:
        push = block(SIMULATOR, "on").split("schedule:")[0]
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
