"""Unit tests for `scripts/dev/list-baseline.py`: the verdict, and what a campaign runs.

A comparison that answers "ok" when it cannot know is the failure that matters: a slower list would
then pass on a green line. So the cases pin all three answers, and that a cell nobody ran is never
one of the good ones.
"""

from __future__ import annotations

import contextlib
import importlib.util
import io
import json
import random
import sys
import tempfile
import unittest
from pathlib import Path

DEV = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(DEV))

import list_baseline_stats as stats  # noqa: E402

_SPEC = importlib.util.spec_from_file_location("list_baseline", DEV / "list-baseline.py")
assert _SPEC and _SPEC.loader
runner = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(runner)


def samples(middle: int, spread: int, count: int = 150, seed: int = 1) -> list[int]:
    rng = random.Random(seed)
    return [middle + rng.randint(-spread, spread) for _ in range(count)]


def result(first_us: list[int], **exact: object) -> dict:
    """A result file of one cell."""
    shown = {"rows": 100, "total": 264, "digest": "a", "server_calls": 0} | exact
    cell = {"exact": shown, "samples": {"first_us": first_us, "peak_kib": [40_000] * len(first_us)}}
    return {
        "schema": stats.SCHEMA,
        "machine": "a-machine",
        "dataset": 1,
        "build": "release",
        "cells": {"2013/reported/open": cell},
    }


def code(old: dict, new: dict) -> int:
    return stats.exit_code(stats.compare(old, new))


class VerdictTests(unittest.TestCase):
    def test_the_same_list_twice_is_within_budget(self):
        old, new = samples(20_000, 1_000), samples(20_000, 1_000, seed=2)
        self.assertEqual(code(result(old), result(new)), 0)

    def test_a_planted_regression_is_a_breach(self):
        old, new = samples(20_000, 1_000), samples(24_000, 1_000, seed=2)
        self.assertEqual(code(result(old), result(new)), 1)

    def test_a_change_at_the_limit_is_undecided(self):
        # 2 ms over 20 ms is exactly the budget, so noise puts it on either side.
        old, new = samples(20_000, 1_000), samples(22_000, 1_000, seed=2)
        self.assertEqual(code(result(old), result(new)), 3)

    def test_two_milliseconds_are_allowed_where_ten_per_cent_is_less(self):
        old, new = samples(5_000, 200), samples(6_500, 200, seed=2)
        self.assertEqual(code(result(old), result(new)), 0)

    def test_ten_per_cent_is_allowed_where_it_is_more(self):
        old, new = samples(100_000, 1_000), samples(107_000, 1_000, seed=2)
        self.assertEqual(code(result(old), result(new)), 0)

    def test_a_slower_tail_alone_is_a_breach(self):
        old = samples(20_000, 1_000)
        new = [*samples(20_000, 1_000, count=130, seed=2), *([40_000] * 20)]
        lines = {ln.what: ln.verdict for ln in stats.compare(result(old), result(new))}
        self.assertEqual(lines["first_us median"], stats.OK)
        self.assertEqual(lines["first_us p95"], stats.BREACH)

    def test_a_handful_of_runs_never_passes(self):
        few = samples(20_000, 100, count=5)
        self.assertEqual(code(result(few), result(few)), 3)

    def test_more_memory_is_a_breach_without_an_absolute_allowance(self):
        old, new = result(samples(20_000, 100)), result(samples(20_000, 100))
        new["cells"]["2013/reported/open"]["samples"]["peak_kib"] = [44_500] * 150
        self.assertEqual(code(old, new), 1)


