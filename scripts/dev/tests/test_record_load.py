"""Unit tests for `scripts/dev/record-load.py`.

A recorder that is wrong still prints a tidy table, so these pin what the figures rest on: whose
ticks they are, how long the main loop waited, and that no log line is lost when the app rotates
its log.
"""

from __future__ import annotations

import importlib.util
import os
import socket
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path

if not hasattr(os, "sysconf"):
    raise unittest.SkipTest("record-load.py reads /proc, which Windows does not have")

_SPEC = importlib.util.spec_from_file_location(
    "record_load", Path(__file__).resolve().parents[1] / "record-load.py"
)
assert _SPEC and _SPEC.loader
record_load = importlib.util.module_from_spec(_SPEC)
sys.modules["record_load"] = record_load
_SPEC.loader.exec_module(record_load)


def stat(tid: int, name: str, user: int, system: int) -> str:
    return f"{tid} ({name}) S 1 1 1 0 -1 0 0 0 0 0 {user} {system} 0 0 20 0 1 0 5 0 0\n"


class ProcTests(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.proc = Path(directory.name)

    def thread(self, pid: int, tid: int, name: str, user: int, system: int) -> None:
        task = self.proc / str(pid) / "task" / str(tid)
        task.mkdir(parents=True, exist_ok=True)
        (task / "stat").write_text(stat(tid, name, user, system))

    def test_a_name_with_spaces_and_brackets_does_not_shift_the_fields(self):
        self.assertEqual(record_load.parse_stat(stat(7, "test (a) b", 30, 12)), ("test (a) b", 42))

    def test_the_thread_whose_id_is_the_pid_is_the_main_one(self):
        self.thread(10, 10, "mailcal-linux", 5, 5)
        self.thread(10, 11, "tokio-rt-worker", 1, 0)
        self.assertEqual(
            record_load.read_threads(10, self.proc),
            {10: ("main", 10), 11: ("tokio-rt-worker", 1)},
        )

    def test_a_process_that_is_gone_or_a_zombie_ends_the_recording(self):
        self.assertIsNone(record_load.read_process(10, self.proc))
        (self.proc / "10").mkdir()
        (self.proc / "10/stat").write_text(stat(10, "mailcal-linux", 1, 1))
        (self.proc / "10/status").write_text("Name:\tmailcal-linux\nState:\tZ (zombie)\n")
        self.assertIsNone(record_load.read_process(10, self.proc))
        (self.proc / "10/status").write_text("VmHWM:\t 2048 kB\nVmRSS:\t 1024 kB\n")
        self.assertEqual(record_load.read_process(10, self.proc), (2, 1024, 2048))


class UsageTests(unittest.TestCase):
    def test_a_full_core_for_the_interval_is_a_hundred_percent(self):
        hz = record_load.TICKS
        before = {1: ("main", 50), 2: ("idle", 9)}
        after = {1: ("main", 50 + 2 * hz), 2: ("idle", 9), 3: ("new", hz)}
        self.assertEqual(
            record_load.usage(before, after, 2.0), {"1 main": 100.0, "3 new": 50.0}
        )


class LogCopyTests(unittest.TestCase):
    def test_a_rotation_loses_no_line_and_the_lines_before_the_start_stay_out(self):
        with tempfile.TemporaryDirectory() as directory:
            source, copy = Path(directory, "app.log"), Path(directory, "copy.log")
            source.write_text("before\n")
            follower = record_load.LogCopy(source, copy, len("before\n"))
            with source.open("a") as log:
                log.write("one\n")
            follower.catch_up()
            with source.open("a") as log:
                log.write("two\n")
            os.rename(source, Path(directory, "app.log.1"))
            source.write_text("three\n")
            follower.catch_up()
            with source.open("a") as log:
                log.write("four\n")
            follower.close()
            self.assertEqual(copy.read_text(), "one\ntwo\nthree\nfour\n")


class MainLoopTests(unittest.TestCase):
    def test_a_wait_counts_while_it_lasts_and_once_it_is_over(self):
        with tempfile.TemporaryDirectory() as directory:
            endpoint = str(Path(directory, "agent.sock"))
            listener = socket.socket(socket.AF_UNIX)
            self.addCleanup(listener.close)
            listener.bind(endpoint)
            listener.listen()
            release = threading.Event()

            def app() -> None:
                stream = listener.accept()[0].makefile("rwb")
                stream.readline()
                release.wait(10)
                stream.write(b"{}\n")
                stream.flush()
                stream.readline()  # The next question is never answered.
                release.clear()
                release.wait(10)

            threading.Thread(target=app, daemon=True).start()
            loop = record_load.MainLoop(endpoint)
            time.sleep(0.3)
            self.assertGreaterEqual(loop.longest_ms(), 200)
            release.set()
            deadline = time.monotonic() + 5
            while release.is_set() and time.monotonic() < deadline:
                time.sleep(0.01)
            self.assertGreaterEqual(loop.longest_ms(), 200)
            release.set()


class SummaryTests(unittest.TestCase):
    def sample(self, t: int, main: float, workers: list[float], wait: float | None) -> dict:
        threads = {f"{20 + i} tokio-rt-worker": cpu for i, cpu in enumerate(workers)}
        return {
            "t": float(t), "cpu": main + sum(workers), "rss_mib": 90.0, "peak_mib": 100.0 + t,
            "wait_ms": wait, "threads": {"10 main": main, **threads},
        }

    def test_it_counts_busy_seconds_and_adds_threads_of_one_name(self):
        text = record_load.summarize([
            self.sample(1, 95.0, [40.0, 30.0], 12.0),
            self.sample(2, 60.0, [10.0, 0.0], 1500.0),
            self.sample(3, 10.0, [0.0, 0.0], None),
        ])
        self.assertIn("main thread above 50%  2 s", text)
        self.assertIn("main thread above 90%  1 s", text)
        self.assertIn("longest main-loop wait 1500 ms, at 2 s", text)
        self.assertIn("over 1 s: 1", text)
        self.assertIn("peak memory            103 MiB", text)
        self.assertRegex(text, r"\| tokio-rt-worker +\| +2 \| +26\.7% \| +70\.0% \| +40\.0% \|")

    def test_a_run_without_an_agent_says_the_wait_was_not_measured(self):
        text = record_load.summarize([self.sample(1, 1.0, [], None)])
        self.assertIn("not measured", text)


if __name__ == "__main__":
    unittest.main()
