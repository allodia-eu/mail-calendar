#!/usr/bin/env python3
"""Times the mail list without a client, and compares two such recordings.

    scripts/dev/list-baseline.py run --machine linux-i7-6700hq     # a whole campaign, recorded
    scripts/dev/list-baseline.py compare OLD.json NEW.json         # against the budgets

    scripts/dev/list-baseline.py build --out DIR                   # keep this checkout's program
    scripts/dev/list-baseline.py judge --machine NAME --old DIR --new DIR

`run` builds `mailcal-bench`, seeds its mailboxes, runs every cell in a process of its own and
writes `docs/baselines/<machine>/`. What a cell measures: `crates/mailcal-bench/README.md`.

`judge` is how a change is judged: it runs two builds alternately in one campaign and compares
them. A recording from another week also holds what the system and the toolchain did since, which
is more than the 2 ms the budget turns on.

Exit codes of `compare` and `judge`: 0 within every budget, 1 past one, 2 refused, 3 undecided.

It needs no server, no account and no network. The machine must be otherwise idle: on power, with
other programs closed.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import platform
import random
import re
import shutil
import subprocess
import sys
from datetime import date, datetime, timezone
from pathlib import Path

import list_baseline_host as host
import list_baseline_stats as stats

ROOT = Path(__file__).resolve().parents[2]
RECORDS = "docs/baselines"
SHAPES = ["2013", "20013", "100013", "many", "deep"]
COUNTS = ["reported", "absent"]
# Runs of each cell, the discarded first round not included. `reach` counts rows, so it runs once,
# and only over mailboxes small enough to page through.
FIRST_LIST = ["launch", "open"]
FURTHER = ["page-1", "page-4", "land"]
REACHED = {"2013", "deep"}
SAMPLES = ["first_us", "settled_us", "peak_kib"]
# The app keeps three months of mail and the oldest seeded message is eighty days old.
KEEP_STORES_DAYS = 7
EXE = ".exe" if sys.platform == "win32" else ""


def fail(message: str) -> None:
    print(message, file=sys.stderr)
    raise SystemExit(2)


def git(*args: str) -> str:
    done = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=True)
    return done.stdout.strip()


def build(out: Path) -> Path:
    """Builds both programs of this checkout into `out`, with a note of what they are."""
    out.mkdir(parents=True, exist_ok=True)
    target = Path(
        json.loads(
            subprocess.run(
                ["cargo", "metadata", "--no-deps", "--format-version", "1"],
                cwd=ROOT,
                capture_output=True,
                text=True,
                check=True,
            ).stdout
        )["target_directory"]
    )
    for name, features in (("timing", []), ("counting", ["--features", "count-allocations"])):
        command = ["cargo", "build", "--release", "--locked", "-p", "mailcal-bench", *features]
        subprocess.run(command, cwd=ROOT, check=True)
        shutil.copy2(target / "release" / f"mailcal-bench{EXE}", out / f"{name}{EXE}")
    engine = re.search(r'^engine-api = .*rev = "([0-9a-f]+)"', (ROOT / "Cargo.toml").read_text(), re.M)
    note = {
        "sha": git("rev-parse", "HEAD"),
        "engine_sha": engine.group(1) if engine else None,
        "dirty": bool(git("status", "--porcelain", "--", ".", f":!{RECORDS}")),
        "rustc": subprocess.run(
            ["rustc", "--version"], cwd=ROOT, capture_output=True, text=True, check=True
        ).stdout.strip(),
    }
    (out / "build.json").write_text(json.dumps(note, indent=2) + "\n", newline="\n")
    return out


class Build:
    """A pair of programs made by [`build`]."""

    def __init__(self, directory: Path):
        self.note = json.loads((directory / "build.json").read_text())
        self.timing = directory / f"timing{EXE}"
        self.counting = directory / f"counting{EXE}"
        self.about = host.run_json([str(self.timing), "describe"])
        if not self.about["optimised"] or self.about["counts_allocations"]:
            fail(f"{self.timing} is not a build to time")
        self.key = hashlib.sha256(self.timing.read_bytes()).hexdigest()[:12]


def seeded(work: Path, by: Build, shape: str, counts: str) -> Path:
    """The store of one mailbox, seeded by `by` unless a recent one is there."""
    store = work / "stores" / f"{by.key}-{shape}-{counts}"
    note = store / "seeded.json"
    today = datetime.now(timezone.utc).date()
    if note.exists():
        day = date.fromisoformat(json.loads(note.read_text())["day"])
        if (today - day).days <= KEEP_STORES_DAYS:
            return store
    shutil.rmtree(store, ignore_errors=True)
    print(f"seeding {shape}, counts {counts}", flush=True)
    before = datetime.now()
    host.run_json([str(by.timing), "seed", str(store), shape, counts, today.isoformat()])
    print(f"  {(datetime.now() - before).total_seconds():.0f} s", flush=True)
    return store


def plan(args: argparse.Namespace, builds: int) -> list[tuple]:
    """Every run in order: `(round, build, shape, counts, cell, program)`, shuffled within a round
    so that no cell and no build always follows the same one. Round 0 warms up."""
    rng = random.Random(1)
    wanted = {cell: args.first_runs for cell in FIRST_LIST} | {c: args.further_runs for c in FURTHER}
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
                        batch.append((*at, "reach", "timing"))
        rng.shuffle(batch)
        runs += batch
    return runs


def record(cells: dict, name: str, program: str, answer: dict) -> None:
    """Adds one run to its cell, refusing a list that differs from the cell's other runs."""
    exact = {key: answer[key] for key in ("rows", "total", "digest", "server_calls")}
    cell = cells.setdefault(name, {"exact": exact, "samples": {}})
    if cell["exact"] != exact:
        fail(f"{name}: two runs of one program differ: {cell['exact']} and {exact}")
    if program == "counting":
        for part in ("first", "settled"):
            counted = answer[f"{part}_allocations"]
            cell["samples"].setdefault(f"{part}_allocations", []).append(counted["count"])
            cell["samples"].setdefault(f"{part}_allocated_bytes", []).append(counted["bytes"])
    elif answer["first_us"] is not None:
        for key in SAMPLES:
            cell["samples"].setdefault(key, []).append(answer[key])