class CoverageTests(unittest.TestCase):
    def test_a_cell_that_was_not_run_is_undecided(self):
        old, new = result(samples(20_000, 100)), result(samples(20_000, 100))
        new["cells"] = {}
        self.assertEqual(code(old, new), 3)

    def test_two_empty_results_do_not_pass(self):
        self.assertEqual(stats.exit_code([]), 3)

    def test_one_more_request_to_the_server_is_a_breach(self):
        runs = samples(20_000, 100)
        self.assertEqual(code(result(runs), result(runs, server_calls=1)), 1)
        self.assertEqual(code(result(runs, server_calls=1), result(runs)), 0)

    def test_a_different_list_is_said_and_does_not_fail(self):
        runs = samples(20_000, 100)
        lines = stats.compare(result(runs), result(runs, digest="b", total=840))
        self.assertIn("rows shown", [ln.what for ln in lines])
        self.assertEqual(stats.exit_code(lines), 0)

    def test_results_of_two_machines_or_datasets_are_refused(self):
        runs = samples(20_000, 100)
        for field, other in (("machine", "another"), ("dataset", 2), ("schema", 0)):
            with self.subTest(field), self.assertRaises(stats.Refused):
                stats.compare(result(runs), result(runs) | {field: other})

    def test_every_metric_a_campaign_records_is_one_the_comparison_knows(self):
        counted = {"count": 1, "bytes": 2}
        answer = {"rows": 1, "total": 1, "digest": "a", "server_calls": 0, "first_us": 1}
        answer |= {"settled_us": 2, "peak_kib": 3}
        answer |= {"first_allocations": counted, "settled_allocations": counted}
        cells: dict = {}
        runner.record(cells, "a", "timing", answer)
        runner.record(cells, "a", "counting", answer)
        self.assertEqual(set(cells["a"]["samples"]), set(stats.METRICS))


class CampaignTests(unittest.TestCase):
    def plan(self, builds: int = 1) -> list[tuple]:
        chosen = ["--shapes", "2013,many", "--first-runs", "4", "--further-runs", "2"]
        few = [*chosen, "--counting-runs", "1"]
        args = runner.parser().parse_args(["run", "--machine", "a-machine", *few])
        return runner.plan(args, builds)

    def test_each_cell_gets_its_runs_and_one_to_warm_up(self):
        timed = [r for r in self.plan() if r[2:4] == ("2013", "absent") and r[5] == "timing"]
        count = {cell: sum(r[4] == cell for r in timed) for cell in {r[4] for r in timed}}
        self.assertEqual(
            count, {"launch": 5, "open": 5, "page-1": 3, "page-4": 3, "land": 3, "reach": 1}
        )

    def test_two_builds_take_turns_within_every_round(self):
        runs = self.plan(builds=2)
        for number in range(5):
            self.assertEqual({r[1] for r in runs if r[0] == number}, {0, 1})
        self.assertEqual([r[0] for r in runs], sorted(r[0] for r in runs))

    def test_a_large_mailbox_is_not_paged_to_its_end(self):
        self.assertFalse([r for r in self.plan() if r[2] == "many" and r[4] == "reach"])

    def test_runs_that_show_different_lists_stop_the_campaign(self):
        answer = {"rows": 1, "total": 1, "digest": "a", "server_calls": 0, "first_us": None}
        cells: dict = {}
        runner.record(cells, "a", "timing", answer)
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            runner.record(cells, "a", "timing", answer | {"digest": "b"})

    def test_only_a_full_clean_quiet_campaign_is_recorded(self):
        def reason(*given: str, dirty: bool = False) -> str | None:
            args = runner.parser().parse_args(["run", "--machine", "a-machine", *given])
            return runner.why_not_recorded(args, {"dirty": dirty})

        self.assertIsNone(reason())
        self.assertIsNotNone(reason(dirty=True))
        for given in (["--force"], ["--first-runs", "5"], ["--shapes", "2013"]):
            with self.subTest(given):
                self.assertIsNotNone(reason(*given))

    def test_a_result_file_reads_back_with_a_list_of_samples_to_a_line(self):
        content = result([1, 2, 3])
        with tempfile.TemporaryDirectory() as directory:
            path = runner.write(Path(directory) / "a" / "b.json", content)
            self.assertEqual(json.loads(path.read_text()), content)
            self.assertIn('"first_us": [1,2,3]', path.read_text())


if __name__ == "__main__":
    unittest.main()
