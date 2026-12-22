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

It then runs the cells it cannot decide again, up to 480 runs of each, before it answers.

Exit codes of `compare` and `judge`: 0 within every budget, 1 past one, 2 refused, 3 undecided.

It needs no server, no account and no network. The machine must be otherwise idle: on power, with
other programs closed.
"""

from __future__ import annotations

import argparse
import json
import platform
import re
import shutil
import subprocess
import sys
from pathlib import Path

import list_baseline_campaign as campaign
import list_baseline_host as host
import list_baseline_stats as stats

ROOT = Path(__file__).resolve().parents[2]
RECORDS = "docs/baselines"
PYTHON = (3, 10)


def fail(message: str) -> None:
    print(message, file=sys.stderr)
    raise SystemExit(2)


def git(*args: str) -> str:
    done = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=True)
    return done.stdout.strip()


def compile_bench(features: list[str]) -> dict:
    """Builds the bench and answers what cargo says of it: its path, and the profile it used."""
    command = ["cargo", "build", "--release", "--locked", "-p", "mailcal-bench", *features]
    command += ["--message-format", "json-render-diagnostics"]
    done = subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True)
    for line in done.stdout.splitlines():
        message = json.loads(line)
        if message.get("executable") and message["target"]["name"] == "mailcal-bench":
            return message
    raise host.RunFailed("cargo named no program for mailcal-bench")


def build(out: Path) -> Path:
    """Builds both programs of this checkout into `out`, with a note of what they are."""
    out.mkdir(parents=True, exist_ok=True)
    made = {}
    for name, features in (("timing", []), ("counting", ["--features", "count-allocations"])):
        made[name] = compile_bench(features)
        shutil.copy2(made[name]["executable"], out / f"{name}{campaign.EXE}")
    manifest = (ROOT / "Cargo.toml").read_text()
    engine = re.search(r'^engine-api = .*rev = "([0-9a-f]+)"', manifest, re.M)
    profile, kept = made["timing"]["profile"], ("opt_level", "debug_assertions", "overflow_checks")
    note = {
        "sha": git("rev-parse", "HEAD"),
        "engine_sha": engine.group(1) if engine else None,
        "dirty": bool(git("status", "--porcelain", "--", ".", f":!{RECORDS}")),
        "build": {key: profile[key] for key in kept},
        "rustc": subprocess.run(
            ["rustc", "--version"], cwd=ROOT, capture_output=True, text=True, check=True
        ).stdout.strip(),
    }
    (out / "build.json").write_text(json.dumps(note, indent=2) + "\n", newline="\n")
    return out


def write(path: Path, content: dict) -> Path:
    """Writes `content` with each list of samples on one line, so a diff is by cell."""
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(content, indent=1)
    text = re.sub(r"\[\s+([\d,\s]+?)\s+\]", lambda m: "[" + re.sub(r"\s+", "", m[1]) + "]", text)
    path.write_text(text + "\n", newline="\n")
    return path


def why_not_recorded(args: argparse.Namespace, result: dict) -> str | None:
    """What keeps a campaign out of the repository's records."""
    if doubts := stats.doubts(result):
        return doubts[0]
    if any(getattr(args, kind) < fewest for kind, fewest in DEFAULTS.items()):
        return "there were fewer runs than a recording takes"
    if args.shapes != campaign.SHAPES or args.counts != campaign.COUNTS:
        return "not every mailbox was timed"
    return None


def command_run(args: argparse.Namespace) -> int:
    going = campaign.Campaign(args, [campaign.Build(build(args.work / "build"))])
    going.prepare()
    going.go(campaign.plan(args, 1))
    going.finish()
    result = going.results()[0]
    print(stats.summary(result))
    reason = why_not_recorded(args, result)
    directory = args.work / "results" if reason else ROOT / RECORDS / args.machine
    if reason is None:
        write(directory / "machine.json", host.describe(args.machine))
    path = write(directory / f"{result['sha'][:12]}-core.json", result)
    print(f"\nnot recorded, {reason}: {path}" if reason else f"\nrecorded: {path}")
    return 0


def command_judge(args: argparse.Namespace) -> int:
    going = campaign.Campaign(args, [campaign.Build(args.old), campaign.Build(args.new)])
    # Before hours of runs, not after them.
    stats.check_comparable(*going.results())
    going.prepare()
    going.go(campaign.plan(args, 2))
    going.settle()
    going.finish()
    old, new = going.results()
    results = args.work / "results"
    print(write(results / "old.json", old), write(results / "new.json", new))
    return report(old, new)


def report(old: dict, new: dict) -> int:
    lines = stats.compare(old, new)
    print(stats.table(lines))
    pair = (("old", old), ("new", new))
    doubts = [f"{which}: {doubt}" for which, result in pair for doubt in stats.doubts(result)]
    if doubts:
        print("undecided whatever the lines say; " + "; ".join(doubts))
        return stats.EXIT_UNDECIDED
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
    for option, known in (("--shapes", campaign.SHAPES), ("--counts", campaign.COUNTS)):
        timed.add_argument(option, type=one_of(known), default=known, help="comma-separated")
    timed.add_argument("--first-runs", type=int, help="runs of launch and open")
    timed.add_argument("--further-runs", type=int, help="runs of the pages and of land")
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
    if sys.version_info < PYTHON:
        needed, found = ".".join(map(str, PYTHON)), platform.python_version()
        fail(f"this needs Python {needed} or newer, and {sys.executable} is {found}")
    args = parser().parse_args()
    try:
        return args.command(args)
    except (host.RunFailed, campaign.CampaignFailed) as failure:
        fail(str(failure))
    except stats.Refused as refusal:
        fail(f"not comparable: {refusal}")


if __name__ == "__main__":
    raise SystemExit(main())