def campaign(args: argparse.Namespace, builds: list[Build]) -> list[dict]:
    """Seeds, times everything and answers one result per build."""
    dataset = builds[0].about["dataset"]
    if any(b.about["dataset"] != dataset for b in builds):
        fail("the two builds make different mailboxes")
    copies = args.work / "copies"
    shutil.rmtree(copies, ignore_errors=True)
    notes = {}
    # The first build seeds for both, as a person's store is written by the version they had. Each
    # build works on a copy of its own: a newer one may move the schema on.
    for shape in args.shapes:
        for counts in args.counts:
            store = seeded(args.work, builds[0], shape, counts)
            notes[f"{shape}/{counts}"] = json.loads((store / "seeded.json").read_text())
            for index in range(len(builds)):
                shutil.copytree(store, copies / str(index) / f"{shape}-{counts}")

    for each in builds:
        host.load_afresh(each.timing)
    quiet, before = host.wait_until_quiet(0 if args.force else 300)
    if not quiet and not args.force:
        fail(f"the machine is busy (load {before}); close other programs, or --force and lose it")
    runs = plan(args, len(builds))
    print(f"{len(runs)} runs, load {before}", flush=True)
    results = [{} for _ in builds]
    highest, current = before, 0
    started = datetime.now(timezone.utc)
    for number, index, shape, counts, cell, program in runs:
        if number != current:
            current = number
            highest = max(highest, host.load())
            if number in (1, 2) or number % 25 == 0:
                spent = (datetime.now(timezone.utc) - started).total_seconds()
                print(f"round {number} after {spent:.0f} s", flush=True)
        store = str(copies / str(index) / f"{shape}-{counts}")
        program_path = str(getattr(builds[index], program))
        answer = host.run_json([program_path, "run", store, cell])
        if cell == "land":
            host.run_json([program_path, "restore", store])
        if number > 0:
            record(results[index], f"{shape}/{counts}/{cell}", program, answer)
    shutil.rmtree(copies, ignore_errors=True)
    order = {name: at for at, name in enumerate([*FIRST_LIST, *FURTHER, "reach"])}
    return [
        {
            "schema": stats.SCHEMA,
            "machine": args.machine,
            **build.note,
            "recorded_at": started.isoformat(timespec="seconds"),
            "build": "release",
            "dataset": dataset,
            "architecture": platform.machine().lower(),
            "load": {"before": before, "highest": highest, "after": host.load()},
            "forced": args.force,
            "seeded": notes,
            "cells": {
                name: cells[name]
                for name in sorted(
                    cells,
                    key=lambda n: (list(notes).index(n.rsplit("/", 1)[0]), order[n.split("/")[-1]]),
                )
            },
        }
        for build, cells in zip(builds, results)
    ]


def write(path: Path, content: dict) -> Path:
    """Writes `content` with each list of samples on one line, so a diff is by cell."""
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(content, indent=1)
    text = re.sub(r"\[\s+([\d,\s]+?)\s+\]", lambda m: "[" + re.sub(r"\s+", "", m[1]) + "]", text)
    path.write_text(text + "\n", newline="\n")
    return path


