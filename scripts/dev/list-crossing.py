#!/usr/bin/env python3
"""Runs and sums up the timing of a mail list crossing into a client (docs/list-crossing.md).

  list-crossing.py run <app> <results.jsonl> [<case>:<starts> ...]
  list-crossing.py android <serial> <package> <results.jsonl> [<case>:<starts> ...]
  list-crossing.py sum <results.jsonl>
"""

import json
import math
import os
import subprocess
import sys
from collections import defaultdict
from statistics import median

STARTS = ["Sync:5", "OneFlag:3", "SyncOf500:3", "SyncWithoutLong:3"]
FIRST = 20


def run(app, results, starts):
    app, results = os.path.abspath(app), os.path.abspath(results)
    for start in starts or STARTS:
        case, count = start.split(":")
        for _ in range(int(count)):
            env = {**os.environ, "MAILCAL_LIST_CROSSING": results, "MAILCAL_LIST_CROSSING_CASE": case}
            before = os.path.getsize(results) if os.path.exists(results) else 0
            subprocess.run([app], env=env, check=True, timeout=180)
            # A launch handed to a copy that already runs ends well and writes nothing.
            if not os.path.exists(results) or os.path.getsize(results) == before:
                sys.exit(f"{case}: the app wrote no results")


def run_android(serial, package, results, starts):
    def adb(*args, timeout=30):
        done = subprocess.run(
            ["adb", "-s", serial, *args], check=True, capture_output=True, text=True, timeout=timeout
        )
        return done.stdout.strip()

    output = f"/sdcard/Android/data/{package}/files/list-crossing.jsonl"
    adb("shell", "rm", "-f", output)
    for start in starts or STARTS:
        case, count = start.split(":")
        for _ in range(int(count)):
            # To the millisecond: a whole second would find the line of the launch before.
            since = adb("shell", "date '+%Y-%m-%d %H:%M:%S.%N'")[:23]
            activity = f"{package}/eu.allodia.mailcal.MainActivity"
            adb("shell", "am", "start", "-S", "-W", "-n", activity, "--es", "list_crossing", case)
            # Blocks until the app logs its one line, "done" or "failed".
            wait = ["logcat", "-v", "raw", "-m", "1", "-T", f"'{since}'", "-s", "MailcalCrossing"]
            said = adb("shell", *wait, timeout=240)
            focus = adb("shell", "dumpsys window | grep mCurrentFocus")
            print(said.splitlines()[-1], flush=True)
            if "done:" not in said or package not in focus:
                sys.exit(f"{case}: not a clean launch: {said} {focus}")
    adb("pull", output, results)
    adb("shell", "am", "force-stop", package)


def part_of(line):
    if line["call"] == "diff":
        return "core"
    if not line["paced"]:
        return "tight"
    return "warm" if line["round"] >= FIRST else "first 20"


def sum_up(results):
    parts = defaultdict(list)
    with open(results, encoding="utf-8") as lines:
        for line in map(json.loads, lines):
            parts[line["case"], part_of(line), line["call"]].append(line)
            if line["paced"] and line["round"] == 0:
                parts[line["case"], "first", line["call"]].append(line)
    print("| Case | Calls | Handed over | n | Median | p95 | Min | Max | Bytes | Collections |")
    print("|---|---|---|---:|---:|---:|---:|---:|---:|---:|")
    calls = ["whole", "window", "changes", "pane", "diff"]
    order = ["first", "first 20", "warm", "tight", "core"]
    cases = list(dict.fromkeys(case for case, _, _ in parts))
    for case, part, call in sorted(
        parts, key=lambda key: (cases.index(key[0]), order.index(key[1]), calls.index(key[2]))
    ):
        lines = parts[case, part, call]
        us = sorted(line["us"] for line in lines)
        p95 = us[math.ceil(0.95 * len(us)) - 1]
        numbers = [len(us), *(f"{value:.0f}" for value in (median(us), p95, us[0], us[-1]))]
        numbers += [f"{median(line['bytes'] for line in lines):.0f}"]
        numbers += [sum(line["collections"] for line in lines)]
        print(f"| {case} | {part} | {call} | {' | '.join(map(str, numbers))} |")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["run", app, results, *starts]:
            run(app, results, starts)
        case ["android", serial, package, results, *starts]:
            run_android(serial, package, results, starts)
        case ["sum", results]:
            sum_up(results)
        case _:
            sys.exit(__doc__)
