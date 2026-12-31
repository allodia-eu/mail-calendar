#!/usr/bin/env python3
"""Record what a running Linux client costs, once a second, until it quits.

    scripts/dev/record-load.py --pid PID --out DIR [--agent SOCKET] [--log FILE [--log-from BYTES]]

Into DIR:

    samples.jsonl   one line a second: CPU per thread, resident memory, the longest main-loop wait
    app.log         the diagnostic log from --log-from on, kept whole across the app's rotations
    summary.txt     what is printed at the end, when the app quits or on Ctrl+C

The samples and the summary hold numbers and thread names. app.log stays on this machine: an error in
it quotes what a server answered, which can name a folder or an address.

**CPU** is `/proc/PID/task/*/stat`: 100% is one core. The main thread, the one GTK runs on, is the
thread whose id is the pid, and is listed as `main`. The core and the engine share the async
runtime's threads, so no thread name tells those two apart. WebKit draws an open message in
processes of its own, which are not counted.

**The main-loop wait** is how long the app takes to answer a `ping` on its test agent
(docs/test-agent.md), asked every 50 ms. The main thread answers, so while something else holds it
the answer waits as a click would. A stall shorter than 50 ms can fall between two questions, and a
wait that is not over yet counts at its length so far. Without --agent it is not measured.
"""

from __future__ import annotations

import argparse
import json
import os
import signal
import socket
import sys
import threading
import time
from collections import defaultdict
from pathlib import Path
from typing import Any, BinaryIO

TICKS = os.sysconf("SC_CLK_TCK")
MAIN = "main"
PING_EVERY = 0.05
# A thread that never used this much of a core in any second is left out of the table.
QUIET_PERCENT = 1.0


def parse_stat(text: str) -> tuple[str, int]:
    """The name and the CPU ticks (user and system) of one `stat` line.

    The name is in brackets and may hold spaces and brackets itself, so the fields are counted
    from the last bracket.
    """
    name = text[text.index("(") + 1 : text.rindex(")")]
    fields = text[text.rindex(")") + 2 :].split()
    return name, int(fields[11]) + int(fields[12])


def read_threads(pid: int, proc: Path = Path("/proc")) -> dict[int, tuple[str, int]]:
    """Every thread's name and ticks; empty once the process is gone."""
    threads: dict[int, tuple[str, int]] = {}
    try:
        tasks = list((proc / str(pid) / "task").iterdir())
    except OSError:
        return threads
    for task in tasks:
        try:
            name, ticks = parse_stat((task / "stat").read_text())
        except (OSError, ValueError):
            continue  # It ended between the listing and the read.
        tid = int(task.name)
        threads[tid] = (MAIN if tid == pid else name, ticks)
    return threads


def read_process(pid: int, proc: Path = Path("/proc")) -> tuple[int, int, int] | None:
    """The process's ticks (ended threads included), and its memory now and at most, in KiB."""
    try:
        ticks = parse_stat((proc / str(pid) / "stat").read_text())[1]
        status = (proc / str(pid) / "status").read_text()
    except (OSError, ValueError):
        return None
    fields = dict(line.split(":", 1) for line in status.splitlines() if ":" in line)
    if "VmRSS" not in fields:
        return None  # A process that has exited and was not collected yet has no memory.
    return ticks, int(fields["VmRSS"].split()[0]), int(fields["VmHWM"].split()[0])


def usage(
    before: dict[int, tuple[str, int]], after: dict[int, tuple[str, int]], seconds: float
) -> dict[str, float]:
    """Percent of a core per thread, keyed `tid name`. A thread that is new started from zero."""
    used = {}
    for tid, (name, ticks) in after.items():
        spent = ticks - before.get(tid, (name, 0))[1]
        if spent > 0:
            used[f"{tid} {name}"] = round(spent * 100 / TICKS / seconds, 1)
    return used


class MainLoop:
    """Asks the app's test agent for a sign of life and keeps the longest wait."""

    def __init__(self, endpoint: str) -> None:
        self._endpoint = endpoint
        self._lock = threading.Lock()
        self._asked: float | None = None
        self._longest: float | None = None
        threading.Thread(target=self._ask, daemon=True).start()

    def _ask(self) -> None:
        while True:
            try:
                with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as connection:
                    connection.connect(self._endpoint)
                    self._converse(connection.makefile("rwb"))
            except OSError:
                pass
            with self._lock:
                self._asked = None
            time.sleep(1)

    def _converse(self, stream: BinaryIO) -> None:
        while True:
            with self._lock:
                self._asked = time.monotonic()
            stream.write(b'{"verb":"ping"}\n')
            stream.flush()
            if not stream.readline():
                return
            with self._lock:
                self._longest = max(self._longest or 0.0, time.monotonic() - self._asked)
                self._asked = None
            time.sleep(PING_EVERY)

    def longest_ms(self) -> float | None:
        """The longest wait since this was last asked, one still going on included."""
        with self._lock:
            longest, self._longest = self._longest, None
            if self._asked is not None:
                longest = max(longest or 0.0, time.monotonic() - self._asked)
        return None if longest is None else round(longest * 1000, 1)


class LogCopy:
    """Follows a log that is renamed away when it is full, so what the app drops is still here."""

    def __init__(self, source: Path, copy: Path, start: int) -> None:
        self._source = source
        self._copy = copy.open("wb")
        self._open: BinaryIO | None = None
        self._start = start

    def catch_up(self) -> None:
        if self._open is None and not self._reopen(self._start):
            return
        assert self._open is not None
        self._copy.write(self._open.read())
        try:
            replaced = self._source.stat().st_ino != os.fstat(self._open.fileno()).st_ino
        except OSError:
            replaced = False
        if replaced:
            # What was written between the read above and the rename.
            self._copy.write(self._open.read())
            self._open.close()
            if self._reopen(0):
                self._copy.write(self._open.read())
        self._copy.flush()

    def close(self) -> None:
        self.catch_up()
        self._copy.close()
        if self._open:
            self._open.close()

    def _reopen(self, start: int) -> bool:
        try:
            self._open = self._source.open("rb")
        except OSError:
            self._open = None
            return False
        self._open.seek(start)
        self._start = 0
        return True


