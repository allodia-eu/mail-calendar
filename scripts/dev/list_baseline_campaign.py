"""One campaign of `list-baseline.py`: seeds the stores, runs every cell in a process of its own
and holds the samples.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import random
import shutil
import sys
from datetime import date, datetime, timezone
from itertools import groupby
from pathlib import Path

import list_baseline_host as host
import list_baseline_stats as stats

SHAPES = ["2013", "20013", "100013", "many", "deep"]
COUNTS = ["reported", "absent"]
FIRST_LIST = ["launch", "open"]
FURTHER = ["page-1", "page-4", "page-5", "land"]
# These count rows and take no time worth a second run, over mailboxes small enough to page through.
REACH = ["reach-client", "reach-all"]
REACHED = {"2013", "deep"}
ORDER = [*FIRST_LIST, *FURTHER, *REACH]
SAMPLES = ["first_us", "settled_us", "peak_kib", "anonymous_kib", "file_kib"]
# The app keeps three months of mail and the oldest seeded message is eighty days old.
KEEP_STORES_DAYS = 7
# Seconds to wait for other programs to finish, before the first run and before one is repeated.
PATIENCE = 300
# The least time a reading of the load covers: over less, one short task reads as a busy machine.
READING = 10
# Times a campaign drops the runs of one reading and does them again.
MOST_REPEATS = 10
EXE = ".exe" if sys.platform == "win32" else ""


class CampaignFailed(Exception):
    """The campaign cannot go on; the text says why."""


def key_of(program: Path) -> str:
    return hashlib.sha256(program.read_bytes()).hexdigest()[:12]


class Build:
    """The pair of programs `list-baseline.py build` leaves in a directory."""

    def __init__(self, directory: Path):
        directory = directory.resolve()
        self.note = json.loads((directory / "build.json").read_text())
        self.timing = directory / f"timing{EXE}"
        self.counting = directory / f"counting{EXE}"
        self.about = host.run_json([str(self.timing), "describe"])
        if not self.about["optimised"] or self.about["counts_allocations"]:
            raise CampaignFailed(f"{self.timing} is not a build to time")
        self.key = key_of(self.timing)


def drop_orphans(stores: Path, builds: list[Build]) -> None:
    """Removes the stores of programs that are no longer where they were, or were built anew."""
    known = {build.key for build in builds}
    seen: dict[Path, str] = {}
    for store in stores.iterdir() if stores.exists() else []:
        key = store.name.split("-")[0]
        if key in known:
            continue
        note = store / "program.json"
        program = Path(json.loads(note.read_text())["path"]) if note.exists() else None
        if program and program.exists():
            if program not in seen:
                seen[program] = key_of(program)
            if seen[program] == key:
                continue
        shutil.rmtree(store)


def seeded(stores: Path, by: Build, shape: str, counts: str) -> Path:
    """The store of one mailbox, seeded by `by` unless a recent one is there."""
    store = stores / f"{by.key}-{shape}-{counts}"
    note = store / "seeded.json"
    today = datetime.now(timezone.utc).date()
    fresh = note.exists() and (
        today - date.fromisoformat(json.loads(note.read_text())["day"])
    ).days <= KEEP_STORES_DAYS
    if not fresh:
        shutil.rmtree(store, ignore_errors=True)
        print(f"seeding {shape}, counts {counts}", flush=True)
        before = datetime.now()
        host.run_json([str(by.timing), "seed", str(store), shape, counts, today.isoformat()])
        print(f"  {(datetime.now() - before).total_seconds():.0f} s", flush=True)
    (store / "program.json").write_text(json.dumps({"path": str(by.timing)}) + "\n")
    return store


def plan(args: argparse.Namespace, builds: int) -> list[tuple]:
    """Every run in order: `(round, build, shape, counts, cell, program)`, shuffled within a round
    so that no cell and no build always follows the same one. Round 0 warms up."""
    rng = random.Random(1)
    wanted = dict.fromkeys(FIRST_LIST, args.first_runs) | dict.fromkeys(FURTHER, args.further_runs)
    runs = []
    for number in range(max(args.first_runs, args.further_runs, args.counting_runs) + 1):
        batch = []
        for index in range(builds):
            for shape in args.shapes:
                for counts in args.counts:
                    at = (number, index, shape, counts)
                    batch += [(*at, c, "timing") for c, most in wanted.items() if number <= most]
                    if 0 < number <= args.counting_runs:
                        batch += [(*at, cell, "counting") for cell in wanted]
                    if number == 1 and shape in REACHED:
                        batch += [(*at, cell, "timing") for cell in REACH]
        rng.shuffle(batch)
        runs += batch
    return runs


def plan_again(cells: dict[str, int], start: int, builds: int) -> list[tuple]:
    """More runs of `cells`, each the number of times it names, from round `start` on."""
    rng = random.Random(start)
    runs = []
    for step in range(max(cells.values(), default=0)):
        batch = [
            (start + step, index, *cell.split("/"), "timing")
            for index in range(builds)
            for cell, times in cells.items()
            if step < times
        ]
        rng.shuffle(batch)
        runs += batch
    return runs


def record(cells: dict, name: str, program: str, answer: dict) -> None:
    """Adds one run to its cell, refusing a list that differs from the cell's other runs."""
    exact = {key: answer[key] for key in stats.EXACT}
    cell = cells.setdefault(name, {"exact": exact, "samples": {}})
    if cell["exact"] != exact:
        raise CampaignFailed(f"{name}: two runs of one program differ: {cell['exact']} and {exact}")
    if answer["settled_us"] is None:
        return
    found = {key: answer.get(key) for key in SAMPLES}
    if program == "counting":
        found = {}
        for part in ("first", "settled"):
            counted = answer[f"{part}_allocations"] or {}
            found[f"{part}_allocations"] = counted.get("count")
            found[f"{part}_allocated_bytes"] = counted.get("bytes")
    for key, value in found.items():
        if value is not None:
            cell["samples"].setdefault(key, []).append(value)


