"""Unit tests for `scripts/dev/thread_recorder.py`: the arithmetic of a sample, what the summary
says of holds that were not measured, and a log followed across its rotation."""

from __future__ import annotations

import importlib.util
import sys
import tempfile
import unittest
from pathlib import Path

_SPEC = importlib.util.spec_from_file_location(
    "thread_recorder", Path(__file__).resolve().parents[1] / "thread_recorder.py"
)
assert _SPEC and _SPEC.loader
recorder = importlib.util.module_from_spec(_SPEC)
sys.modules["thread_recorder"] = recorder
_SPEC.loader.exec_module(recorder)


def reading(at: float, process_cpu: float, **threads: tuple[int, float]):
    return recorder.Reading(
        at=at,
        threads={thread: (name.replace("_", " "), cpu) for name, (thread, cpu) in threads.items()},
        process_cpu=process_cpu,
        footprint=100_000_000,
        resident=200_000_000,
    )


def log_line(body: str, target: str = "apple-ui") -> str:
    return f"2026-12-31 10:00:00.000 INFO [{target}] {body}"


class Sampling(unittest.TestCase):
    def test_cpu_is_what_was_used_between_the_two_readings(self):
        before = reading(10, 5.0, main_thread=(1, 3.0), worker=(2, 2.0))
        after = reading(12, 7.5, main_thread=(1, 4.0), worker=(2, 2.5), fresh=(3, 0.4))
        sample = recorder.difference(before, after, start=8)
        self.assertEqual(sample["t"], 4)
        self.assertEqual(sample["cpu"], 125)
        self.assertEqual(
            sample["threads"],
            [
                [1, "main thread", 50],
                [2, "worker", 25],
                [3, "fresh", 20],
                # 2.5 s in all, 1.9 s of it on threads still there to be read.
                [0, recorder.ENDED, 30],
            ],
        )

    def test_threads_of_one_name_are_added_and_the_busiest_kept(self):
        tally = recorder.Tally()
        tally.sample(
            {
                "span": 1, "cpu": 195, "footprint_mb": 1, "resident_mb": 1,
                "threads": [[1, "main thread", 60], [2, "w", 95], [3, "w", 40], [0, "x", 99]],
            }
        )  # fmt: skip
        self.assertEqual((tally.peak["w"], tally.peak_single["w"]), (135, 95))
        self.assertEqual(tally.main_over, {50: 1, 90: 0})
        self.assertEqual(tally.pinned, 1)


class Holds(unittest.TestCase):
    def summary(self, *bodies: str) -> str:
        tally = recorder.Tally(seconds=1, samples=1)
        for body in bodies:
            tally.log(log_line(body), at=65)
        return recorder.render(tally, "label")

    def test_a_trace_that_was_off_is_not_an_app_that_never_hung(self):
        self.assertIn("NOT MEASURED", self.summary())
        self.assertIn("never for 100 ms", self.summary("main thread: trace on"))

    def test_the_longest_hold_is_named_with_its_moment(self):
        text = self.summary(
            "main thread: trace on", "main thread: held 120 ms", "main thread: held 1400 ms"
        )
        self.assertIn("longest 1400 ms (at 1:05); 2 of 100 ms or more", text)
        self.assertIn("1 of 1 s or more", text)

    def test_the_feed_mode_and_the_core_timings_come_from_the_log(self):
        tally = recorder.Tally(seconds=1, samples=1)
        for body in ("mail list feed: running as Drawn, because X asks for it",
                     "sync[acct]: folder list 12ms"):  # fmt: skip
            tally.log(log_line(body, "mailcal_app::list_feed"), at=0)
        text = recorder.render(tally, "label")
        self.assertIn("Mail list feed: Drawn", text)
        self.assertIn("sync/folder_list", text)


@unittest.skipIf(sys.platform == "win32", "Windows refuses to rename a file that is open")
class Tailing(unittest.TestCase):
    def test_a_rotation_loses_no_line_and_old_lines_are_not_read(self):
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "mailcal.log"
            log.write_text("before\n")
            tail = recorder.LogTail(log)
            with log.open("a") as file:
                file.write("one\ntw")
            self.assertEqual(tail.lines(), ["one"])
            with log.open("a") as file:
                file.write("o\nthree\n")
            log.rename(Path(directory) / "mailcal.log.1")
            log.write_text("four\n")
            self.assertEqual(tail.lines(), ["two", "three", "four"])
            self.assertEqual(tail.lines(), [])


if __name__ == "__main__":
    unittest.main()