def summarize(samples: list[dict[str, Any]]) -> str:
    """The table and the figures a run is judged by."""
    if not samples:
        return "nothing was recorded: the app was gone before the first second ended\n"
    count = len(samples)
    main = [
        next((cpu for key, cpu in s["threads"].items() if key.split(" ", 1)[1] == MAIN), 0.0)
        for s in samples
    ]
    total = [s["cpu"] for s in samples]
    waits = [s["wait_ms"] for s in samples if s["wait_ms"] is not None]
    lines = [
        f"{count} samples over {samples[-1]['t']:.0f} s. 100% is one core.",
        "",
        f"whole app              mean {sum(total) / count:6.1f}%   peak {max(total):6.1f}%",
        f"main thread            mean {sum(main) / count:6.1f}%   peak {max(main):6.1f}%",
        f"main thread above 50%  {sum(cpu > 50 for cpu in main)} s",
        f"main thread above 90%  {sum(cpu > 90 for cpu in main)} s",
    ]
    if waits:
        worst = max((s for s in samples if s["wait_ms"] is not None), key=lambda s: s["wait_ms"])
        lines += [
            f"longest main-loop wait {worst['wait_ms']:.0f} ms, at {worst['t']:.0f} s",
            f"seconds with a wait    over 100 ms: {sum(w > 100 for w in waits)}, "
            f"over 250 ms: {sum(w > 250 for w in waits)}, over 1 s: {sum(w > 1000 for w in waits)}",
        ]
    else:
        lines.append("longest main-loop wait not measured: no test agent answered")
    lines += [f"peak memory            {samples[-1]['peak_mib']:.0f} MiB", ""]

    grouped: dict[str, list[float]] = defaultdict(lambda: [0.0] * count)
    single: dict[str, float] = defaultdict(float)
    ids: dict[str, set[str]] = defaultdict(set)
    for index, sample in enumerate(samples):
        for key, cpu in sample["threads"].items():
            tid, name = key.split(" ", 1)
            grouped[name][index] += cpu
            single[name] = max(single[name], cpu)
            ids[name].add(tid)
    lines += [
        "Threads of one name are added up; the last column is the busiest single one.",
        f"| {'Thread':<16} | {'seen':>4} | {'mean':>7} | {'peak':>7} | {'one, peak':>9} |",
        f"|{'-' * 18}|{'-' * 6}|{'-' * 9}|{'-' * 9}|{'-' * 11}|",
    ]
    for name, cpu in sorted(grouped.items(), key=lambda item: -sum(item[1])):
        if max(cpu) < QUIET_PERCENT:
            continue
        lines.append(
            f"| {name:<16} | {len(ids[name]):>4} | {sum(cpu) / count:>6.1f}% | "
            f"{max(cpu):>6.1f}% | {single[name]:>8.1f}% |"
        )
    return "\n".join(lines) + "\n"


def record(args: argparse.Namespace) -> list[dict[str, Any]]:
    args.out.mkdir(parents=True, exist_ok=True)
    log = LogCopy(args.log, args.out / "app.log", args.log_from) if args.log else None
    loop = MainLoop(args.agent) if args.agent else None
    samples: list[dict[str, Any]] = []
    started = before_at = time.monotonic()
    process, threads = read_process(args.pid), read_threads(args.pid)
    with (args.out / "samples.jsonl").open("w", encoding="utf-8") as out:
        try:
            while process is not None:
                time.sleep(max(0.0, started + len(samples) + 1 - time.monotonic()))
                now = time.monotonic()
                next_process, next_threads = read_process(args.pid), read_threads(args.pid)
                if log:
                    log.catch_up()
                if next_process is None:
                    break
                seconds = now - before_at
                sample = {
                    "t": round(now - started, 1),
                    "cpu": round((next_process[0] - process[0]) * 100 / TICKS / seconds, 1),
                    "rss_mib": round(next_process[1] / 1024, 1),
                    "peak_mib": round(next_process[2] / 1024, 1),
                    "wait_ms": loop.longest_ms() if loop else None,
                    "threads": usage(threads, next_threads, seconds),
                }
                samples.append(sample)
                out.write(json.dumps(sample) + "\n")
                out.flush()
                process, threads, before_at = next_process, next_threads, now
        except KeyboardInterrupt:
            print()
    if log:
        log.close()
    return samples


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--pid", type=int, required=True)
    parser.add_argument("--out", type=Path, required=True, help="the directory to write into")
    parser.add_argument("--agent", help="the socket the app was given in MAILCAL_TEST_AGENT")
    parser.add_argument("--log", type=Path, help="the app's diagnostic log")
    parser.add_argument("--log-from", type=int, default=0, metavar="BYTES")
    args = parser.parse_args()
    if read_process(args.pid) is None:
        parser.error(f"no process {args.pid}")
    # A closed terminal ends the recording as Ctrl+C does, with its summary written. Ctrl+C is named
    # too, because a process started in the background inherits it ignored.
    for ending in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(ending, signal.default_int_handler)
    summary = summarize(record(args))
    (args.out / "summary.txt").write_text(summary, encoding="utf-8")
    print(summary, end="")
    return 0


if __name__ == "__main__":
    sys.exit(main())
