"""Tests for `changed-areas.sh`.

The tag case is the one that matters. The Android and Linux **release** builds are gated on a `v*`
tag, so they only ever run if a tag push turns those areas on. Nothing else in CI would notice if
that stopped being true: the jobs would skip, a skipped job reports no status, `ci-ok` counts
`skipped` as success, and the tag would go out green having built no release variant at all.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

# An absolute path to Git Bash on Windows: a bare "bash" resolves through CreateProcess,
# which searches System32 -- WSL's launcher -- before PATH. See bashtools.
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "dev"))
from bashtools import bash_argv, bash_problem  # noqa: E402

SCRIPT = Path(__file__).resolve().parents[1] / "changed-areas.sh"

AREAS = ("rust", "apple", "windows", "android", "linux")
ZERO_SHA = "0" * 40
ROOT = SCRIPT.parents[2]


def github(status: str | None) -> str:
    """A stand-in for `gh` that knows a last green run and compares it as `status`, or fails to.
    It runs the caller's own `--jq` filter over its answers."""
    runs = json.dumps({"workflow_runs": [{"head_sha": "green"}]})
    files = [{"filename": "clients/windows/a.cs"}, {"filename": "docs/b.md"}]
    comparison = json.dumps({"status": status, "files": files}) if status else ""
    return "\n".join(
        (
            'case "$2" in',
            f"  */ci.yml/runs*branch=*event=push*status=success*) answer='{runs}' ;;",
            f"  */compare/green...deadbeef) answer='{comparison}' ;;",
            "esac",
            '[[ -n "$answer" ]] || exit 1',
            'jq -r "$4" <<<"$answer"',
        )
    )


def classify(path: str) -> set[str]:
    """The areas a change to one path turns on."""
    result = subprocess.run(
        bash_argv(str(SCRIPT), "--files", "-"),
        check=True,
        capture_output=True,
        text=True,
        input=f"{path}\n",
        env={**os.environ, "FORCE_AREAS": ""},
    )
    return set(re.findall(r"^  (\w+)\s+true$", result.stdout, re.MULTILINE))


def run(
    event: dict[str, object], gh: str = "exit 1", ref: str = "refs/heads/main"
) -> dict[str, str]:
    """Run the script on a push event, with `gh` as the body of a stand-in for the GitHub CLI;
    return its `GITHUB_OUTPUT` map."""
    with tempfile.TemporaryDirectory() as tmp:
        event_path = Path(tmp) / "event.json"
        event_path.write_text(json.dumps(event), encoding="utf-8")
        output_path = Path(tmp) / "output.txt"
        output_path.touch()
        fake = Path(tmp) / "gh"
        fake.write_text(f"#!/usr/bin/env bash\n{gh}\n", encoding="utf-8")
        fake.chmod(0o755)
        subprocess.run(
            bash_argv(str(SCRIPT)),
            check=True,
            capture_output=True,
            env={
                **os.environ,
                "PATH": f"{tmp}{os.pathsep}{os.environ['PATH']}",
                "GITHUB_EVENT_NAME": "push",
                "GITHUB_REF": ref,
                "GITHUB_REF_NAME": ref.split("/", 2)[2],
                "GITHUB_EVENT_PATH": str(event_path),
                "GITHUB_REPOSITORY": "example-org/example-repo",
                "GITHUB_SHA": "deadbeef",
                "GITHUB_OUTPUT": str(output_path),
                # Never inherit a forced set from the surrounding CI run.
                "FORCE_AREAS": "",
            },
        )
        text = output_path.read_text(encoding="utf-8")
    return dict(line.split("=", 1) for line in text.splitlines() if "=" in line)


