"""Tests for `apt-install.sh` and `gradle-retry.sh`: a download is retried, nothing else is.

Both run against stand-ins for the tools they call, which log each call and fail as told to.
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "dev"))
from bashtools import bash_argv  # noqa: E402

SCRIPTS = Path(__file__).resolve().parents[1]

PLUGIN_MISSING = (
    "Plugin [id: 'org.example.plugin', version: '1.0.0'] was not found in any of the "
    "following sources:"
)


def executable(path: Path, body: str) -> None:
    path.write_text(f"#!/usr/bin/env bash\n{body}", encoding="utf-8")
    path.chmod(0o755)


@unittest.skipUnless(sys.platform == "linux", "both scripts run on the Linux runners only")
class Retries(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.dir = Path(directory.name)
        self.calls = self.dir / "calls"
        self.calls.touch()

    def run_script(self, name: str, *args: str, **env: str) -> tuple[int, list[str]]:
        result = subprocess.run(
            bash_argv(str(SCRIPTS / name), *args),
            cwd=self.dir,
            capture_output=True,
            text=True,
            env={**os.environ, "PATH": f"{self.dir}:{os.environ['PATH']}", **env},
        )
        return result.returncode, self.calls.read_text(encoding="utf-8").splitlines()

    def apt(self, slow_tries: int) -> tuple[int, list[str], str]:
        """`apt-get` whose first `slow_tries` downloads never end, over a list of two mirrors."""
        mirrors = self.dir / "mirrors"
        mirrors.write_text("http://azure.example/ubuntu\nhttps://other.example/ubuntu\n")
        executable(self.dir / "sudo", 'exec "$@"\n')
        executable(
            self.dir / "apt-get",
            f"""while [[ $1 == -o ]]; do shift 2; done
echo "$*" >>"{self.calls}"
if [[ "$*" == *--download-only* ]] &&
  (( $(grep -c -- --download-only "{self.calls}") <= {slow_tries} )); then
  exec sleep 30
fi
""",
        )
        code, calls = self.run_script(
            "apt-install.sh", "one", "two", APT_TRY_SECONDS="1", APT_MIRRORS=str(mirrors)
        )
        return code, calls, mirrors.read_text()

    def test_a_fast_mirror_is_asked_once(self) -> None:
        code, calls, mirrors = self.apt(slow_tries=0)
        self.assertEqual(code, 0)
        self.assertEqual(
            calls, ["update", "install --yes --download-only one two", "install --yes one two"]
        )
        self.assertIn("azure", mirrors)

    def test_a_slow_download_is_cut_off_and_goes_to_the_next_mirror(self) -> None:
        code, calls, mirrors = self.apt(slow_tries=1)
        self.assertEqual(code, 0)
        self.assertEqual(calls.count("install --yes --download-only one two"), 2)
        self.assertEqual(calls[-1], "install --yes one two")
        self.assertEqual(mirrors, "https://other.example/ubuntu\n")

    def test_a_mirror_that_stays_slow_fails_and_installs_nothing(self) -> None:
        code, calls, _ = self.apt(slow_tries=9)
        self.assertNotEqual(code, 0)
        self.assertEqual(calls.count("install --yes --download-only one two"), 3)
        self.assertNotIn("install --yes one two", calls)

    def gradle(self, message: str, failures: int) -> tuple[int, list[str]]:
        executable(
            self.dir / "gradlew",
            f"""echo "$*" >>"{self.calls}"
(( $(wc -l <"{self.calls}") > {failures} )) && exit 0
echo "{message}"
exit 3
""",
        )
        return self.run_script("gradle-retry.sh", ":app:test", GRADLE_RETRY_PAUSE="0")

    def test_gradle_is_run_again_when_a_plugin_did_not_download(self) -> None:
        self.assertEqual(self.gradle(PLUGIN_MISSING, failures=1), (0, [":app:test"] * 2))

    def test_gradle_gives_up_after_three_tries(self) -> None:
        self.assertEqual(self.gradle(PLUGIN_MISSING, failures=9), (3, [":app:test"] * 3))

    def test_a_failing_test_is_not_retried(self) -> None:
        self.assertEqual(self.gradle("SomeTest > case FAILED", failures=1), (3, [":app:test"]))


if __name__ == "__main__":
    unittest.main()
