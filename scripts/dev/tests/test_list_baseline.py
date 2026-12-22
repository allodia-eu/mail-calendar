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
import unittest.mock
from pathlib import Path

DEV = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(DEV))

import list_baseline_campaign as campaign  # noqa: E402
import list_baseline_host as host  # noqa: E402
import list_baseline_stats as stats  # noqa: E402

_SPEC = importlib.util.spec_from_file_location("list_baseline", DEV / "list-baseline.py")
assert _SPEC and _SPEC.loader
runner = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(runner)


def samples(middle: int, spread: int, count: int = 150, seed: int = 1) -> list[int]:
    rng = random.Random(seed)
    return [middle + rng.randint(-spread, spread) for _ in range(count)]


OPEN = "2013/reported/open"


def result(first_us: list[int], name: str = OPEN, **exact: object) -> dict:
    """A result of one cell."""
    shown = {"rows": 100, "total": 264, "first_rows": 100, "digest": "a", "server_calls": 0}
    shown |= {"steps": None, "first_digest": "top", "settled_top_digest": "top"} | exact
    held = {
        "first_us": first_us,
        "settled_us": [n + 1_000 for n in first_us],
        "peak_kib": [40_000] * len(first_us),
        "anonymous_kib": [20_000] * len(first_us),
        "file_kib": [15_000] * len(first_us),
    }
    return {
        "schema": stats.SCHEMA,
        "machine": "a-machine",
        "dataset": 1,
        "build": {"opt_level": "3"},
        "architecture": "x86_64",
        "dirty": False,
        "forced": False,
        "others": {"before": 0.1, "busiest": 0.2},
        "seeded": {"2013/reported": {"inbox_conversations": 840}},
        "cells": {name: {"exact": shown, "samples": held}},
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

    def test_a_tail_of_too_few_runs_is_undecided_though_the_median_is_not(self):
        for count, verdict in ((20, stats.UNDECIDED), (59, stats.UNDECIDED), (60, stats.OK)):
            runs = samples(20_000, 100, count=count)
            lines = {ln.what: ln.verdict for ln in stats.compare(result(runs), result(runs))}
            self.assertEqual(lines["first_us median"], stats.OK)
            self.assertEqual(lines["first_us p95"], verdict, count)

    def held(self, metric: str, value: int, name: str = OPEN) -> dict:
        """The usual result with one metric at `value` in every run."""
        held = result(samples(20_000, 100), name)
        held["cells"][name]["samples"][metric] = [value] * 150
        return held

    def test_the_budget_for_memory_is_on_the_part_that_is_no_files(self):
        old = result(samples(20_000, 100))
        self.assertEqual(code(old, self.held("anonymous_kib", 22_500)), 1)
        mapped = self.held("peak_kib", 60_000)
        mapped["cells"][OPEN]["samples"]["file_kib"] = [35_000] * 150
        self.assertEqual(code(old, mapped), 0)

    def test_memory_given_back_before_the_end_is_judged(self):
        old, new = result(samples(20_000, 100)), self.held("peak_kib", 43_000)
        lines = {ln.what: ln.verdict for ln in stats.compare(old, new)}
        self.assertEqual(lines["anonymous_kib median"], stats.OK)
        self.assertEqual(lines["peak_kib median"], stats.NOTED)
        self.assertEqual(lines["peak_less_files_kib median"], stats.BREACH)

    def test_the_peak_less_files_is_taken_run_by_run(self):
        held = stats.all_samples({"peak_kib": [50, 90], "file_kib": [10, 60]})
        self.assertEqual(held["peak_less_files_kib"], [40, 30])

    def test_where_that_part_is_not_known_the_budget_is_on_the_peak(self):
        old, new = result(samples(20_000, 100)), self.held("peak_kib", 44_500)
        for each in (old, new):
            del each["cells"][OPEN]["samples"]["anonymous_kib"]
            del each["cells"][OPEN]["samples"]["file_kib"]
        self.assertEqual(code(old, new), 1)

    def test_the_work_behind_a_landed_change_has_a_budget_too(self):
        for name, verdict in (("2013/reported/land", 1), (OPEN, 0)):
            old = result(samples(20_000, 100), name)
            self.assertEqual(code(old, self.held("settled_us", 200_000, name)), verdict, name)


class RowTests(unittest.TestCase):
    RUNS = samples(20_000, 100)

    def test_a_list_with_fewer_rows_is_a_breach_however_quick(self):
        quick = samples(2_000, 100)
        for fewer in ({"rows": 99}, {"first_rows": 99}):
            with self.subTest(fewer):
                self.assertEqual(code(result(self.RUNS), result(quick, **fewer)), 1)

    def test_a_lower_total_is_a_breach_only_where_a_client_has_paged_to_its_end(self):
        for cell, verdict in (("open", 0), ("reach-all", 0), ("reach-client", 1)):
            name = f"2013/reported/{cell}"
            old, new = result(self.RUNS, name), result(self.RUNS, name, total=101)
            self.assertEqual(code(old, new), verdict, cell)

    def test_a_shorter_reach_is_a_breach(self):
        def reach(rows: int) -> dict:
            held = result([], "deep/reported/reach-client", rows=rows, first_rows=None)
            held["cells"]["deep/reported/reach-client"]["samples"] = {}
            return held

        self.assertEqual(code(reach(17), reach(16)), 1)
        self.assertEqual(code(reach(17), reach(900)), 0)

    def test_more_rows_leave_time_and_memory_undecided_and_are_not_run_again(self):
        old = result(self.RUNS, rows=17, first_rows=17, total=17)
        for slower in (self.RUNS, samples(40_000, 100)):
            new = result(slower)
            new["cells"][OPEN]["samples"]["anonymous_kib"] = [40_000] * 150
            lines = stats.compare(old, new)
            judged = {ln.what: ln for ln in lines if ln.verdict not in (stats.NOTED, stats.OK)}
            self.assertEqual({ln.verdict for ln in judged.values()}, {stats.UNDECIDED})
            self.assertIn("first_us median", judged)
            self.assertIn("anonymous_kib p95", judged)
            self.assertIn("shows more rows", judged["first_us median"].detail)
            self.assertEqual(stats.exit_code(lines), 3)
            self.assertEqual(stats.runs_wanted(old, new), {})

    def test_a_wrong_first_list_is_a_breach_except_after_a_change(self):
        for cell, verdict in (("launch", 1), ("open", 1), ("page-5", 1), ("land", 0)):
            name = f"2013/reported/{cell}"
            old, new = result(self.RUNS, name), result(self.RUNS, name, first_digest="other")
            self.assertEqual(code(old, new), verdict, cell)
            self.assertEqual(code(new, old), 0, cell)

    def test_more_rows_do_not_hide_more_requests(self):
        old = result(self.RUNS, rows=17, first_rows=17)
        self.assertEqual(code(old, result(self.RUNS, server_calls=1)), 1)

    def test_a_page_that_adds_rows_on_one_side_only(self):
        name = "deep/reported/page-4"
        some = result(self.RUNS, name, rows=200, first_rows=200)
        none = result(self.RUNS, name, rows=184, first_rows=None)
        del none["cells"][name]["samples"]["first_us"]
        self.assertEqual(code(some, none), 1)
        self.assertEqual(code(none, some), 3)
        self.assertEqual(code(none, none), 0)


class CoverageTests(unittest.TestCase):
    RUNS = samples(20_000, 100)

    def test_a_cell_in_only_one_of_the_two_is_refused(self):
        less, more = result(self.RUNS), result(self.RUNS)
        more["cells"]["2013/reported/page-5"] = more["cells"][OPEN]
        for pair in ((less, more), (more, less)):
            with self.assertRaisesRegex(stats.Refused, "page-5"):
                stats.compare(*pair)

    def test_a_metric_in_only_one_of_the_two_is_refused(self):
        less, more = result(self.RUNS), result(self.RUNS)
        del less["cells"][OPEN]["samples"]["anonymous_kib"]
        for pair in ((less, more), (more, less)):
            with self.assertRaisesRegex(stats.Refused, "anonymous_kib"):
                stats.compare(*pair)

    def test_two_empty_results_do_not_pass(self):
        self.assertEqual(stats.exit_code([]), 3)

    def test_one_more_request_to_the_server_is_a_breach(self):
        self.assertEqual(code(result(self.RUNS), result(self.RUNS, server_calls=1)), 1)
        self.assertEqual(code(result(self.RUNS, server_calls=1), result(self.RUNS)), 0)

    def test_results_of_two_kinds_are_refused(self):
        others = {"machine": "another", "dataset": 2, "schema": 0}
        others |= {"build": {"opt_level": "0"}, "architecture": "aarch64"}
        for field, other in others.items():
            with self.subTest(field), self.assertRaises(stats.Refused):
                stats.compare(result(self.RUNS), result(self.RUNS) | {field: other})

    def test_a_forced_dirty_or_disturbed_result_settles_nothing(self):
        good, slower = result(self.RUNS), result(samples(40_000, 100))
        doubtful = {"forced": True, "dirty": True, "others": {"before": 0.1, "busiest": 3.0}}
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(runner.report(good, good), 0)
            self.assertEqual(runner.report(good, slower), 1)
            for field, value in doubtful.items():
                for new in (good, slower):
                    with self.subTest(field):
                        self.assertEqual(runner.report(good | {field: value}, new), 3)
                        self.assertEqual(runner.report(good, new | {field: value}), 3)

    def test_every_metric_a_campaign_records_is_one_the_comparison_knows(self):
        counted = {"count": 1, "bytes": 2}
        answer = {"rows": 1, "total": 1, "first_rows": 1, "digest": "a", "server_calls": 0}
        answer |= {"steps": None, "first_digest": None, "settled_top_digest": None}
        answer |= {key: 1 for key in campaign.SAMPLES}
        answer |= {"first_allocations": counted, "settled_allocations": counted}
        cells: dict = {}
        campaign.record(cells, "a", "timing", answer)
        campaign.record(cells, "a", "counting", answer)
        self.assertEqual(set(stats.all_samples(cells["a"]["samples"])), set(stats.METRICS))


class RunAgainTests(unittest.TestCase):
    def pair(self, count: int, by: int = 2_000) -> tuple[dict, dict]:
        """Two results that differ by `by`; 2 ms over 20 ms is exactly the budget."""
        return (
            result(samples(20_000, 1_000, count)),
            result(samples(20_000 + by, 1_000, count, seed=2)),
        )

    def test_only_undecided_cells_run_again(self):
        self.assertEqual(stats.runs_wanted(*self.pair(150, by=0)), {})
        self.assertEqual(stats.runs_wanted(*self.pair(150, by=9_000)), {})
        self.assertEqual(stats.runs_wanted(*self.pair(150)), {OPEN: 150})

    def test_few_runs_become_enough_for_the_tail(self):
        self.assertEqual(stats.runs_wanted(*self.pair(5, by=0)), {OPEN: 55})

    def test_the_runs_end_at_the_cap(self):
        self.assertEqual(stats.runs_wanted(*self.pair(300)), {OPEN: stats.MOST_RUNS - 300})
        self.assertEqual(stats.runs_wanted(*self.pair(stats.MOST_RUNS)), {})

    def test_a_cell_that_was_run_again_has_to_be_surer(self):
        old, new = samples(20_000, 1_000), samples(22_100, 1_000, seed=2)
        once = stats.interval(old, new, 0.5, 2_000)
        again = stats.interval(old, new, 0.5, 2_000, stats.CONFIDENCE_AGAIN)
        self.assertLess(again[0], once[0])
        self.assertGreater(again[1], once[1])
        for marked, said in ((False, "95% interval"), (True, "99% interval")):
            pair = result(old), result(new)
            for each in pair:
                each["cells"][OPEN]["run_again"] = marked
            median = next(ln for ln in stats.compare(*pair) if ln.what == "first_us median")
            self.assertIn(said, median.detail)

    def test_the_two_builds_take_turns_in_the_extra_rounds(self):
        runs = campaign.plan_again({OPEN: 3, "2013/absent/land": 1}, 151, 2)
        self.assertEqual(len(runs), 8)
        self.assertEqual([r[0] for r in runs], [151] * 4 + [152] * 2 + [153] * 2)
        self.assertEqual({r[1] for r in runs if r[0] == 153}, {0, 1})
        self.assertIn((151, 0, "2013", "absent", "land", "timing"), runs)


class CampaignTests(unittest.TestCase):
    def plan(self, builds: int = 1) -> list[tuple]:
        chosen = ["--shapes", "2013,many", "--first-runs", "4", "--further-runs", "2"]
        few = [*chosen, "--counting-runs", "1"]
        args = runner.parser().parse_args(["run", "--machine", "a-machine", *few])
        return campaign.plan(args, builds)

    def test_each_cell_gets_its_runs_and_one_to_warm_up(self):
        timed = [r for r in self.plan() if r[2:4] == ("2013", "absent") and r[5] == "timing"]
        count = {cell: sum(r[4] == cell for r in timed) for cell in {r[4] for r in timed}}
        further = {"page-1": 3, "page-4": 3, "page-5": 3, "land": 3}
        reach = {"reach-client": 1, "reach-all": 1}
        self.assertEqual(count, {"launch": 5, "open": 5} | further | reach)

    def test_two_builds_take_turns_within_every_round(self):
        runs = self.plan(builds=2)
        for number in range(5):
            self.assertEqual({r[1] for r in runs if r[0] == number}, {0, 1})
        self.assertEqual([r[0] for r in runs], sorted(r[0] for r in runs))

    def test_a_large_mailbox_is_not_paged_to_its_end(self):
        self.assertFalse([r for r in self.plan() if r[2] == "many" and "reach" in r[4]])

    def test_runs_that_show_different_lists_stop_the_campaign(self):
        answer = {"rows": 1, "total": 1, "first_rows": None, "digest": "a", "server_calls": 0}
        answer |= {"steps": None, "first_digest": None, "settled_top_digest": None}
        answer["settled_us"] = None
        cells: dict = {}
        campaign.record(cells, "a", "timing", answer)
        with self.assertRaises(campaign.CampaignFailed):
            campaign.record(cells, "a", "timing", answer | {"digest": "b"})

    def test_a_store_goes_when_its_program_does(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            stores, program = root / "stores", root / "timing"
            program.write_bytes(b"a program")
            key = campaign.key_of(program)
            for name, path in ((key, program), ("0" * 12, program), ("1" * 12, root / "gone")):
                (stores / f"{name}-2013-absent").mkdir(parents=True)
                note = stores / f"{name}-2013-absent" / "program.json"
                note.write_text(json.dumps({"path": str(path)}))
            campaign.drop_orphans(stores, [])
            self.assertEqual([p.name for p in stores.iterdir()], [f"{key}-2013-absent"])

    def test_the_runs_own_work_is_not_another_programs(self):
        with (
            unittest.mock.patch.object(host, "_busy_seconds", side_effect=[100.0, 130.0]),
            unittest.mock.patch.object(host, "_own_seconds", side_effect=[10.0, 35.0]),
            unittest.mock.patch.object(host.time, "monotonic", side_effect=[0.0, 10.0]),
        ):
            self.assertEqual(host.Others().processors(), 0.5)

    def go(
        self,
        loads: list[float],
        *given: str,
        settled_top: str = "a",
        cell: str = "open",
        builds: int = 1,
    ) -> tuple[campaign.Campaign, list[tuple]]:
        """A campaign of three rounds of one cell, over readings that answer `loads` in turn."""
        args = runner.parser().parse_args(["run", "--machine", "a-machine", *given])
        going = campaign.Campaign(
            args, [unittest.mock.Mock(about={"dataset": 1}) for _ in range(builds)]
        )
        done: list[tuple] = []
        answer = {"rows": 1, "total": 1, "first_rows": 1, "digest": "a", "server_calls": 0}
        answer |= {"steps": None, "first_digest": "a", "settled_top_digest": settled_top}
        answer |= dict.fromkeys(campaign.SAMPLES, 1)

        def one(run: tuple) -> dict:
            done.append(run)
            return answer | {"first_us": len(done)}

        reading = unittest.mock.Mock()
        reading.seconds.return_value = campaign.READING
        reading.processors.side_effect = loads
        with (
            unittest.mock.patch.object(going, "one", one),
            unittest.mock.patch.object(host, "Others", return_value=reading),
            unittest.mock.patch.object(host, "wait_until_quiet", return_value=(False, 3.0)),
            contextlib.redirect_stdout(io.StringIO()),
        ):
            going.go([(n, 0, "2013", "reported", cell, "timing") for n in (1, 2, 3)])
        return going, done

    def test_a_round_beside_other_programs_is_dropped_and_done_again(self):
        going, done = self.go([0.2, 3.0, 0.2, 0.2])
        self.assertEqual([run[0] for run in done], [1, 2, 2, 3])
        self.assertEqual(going.cells[0][OPEN]["samples"]["first_us"], [1, 3, 4])
        self.assertEqual((going.repeats, going.busiest), (1, 0.2))

    def test_past_the_cap_the_rounds_are_kept_and_the_campaign_is_disturbed(self):
        going, _ = self.go([0.2, *[3.0] * (campaign.MOST_REPEATS + 1), 0.2])
        self.assertEqual(len(going.cells[0][OPEN]["samples"]["first_us"]), 3)
        self.assertEqual((going.repeats, going.busiest), (campaign.MOST_REPEATS, 3.0))

    def test_a_forced_campaign_repeats_nothing(self):
        going, done = self.go([3.0, 3.0, 3.0], "--force")
        self.assertEqual((len(done), going.repeats, going.busiest), (3, 0, 3.0))

    def test_a_wrong_first_list_fails_a_run_but_not_after_a_change(self):
        quiet = [0.2, 0.2, 0.2]
        for cell in ("launch", "open", "page-1", "page-4", "page-5"):
            with self.subTest(cell), self.assertRaisesRegex(campaign.CampaignFailed, cell):
                self.go(quiet, settled_top="b", cell=cell)
        self.go(quiet, settled_top="b", cell="land")
        # Of two builds the comparison says it.
        self.go(quiet, settled_top="b", builds=2)

    def test_only_a_full_clean_quiet_campaign_is_recorded(self):
        def reason(*given: str, dirty: bool = False, busiest: float = 0.1) -> str | None:
            args = runner.parser().parse_args(["run", "--machine", "a-machine", *given])
            made = {"dirty": dirty, "forced": args.force, "others": {"busiest": busiest}}
            return runner.why_not_recorded(args, made)

        self.assertIsNone(reason())
        self.assertIsNotNone(reason(dirty=True))
        self.assertIsNotNone(reason(busiest=2.0))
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