@unittest.skipIf(bash_problem() != "", bash_problem())
class ChangedAreas(unittest.TestCase):
    def test_a_tag_push_builds_every_area(self) -> None:
        """A newly created ref has an all-zero `before`, so there is no diff base to resolve."""
        areas = run({"before": ZERO_SHA})
        for area in AREAS:
            self.assertEqual(
                areas.get(area),
                "true",
                f"a tag push must build {area}; the release builds are gated on it",
            )

    @unittest.skipIf(sys.platform == "win32", "PATH does not find the stand-in for gh")
    def test_a_push_covers_everything_since_the_last_green_one(self) -> None:
        """Two pushes ago is where this one starts, when the one between was replaced or failed."""
        areas = run({"before": "1" * 40}, github(status="ahead"))
        self.assertEqual({area for area in AREAS if areas[area] == "true"}, {"windows"})

    @unittest.skipIf(sys.platform == "win32", "PATH does not find the stand-in for gh")
    def test_a_push_that_cannot_be_compared_builds_everything(self) -> None:
        for reason, gh in {
            "no answer about the last green run": "exit 1",
            "no green run": "exit 0",
            "the comparison fails": github(status=None),
            "history was rewritten": github(status="diverged"),
            "an old run started again": github(status="behind"),
        }.items():
            with self.subTest(reason):
                areas = run({"before": "1" * 40}, gh)
                self.assertEqual({areas[area] for area in AREAS}, {"true"})

    @unittest.skipIf(sys.platform == "win32", "PATH does not find the stand-in for gh")
    def test_a_moved_tag_builds_everything(self) -> None:
        """Its `before` is a commit, and the tag may have a green run from where it was."""
        areas = run({"before": "1" * 40}, github(status="ahead"), ref="refs/tags/v1.2.3")
        self.assertEqual({areas[area] for area in AREAS}, {"true"})

    def test_forced_areas_still_win(self) -> None:
        """The manual-dispatch escape hatch bypasses detection entirely."""
        with tempfile.TemporaryDirectory() as tmp:
            event_path = Path(tmp) / "event.json"
            event_path.write_text("{}", encoding="utf-8")
            output_path = Path(tmp) / "output.txt"
            output_path.touch()
            subprocess.run(
                bash_argv(str(SCRIPT)),
                check=True,
                capture_output=True,
                env={
                    **os.environ,
                    "GITHUB_EVENT_NAME": "workflow_dispatch",
                    "GITHUB_EVENT_PATH": str(event_path),
                    "GITHUB_OUTPUT": str(output_path),
                    "FORCE_AREAS": "linux",
                },
            )
            areas = dict(
                line.split("=", 1)
                for line in output_path.read_text(encoding="utf-8").splitlines()
                if "=" in line
            )
        self.assertEqual(areas.get("linux"), "true")
        self.assertEqual(areas.get("apple"), "false")

    def test_a_docs_only_change_builds_nothing(self) -> None:
        """The property the whole `changes` job exists for, via the `--files` entry point."""
        result = subprocess.run(
            bash_argv(str(SCRIPT), "--files", "-"),
            check=True,
            capture_output=True,
            text=True,
            input="docs/mcp.md\nREADME.md\n",
            env={**os.environ, "FORCE_AREAS": ""},
        )
        for area in AREAS:
            self.assertRegex(result.stdout, rf"{area}\s+false")

    def test_the_renovate_config_builds_nothing(self) -> None:
        """A root file the fail-open arm would otherwise send through all six jobs, macOS at 10x."""
        result = subprocess.run(
            bash_argv(str(SCRIPT), "--files", "-"),
            check=True,
            capture_output=True,
            text=True,
            input="renovate.json\n",
            env={**os.environ, "FORCE_AREAS": ""},
        )
        for area in AREAS:
            self.assertRegex(result.stdout, rf"{area}\s+false")

    def test_the_nightly_rustfmt_pin_builds_only_rust(self) -> None:
        """Renovate bumps this monthly; the fail-open arm would spend all six jobs on a fmt pin."""
        result = subprocess.run(
            bash_argv(str(SCRIPT), "--files", "-"),
            check=True,
            capture_output=True,
            text=True,
            input="rust-nightly.toml\n",
            env={**os.environ, "FORCE_AREAS": ""},
        )
        self.assertRegex(result.stdout, r"rust\s+true")
        for area in AREAS:
            if area != "rust":
                self.assertRegex(result.stdout, rf"{area}\s+false")

    def test_the_bench_builds_only_rust(self) -> None:
        """No client links it, so the core's own arm must not claim it first."""
        self.assertEqual(classify("crates/mailcal-bench/src/cells.rs"), {"rust"})
        self.assertEqual(classify("crates/mailcal-app/src/lib.rs"), set(AREAS))

    def test_a_file_a_job_reads_builds_what_reads_it(self) -> None:
        """Paths whose directory builds nothing, or not enough, but which one job runs or reads."""
        for path, expected in (
            ("scripts/dev/linux_session.sh", {"linux"}),
            ("scripts/dev/with-headless-session.sh", {"linux"}),
            ("scripts/dev/lib.sh", {"rust", "apple", "linux"}),
            ("scripts/dev/brand.sh", {"rust", "apple", "linux"}),
            ("scripts/dev/harness.sh", {"rust"}),
            ("scripts/dev/composer-bundle.sh", {"apple"}),
            ("scripts/dev/sim-keyboard.swift", {"apple"}),
            ("scripts/dev/showcase.sh", set()),
            ("clients/composer/tests/fixtures/interop/android.eml", {"rust"}),
            ("clients/composer/tests/history.test.ts", {"apple", "windows", "android", "linux"}),
            ("docs/provider-oauth.md", {"rust"}),
            ("docs/mail-oauth.md", set()),
            ("messages/en.json", set(AREAS)),
        ):
            with self.subTest(path=path):
                self.assertEqual(classify(path), expected)

    def test_a_file_a_crate_reads_builds_that_crate(self) -> None:
        """A crate reaches out of itself into directories no Rust job is named for, when it compiles
        (`include_str!`) and when a test runs (a path from `CARGO_MANIFEST_DIR`).

        Both are found by how they are written: a path put together some other way is not seen."""
        read: dict[tuple[str, str], str] = {}
        for crate in [*ROOT.glob("crates/*"), ROOT / "clients/linux"]:
            area = "rust" if crate.parent.name == "crates" else "linux"
            for source in crate.rglob("*.rs"):
                text = source.read_text(encoding="utf-8")
                paths = [
                    source.parent / path
                    for path in re.findall(r'include_(?:str|bytes)!\("(\.\./[^"]+)"\)', text)
                ]
                if "CARGO_MANIFEST_DIR" in text:
                    paths += [
                        crate / "../.." / path.replace("{locale}", "en")
                        for path in re.findall(r'"(?:\{\})?/?\.\./\.\./([^"]+)"', text)
                    ]
                for path in paths:
                    path = path.resolve()
                    # A fixture directory stands for the files in it. What does not exist is a path
                    # in some test's data.
                    if path.is_dir():
                        path /= "any-file"
                    elif not path.exists():
                        continue
                    if not path.is_relative_to(crate):
                        read[path.relative_to(ROOT).as_posix(), area] = source.name
        for known in (
            ("messages/en.json", "rust"),
            ("clients/composer/tests/fixtures/any-file", "rust"),
            ("docker/stalwart/seed/mail/04-attachment.eml", "linux"),
            ("clients/android/app/src/main/res/xml/data_extraction_rules.xml", "rust"),
        ):
            self.assertIn(known, read)
        for (path, area), source in read.items():
            with self.subTest(path=path, source=source):
                self.assertIn(area, classify(path))

    def test_the_dotnet_settings_build_only_windows(self) -> None:
        """Only the Windows job runs dotnet, so the SDK's settings need no other client's build."""
        result = subprocess.run(
            bash_argv(str(SCRIPT), "--files", "-"),
            check=True,
            capture_output=True,
            text=True,
            input="global.json\n",
            env={**os.environ, "FORCE_AREAS": ""},
        )
        self.assertRegex(result.stdout, r"windows\s+true")
        for area in AREAS:
            if area != "windows":
                self.assertRegex(result.stdout, rf"{area}\s+false")


if __name__ == "__main__":
    unittest.main()