class Campaign:
    """The stores, the runs so far and what the machine did meanwhile."""

    def __init__(self, args: argparse.Namespace, builds: list[Build]):
        self.args, self.builds = args, builds
        self.dataset = builds[0].about["dataset"]
        if any(build.about["dataset"] != self.dataset for build in builds):
            raise CampaignFailed("the two builds make different mailboxes")
        self.cells: list[dict] = [{} for _ in builds]
        self.copies = args.work / "copies"
        self.seeds: dict[str, dict] = {}
        self.started = datetime.now(timezone.utc)
        self.before = 0.0
        self.round = 0
        self.busiest = 0.0
        self.repeats = 0

    def prepare(self) -> None:
        """Seeds the stores and gives each build a copy of its own: a newer one may move the schema
        on. The first build seeds for both, as a person's store is written by the version they
        had."""
        shutil.rmtree(self.copies, ignore_errors=True)
        stores = self.args.work / "stores"
        drop_orphans(stores, self.builds)
        for shape in self.args.shapes:
            for counts in self.args.counts:
                store = seeded(stores, self.builds[0], shape, counts)
                self.seeds[f"{shape}/{counts}"] = json.loads((store / "seeded.json").read_text())
                for index in range(len(self.builds)):
                    copy = self.copies / str(index) / f"{shape}-{counts}"
                    shutil.copytree(store, copy)
                    for database in copy.glob("*.sqlite"):
                        host.load_afresh(database)
        for build in self.builds:
            host.load_afresh(build.timing)
            host.load_afresh(build.counting)
        self.started = datetime.now(timezone.utc)
        self.before = self.wait()

    def wait(self) -> float:
        """Waits for a quiet machine before the first run, and gives up on one that stays busy."""
        quiet, others = host.wait_until_quiet(0 if self.args.force else PATIENCE)
        if not quiet and not self.args.force:
            raise CampaignFailed(
                f"other programs keep {others:.1f} processors busy; close them, or --force and "
                "record nothing"
            )
        return others

    def spoilt(self, reading: host.Others) -> bool:
        """Whether the rounds `reading` covers have to be done again because other programs were at
        work. Waits for them to finish first. Past [`MOST_REPEATS`] the rounds are kept, and the
        load with them: the result then settles nothing."""
        others = reading.processors()
        over = others > stats.OTHERS_LIMIT and not self.args.force
        if over and self.repeats < MOST_REPEATS:
            self.repeats += 1
            print(
                f"up to round {self.round}: other programs kept {others:.1f} processors busy; "
                f"these runs are dropped and done again ({self.repeats} of {MOST_REPEATS})",
                flush=True,
            )
            host.wait_until_quiet(PATIENCE)
            return True
        if over and self.busiest <= stats.OTHERS_LIMIT:
            print("still busy; this campaign can no longer be recorded", flush=True)
        self.busiest = max(self.busiest, others)
        return False

    def one(self, run: tuple) -> dict:
        """Does one run, and takes back what it changed in the store."""
        _, index, shape, counts, cell, program = run
        store = str(self.copies / str(index) / f"{shape}-{counts}")
        path = str(getattr(self.builds[index], program))
        answer = host.run_json([path, "run", store, cell])
        if cell == "land":
            host.run_json([path, "restore", store])
        return answer

    def go(self, runs: list[tuple]) -> None:
        """Does `runs` in order. The load is read between rounds, and runs count only once the
        reading over them is in."""
        print(f"{len(runs)} runs", flush=True)
        rounds = [list(batch) for _, batch in groupby(runs, key=lambda run: run[0])]
        began, done = datetime.now(timezone.utc), 0
        while done < len(rounds):
            reading, held, at = host.Others(), [], done
            while at < len(rounds) and (at == done or reading.seconds() < READING):
                self.round = rounds[at][0][0]
                if self.round in (1, 2) or self.round % 25 == 0:
                    spent = (datetime.now(timezone.utc) - began).total_seconds()
                    print(f"round {self.round} after {spent:.0f} s", flush=True)
                held += [(run, self.one(run)) for run in rounds[at]]
                at += 1
            if self.spoilt(reading):
                continue
            for (number, index, shape, counts, cell, program), answer in held:
                name = f"{shape}/{counts}/{cell}"
                # Of two builds this is the comparison's to say: one of them is on trial.
                if len(self.builds) == 1 and stats.first_list_is_wrong(name, answer):
                    raise CampaignFailed(f"{name}: the first list is not what the app settled on")
                if number > 0:
                    record(self.cells[index], name, program, answer)
            done = at

    def settle(self) -> None:
        """Runs the cells the comparison cannot decide again, twice as often each time, until it can
        or each has [`stats.MOST_RUNS`]."""
        while True:
            cells = stats.runs_wanted(*self.results())
            if not cells:
                return
            print(f"undecided, running again: {', '.join(cells)}", flush=True)
            self.go(plan_again(cells, self.round + 1, len(self.builds)))
            for held in self.cells:
                for cell in cells:
                    held[cell]["run_again"] = True

    def finish(self) -> None:
        shutil.rmtree(self.copies, ignore_errors=True)

    def results(self) -> list[dict]:
        """One result file's content for each build."""
        mailboxes = list(self.seeds)

        def place(name: str) -> tuple[int, int]:
            mailbox, cell = name.rsplit("/", 1)
            return mailboxes.index(mailbox), ORDER.index(cell)

        return [
            {
                "schema": stats.SCHEMA,
                "machine": self.args.machine,
                **build.note,
                "recorded_at": self.started.isoformat(timespec="seconds"),
                "dataset": self.dataset,
                "architecture": build.about["architecture"],
                "others": {
                    "before": self.before,
                    "busiest": round(self.busiest, 2),
                    "repeats": self.repeats,
                },
                "forced": self.args.force,
                "seeded": self.seeds,
                "cells": {name: cells[name] for name in sorted(cells, key=place)},
            }
            for build, cells in zip(self.builds, self.cells)
        ]
