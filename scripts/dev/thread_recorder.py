#!/usr/bin/env python3
"""Record what a running macOS app's threads cost, once a second, until it quits.

    scripts/dev/thread_recorder.py --pid 1234 --out <directory>

Writes into <directory>:

    samples.jsonl   one line a second: CPU per thread with its name, memory, main-thread holds
    summary.txt     the reduction, rewritten every minute and at the end

Stops when the app quits or on Ctrl-C. It needs no root and no debugger, and never pauses the app:
CPU and names come from `proc_pidinfo`, which macOS answers for the user's own processes.

What each number is worth:

- **CPU** is the difference between two readings of a thread's own clock, so nothing between them is
  missed; 100% is one core. A thread that starts and ends between two readings has no reading of
  its own, and its share is the row "ended between readings".
- **Main-thread holds** come from the app (`MAILCAL_MAIN_THREAD_TRACE=1`, a debug build): how long a
  block put on the main queue waited, from 100 ms up, short by at most 50 ms. A sheet or alert
  opening or closing counts as one of 300 to 500 ms, its animation. Without that switch
  the summary says it has none, because from outside a blocked main thread looks idle.
- **Memory** is the footprint Activity Monitor shows, and the resident size beside it.

It reads the app's diagnostic log as it is written, so a rotation loses nothing, and keeps durations
only: no log line, folder or account handle is copied.
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import re
import sys
import time
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, TextIO

sys.path.insert(0, str(Path(__file__).resolve().parent))

import timings  # noqa: E402  (after the path insert, deliberately)

MAIN = "main thread"
UNNAMED = "(unnamed: system and dispatch threads)"
ENDED = "(ended between readings)"

HELD = re.compile(r"^main thread: held (?P<ms>\d+) ms$")
TRACE_ON = "main thread: trace on"
FEED = re.compile(r"^mail list feed: running as (?P<mode>\w+)")

# <sys/proc_info.h> and <sys/resource.h>
PROC_PIDTHREADID64INFO = 15
PROC_PIDLISTTHREADIDS = 28
RUSAGE_INFO_V2 = 2


class ThreadInfo(ctypes.Structure):
    """`struct proc_threadinfo`; its two times are nanoseconds."""

    _fields_ = [
        ("user_time", ctypes.c_uint64),
        ("system_time", ctypes.c_uint64),
        ("counters", ctypes.c_int32 * 8),
        ("name", ctypes.c_char * 64),
    ]


class RusageV2(ctypes.Structure):
    """`struct rusage_info_v2`; its two times are mach ticks."""

    _fields_ = [
        ("uuid", ctypes.c_uint8 * 16),
        ("user_time", ctypes.c_uint64),
        ("system_time", ctypes.c_uint64),
        ("wakeups_and_pageins", ctypes.c_uint64 * 3),
        ("wired_size", ctypes.c_uint64),
        ("resident_size", ctypes.c_uint64),
        ("phys_footprint", ctypes.c_uint64),
        ("rest", ctypes.c_uint64 * 10),
    ]


class Timebase(ctypes.Structure):
    _fields_ = [("numer", ctypes.c_uint32), ("denom", ctypes.c_uint32)]


@dataclass
class Reading:
    """Every clock of the process at one moment, in seconds of CPU."""

    at: float
    threads: dict[int, tuple[str, float]]
    process_cpu: float
    footprint: int
    resident: int


class Process:
    """One process, read through libproc."""

    def __init__(self, pid: int) -> None:
        self.pid = pid
        self.lib = ctypes.CDLL("/usr/lib/libSystem.dylib", use_errno=True)
        self.lib.proc_pidinfo.argtypes = [
            ctypes.c_int, ctypes.c_int, ctypes.c_uint64, ctypes.c_void_p, ctypes.c_int,
        ]  # fmt: skip
        base = Timebase()
        self.lib.mach_timebase_info(ctypes.byref(base))
        self.tick = base.numer / base.denom / 1e9

    def read(self) -> Reading | None:
        """The process now, or `None` once it is gone."""
        usage = RusageV2()
        if self.lib.proc_pid_rusage(self.pid, RUSAGE_INFO_V2, ctypes.byref(usage)) != 0:
            return None
        ids = (ctypes.c_uint64 * 4096)()
        size = self.lib.proc_pidinfo(self.pid, PROC_PIDLISTTHREADIDS, 0, ids, ctypes.sizeof(ids))
        if size <= 0:
            return None
        listed = sorted(ids[: size // 8])
        threads = {}
        for thread in listed:
            info = ThreadInfo()
            got = self.lib.proc_pidinfo(
                self.pid, PROC_PIDTHREADID64INFO, thread, ctypes.byref(info), ctypes.sizeof(info)
            )
            if got != ctypes.sizeof(info):
                continue  # it ended since the list was taken
            # Ids only grow, so the oldest is the one the process started on.
            name = MAIN if thread == listed[0] else info.name.decode(errors="replace") or UNNAMED
            threads[thread] = (name, (info.user_time + info.system_time) / 1e9)
        return Reading(
            at=time.monotonic(),
            threads=threads,
            process_cpu=(usage.user_time + usage.system_time) * self.tick,
            footprint=usage.phys_footprint,
            resident=usage.resident_size,
        )


def difference(before: Reading, after: Reading, start: float) -> dict[str, Any]:
    """One sample: what each thread used between two readings, as a percentage of one core."""
    span = after.at - before.at
    rows = []
    counted = 0.0
    for thread, (name, cpu) in after.threads.items():
        used = cpu - before.threads.get(thread, (name, 0.0))[1]
        counted += used
        percent = round(100 * used / span, 1)
        if percent > 0 or name == MAIN:
            rows.append([thread, name, percent])
    total = after.process_cpu - before.process_cpu
    rows.append([0, ENDED, round(max(0.0, 100 * (total - counted) / span), 1)])
    return {
        "t": round(after.at - start, 1),
        "span": round(span, 3),
        "cpu": round(100 * total / span, 1),
        "threads": rows,
        "footprint_mb": round(after.footprint / 1e6),
        "resident_mb": round(after.resident / 1e6),
    }


class LogTail:
    """The lines written to a rotating log after this was made."""

    def __init__(self, path: Path) -> None:
        self.path = path
        self.file: TextIO | None = None
        self.partial = ""
        if path.exists():
            self.file = path.open(errors="replace")
            self.file.seek(0, 2)

    def lines(self) -> list[str]:
        text = self.partial + (self.file.read() if self.file else "")
        # The app moves the full file aside and starts another, so what is left in the old one is
        # read above before the new one is opened.
        while self._rotated():
            if self.file:
                self.file.close()
            self.file = self.path.open(errors="replace")
            text += self.file.read()
        *whole, self.partial = text.split("\n")
        return whole

    def _rotated(self) -> bool:
        try:
            now = self.path.stat().st_ino
        except FileNotFoundError:
            return False
        return self.file is None or os.fstat(self.file.fileno()).st_ino != now


@dataclass
class Tally:
    """Everything the summary needs, added to one sample at a time."""

    seconds: float = 0
    samples: int = 0
    cpu: float = 0
    peak_cpu: float = 0
    # By thread name: the names' threads added together, and the busiest single one.
    used: dict[str, float] = field(default_factory=lambda: defaultdict(float))
    peak: dict[str, float] = field(default_factory=lambda: defaultdict(float))
    peak_single: dict[str, float] = field(default_factory=lambda: defaultdict(float))
    members: dict[str, set[int]] = field(default_factory=lambda: defaultdict(set))
    main_over: dict[int, float] = field(default_factory=lambda: {50: 0.0, 90: 0.0})
    pinned: float = 0
    footprint: int = 0
    resident: int = 0
    holds: list[tuple[int, float]] = field(default_factory=list)
    traced: bool = False
    feed: str = ""
    operations: dict[str, timings.Samples] = field(default_factory=dict)

    def sample(self, sample: dict[str, Any]) -> None:
        span = sample["span"]
        self.seconds += span
        self.samples += 1
        self.cpu += sample["cpu"] * span
        self.peak_cpu = max(self.peak_cpu, sample["cpu"])
        self.footprint = max(self.footprint, sample["footprint_mb"])
        self.resident = max(self.resident, sample["resident_mb"])
        by_name: dict[str, float] = defaultdict(float)
        for thread, name, percent in sample["threads"]:
            by_name[name] += percent
            self.peak_single[name] = max(self.peak_single[name], percent)
            self.members[name].add(thread)
        for name, percent in by_name.items():
            self.used[name] += percent * span
            self.peak[name] = max(self.peak[name], percent)
        for limit in self.main_over:
            if by_name[MAIN] > limit:
                self.main_over[limit] += span
        if any(percent > 90 for thread, _, percent in sample["threads"] if thread):
            self.pinned += span

    def log(self, line: str, at: float) -> int | None:
        """Takes one log line; the milliseconds of a main-thread hold, if it reports one."""
        record = timings.RECORD.match(line)
        # The client's own target has a dash in it, which the core's record pattern leaves out.
        body = record["body"] if record else line.partition("] ")[2]
        for name, ms in timings.classify(body):
            self.operations.setdefault(name, timings.Samples()).durations.append(ms)
        if body == TRACE_ON:
            self.traced = True
        elif feed := FEED.match(body):
            self.feed = feed["mode"]
        elif held := HELD.match(body):
            self.holds.append((int(held["ms"]), at))
            return int(held["ms"])
        return None


def clock(seconds: float) -> str:
    return f"{int(seconds) // 60}:{int(seconds) % 60:02}"


def render(tally: Tally, label: str) -> str:
    """The summary, as text."""
    if not tally.seconds:
        return f"{label}: nothing was recorded\n"
    out = [
        label,
        f"Recorded {clock(tally.seconds)} (min:s), {tally.samples} samples. "
        "100% is one core.",
        f"Mail list feed: {tally.feed or 'off (the log names no other mode)'}",
        "",
        f"Whole app       mean {tally.cpu / tally.seconds:.0f}%, peak {tally.peak_cpu:.0f}%",
        f"Memory          peak footprint {tally.footprint} MB, peak resident {tally.resident} MB",
        f"Main thread     above 50% for {tally.main_over[50]:.0f} s, "
        f"above 90% for {tally.main_over[90]:.0f} s",
        f"Any one thread  above 90% for {tally.pinned:.0f} s",
    ]
    if tally.holds:
        longest, at = max(tally.holds)
        out.append(
            f"Main held       longest {longest} ms (at {clock(at)}); "
            f"{len(tally.holds)} of 100 ms or more, "
            f"{sum(ms >= 250 for ms, _ in tally.holds)} of 250 ms or more, "
            f"{sum(ms >= 1000 for ms, _ in tally.holds)} of 1 s or more"
        )
    elif tally.traced:
        out.append("Main held       never for 100 ms or more")
    else:
        out.append("Main held       NOT MEASURED: the app's main-thread trace was not on")
    out += [
        "",
        f"{'Threads by name':<44} {'threads':>7} {'mean':>7} {'peak':>7} {'peak, one':>10}",
    ]
    for name in sorted(tally.used, key=lambda name: (name != MAIN, -tally.used[name])):
        members = "-" if name == ENDED else len(tally.members[name])
        out.append(
            f"{name:<44} {members:>7} {tally.used[name] / tally.seconds:>6.1f}% "
            f"{tally.peak[name]:>6.0f}% {tally.peak_single[name]:>9.0f}%"
        )
    if tally.operations:
        out.append(timings.render(tally.operations, "The core's own timings, from its log"))
    return "\n".join(out) + "\n"


def record(pid: int, out: Path, log: Path, label: str) -> Tally:
    process = Process(pid)
    tail = LogTail(log)
    tally = Tally()
    before = process.read()
    if before is None:
        raise SystemExit(f"no process {pid} of yours is running")
    start = before.at
    summary = out / "summary.txt"
    with (out / "samples.jsonl").open("w") as samples:
        try:
            while True:
                time.sleep(max(0.0, before.at + 1 - time.monotonic()))
                after = process.read()
                at = time.monotonic() - start
                held = [ms for line in tail.lines() if (ms := tally.log(line, at)) is not None]
                if after is None:
                    break
                sample = difference(before, after, start)
                if held:
                    sample["held_ms"] = held
                tally.sample(sample)
                samples.write(json.dumps(sample) + "\n")
                samples.flush()
                if tally.samples % 60 == 0:
                    summary.write_text(render(tally, label))
                before = after
        except KeyboardInterrupt:
            pass
    summary.write_text(render(tally, label))
    return tally


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--pid", type=int, required=True)
    parser.add_argument("--out", type=Path, required=True, help="the directory to write into")
    parser.add_argument("--log", type=Path, default=timings.DEFAULT_LOGS[0])
    parser.add_argument("--label", default="Thread recording")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    print(render(record(args.pid, args.out, args.log, args.label), args.label))
    print(f"Written to {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