def why_not_recorded(args: argparse.Namespace, result: dict) -> str | None:
    """What keeps a campaign out of the repository's records."""
    if result["dirty"]:
        return "the checkout has changes that are not committed"
    if args.force:
        return "--force was given"
    if any(getattr(args, kind) < fewest for kind, fewest in DEFAULTS.items()):
        return "there were fewer runs than a recording takes"
    if args.shapes != SHAPES or args.counts != COUNTS:
        return "not every mailbox was timed"
    return None


def command_run(args: argparse.Namespace) -> int:
    result = campaign(args, [Build(build(args.work / "build"))])[0]
    print(stats.summary(result))
    reason = why_not_recorded(args, result)
    directory = args.work / "results" if reason else ROOT / RECORDS / args.machine
    if reason is None:
        write(directory / "machine.json", host.describe(args.machine))
    path = write(directory / f"{result['sha'][:12]}-core.json", result)
    print(f"\nnot recorded, {reason}: {path}" if reason else f"\nrecorded: {path}")
    return 0


def command_judge(args: argparse.Namespace) -> int:
    old, new = campaign(args, [Build(args.old), Build(args.new)])
    results = args.work / "results"
    print(write(results / "old.json", old), write(results / "new.json", new))
    return report(old, new)


def report(old: dict, new: dict) -> int:
    try:
        lines = stats.compare(old, new)
    except stats.Refused as refusal:
        fail(f"not comparable: {refusal}")
    print(stats.table(lines))
    return stats.exit_code(lines)


def command_compare(args: argparse.Namespace) -> int:
    return report(json.loads(args.old.read_text()), json.loads(args.new.read_text()))


def command_build(args: argparse.Namespace) -> int:
    print(build(args.out.resolve()))
    return 0


def machine_name(text: str) -> str:
    """A machine's name in the records, which are public: its kind, never its host name."""
    if not re.fullmatch(r"[a-z0-9]+(-[a-z0-9]+)*", text):
        raise argparse.ArgumentTypeError("lower-case words joined by hyphens, such as mac-m2")
    if text == platform.node().lower().split(".")[0]:
        raise argparse.ArgumentTypeError("name the kind of machine, not this one's host name")
    return text


def one_of(known: list[str]):
    def parse(text: str) -> list[str]:
        chosen = known if text == "all" else text.split(",")
        if unknown := [name for name in chosen if name not in known]:
            raise argparse.ArgumentTypeError(f"{unknown[0]} is not one of {', '.join(known)}")
        return chosen

    return parse


DEFAULTS = {"first_runs": 150, "further_runs": 60, "counting_runs": 10}


def parser() -> argparse.ArgumentParser:
    top = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = top.add_subparsers(required=True)
    timed = argparse.ArgumentParser(add_help=False)
    timed.add_argument("--machine", type=machine_name, required=True)
    timed.add_argument("--shapes", type=one_of(SHAPES), default=SHAPES, help="comma-separated")
    timed.add_argument("--counts", type=one_of(COUNTS), default=COUNTS, help="comma-separated")
    timed.add_argument("--first-runs", type=int, help="runs of launch and open")
    timed.add_argument("--further-runs", type=int, help="runs of page-1, page-4 and land")
    timed.add_argument("--counting-runs", type=int, help="runs that count allocations")
    timed.set_defaults(**DEFAULTS)
    timed.add_argument(
        "--work",
        type=lambda text: Path(text).expanduser().resolve(),
        default=ROOT / "target" / "list-baseline",
        help="stores and results; several gigabytes, on a disk and not in memory",
    )
    timed.add_argument("--force", action="store_true", help="time on a busy machine; not recorded")

    run = commands.add_parser("run", parents=[timed], help="time this checkout and record it")
    run.set_defaults(command=command_run)
    judge = commands.add_parser("judge", parents=[timed], help="time two builds alternately")
    judge.add_argument("--old", type=Path, required=True, help="a directory made by build")
    judge.add_argument("--new", type=Path, required=True, help="a directory made by build")
    judge.set_defaults(command=command_judge)
    compare = commands.add_parser("compare", help="compare two result files")
    compare.add_argument("old", type=Path)
    compare.add_argument("new", type=Path)
    compare.set_defaults(command=command_compare)
    make = commands.add_parser("build", help="build this checkout's programs into a directory")
    make.add_argument("--out", type=Path, required=True)
    make.set_defaults(command=command_build)
    return top


def main() -> int:
    args = parser().parse_args()
    try:
        return args.command(args)
    except host.RunFailed as failure:
        fail(str(failure))


if __name__ == "__main__":
    raise SystemExit(main())
