"""The verdict of `list-baseline.py compare`: did the mail list get slower or larger?

Raw samples in, one line per cell and metric out. Statistics are worked out here and never stored,
so a rule can change without a new run.
"""

from __future__ import annotations

import random
from dataclasses import dataclass

SCHEMA = 1

# A regression is judged against whichever is larger, 10% of the old value or 2 ms.
RELATIVE = 0.10
ABSOLUTE_US = 2_000

# Below these a statistic is one or two unlucky runs. The median is then undecided; the 95th
# percentile is printed and not judged.
MEDIAN_RUNS = 20
P95_RUNS = 60

RESAMPLES = 2_000

OK, BREACH, UNDECIDED, NOTED = "ok", "BREACH", "undecided", "noted"

# metric: unit, divisor for printing, absolute allowance, judged. Only the time to the first list is
# a budget; the time to the end of the work behind it is recorded beside it.
METRICS = {
    "first_us": ("ms", 1_000, ABSOLUTE_US, True),
    "settled_us": ("ms", 1_000, ABSOLUTE_US, False),
    "peak_kib": ("MiB", 1_024, 0, True),
    "first_allocations": ("allocations", 1, 0, False),
    "first_allocated_bytes": ("MiB", 2**20, 0, False),
    "settled_allocations": ("allocations", 1, 0, False),
    "settled_allocated_bytes": ("MiB", 2**20, 0, False),
}


class Refused(Exception):
    """The two files say nothing about each other."""


@dataclass(frozen=True)
class Line:
    """One comparison."""

    cell: str
    what: str
    verdict: str
    detail: str


def quantile(ascending: list[float], share: float) -> float:
    """The value `share` of the way through, interpolated between its neighbours."""
    at = share * (len(ascending) - 1)
    low = int(at)
    high = min(low + 1, len(ascending) - 1)
    return ascending[low] + (ascending[high] - ascending[low]) * (at - low)


def excess(old: float, new: float, allowance: float) -> float:
    """How far `new` is past what the budget allows over `old`; negative within it."""
    return new - old - max(RELATIVE * old, allowance)


def interval(old: list[int], new: list[int], share: float, allowance: float) -> tuple[float, float]:
    """The 95% bootstrap interval of [`excess`] at the quantile `share`. The same samples always
    give the same interval."""
    rng = random.Random(len(old) * 1_000_003 + len(new))
    drawn = sorted(
        excess(
            quantile(sorted(rng.choices(old, k=len(old))), share),
            quantile(sorted(rng.choices(new, k=len(new))), share),
            allowance,
        )
        for _ in range(RESAMPLES)
    )
    return quantile(drawn, 0.025), quantile(drawn, 0.975)


def judge(old: list[int], new: list[int], share: float, allowance: float) -> str:
    """Within the budget, past it, or too close to say."""
    low, high = interval(old, new, share, allowance)
    if low > 0:
        return BREACH
    return OK if high <= 0 else UNDECIDED


def compare_metric(cell: str, metric: str, old: list[int], new: list[int]) -> list[Line]:
    """The median and the 95th percentile of one metric of one cell."""
    unit, divisor, allowance, judged = METRICS[metric]
    fewest = min(len(old), len(new))
    lines = []
    for name, share, enough in (("median", 0.5, MEDIAN_RUNS), ("p95", 0.95, P95_RUNS)):
        before, after = quantile(sorted(old), share), quantile(sorted(new), share)
        change = f"{(after / before - 1) * 100:+.0f}%" if before else "from zero"
        detail = (
            f"{before / divisor:.1f} -> {after / divisor:.1f} {unit} ({change}), "
            f"{len(old)}/{len(new)} runs"
        )
        if not judged:
            verdict = NOTED
        elif fewest >= enough:
            verdict = judge(old, new, share, allowance)
        elif share == 0.5:
            verdict, detail = UNDECIDED, f"{detail}, fewer than {enough}"
        else:
            verdict, detail = NOTED, f"{detail}, fewer than {enough}"
        lines.append(Line(cell, f"{metric} {name}", verdict, detail))
    return lines


def compare_exact(cell: str, old: dict, new: dict) -> list[Line]:
    """What a run does not vary in: the server's requests and the rows shown."""
    calls = (old["server_calls"], new["server_calls"])
    lines = [
        Line(cell, "server calls", BREACH if calls[1] > calls[0] else OK, f"{calls[0]} -> {calls[1]}")
    ]
    # Different rows are not a regression, a repaired list shows more of them, but two times over
    # different lists are not the same measurement.
    if (old["rows"], old["total"], old["digest"]) != (new["rows"], new["total"], new["digest"]):
        counts = f"{old['rows']} of {old['total']} -> {new['rows']} of {new['total']}"
        lines.append(Line(cell, "rows shown", NOTED, f"the lists differ: {counts}"))
    return lines


def check_comparable(old: dict, new: dict) -> None:
    """Raises [`Refused`] for two files whose numbers do not belong beside each other."""
    for result in (old, new):
        if result.get("schema") != SCHEMA:
            raise Refused(f"a result file of schema {result.get('schema')}, not {SCHEMA}")
    for field in ("machine", "dataset", "build"):
        if old[field] != new[field]:
            raise Refused(f"{field} differs: {old[field]} and {new[field]}")


def compare(old: dict, new: dict) -> list[Line]:
    """Every comparison between two result files, in the old one's order."""
    check_comparable(old, new)
    lines = []
    for cell, before in old["cells"].items():
        after = new["cells"].get(cell)
        if after is None:
            # A cell that was not run must not read as one that passed.
            lines.append(Line(cell, "all", UNDECIDED, "not in the new result"))
            continue
        lines.extend(compare_exact(cell, before["exact"], after["exact"]))
        for metric in METRICS:
            old_runs, new_runs = before["samples"].get(metric), after["samples"].get(metric)
            if old_runs and new_runs:
                lines.extend(compare_metric(cell, metric, old_runs, new_runs))
            elif old_runs:
                lines.append(Line(cell, metric, UNDECIDED, "not in the new result"))
    return lines


def exit_code(lines: list[Line]) -> int:
    """0 within every budget, 1 past one, 3 when it takes more runs to say. 2 is a refusal."""
    verdicts = {line.verdict for line in lines}
    if BREACH in verdicts:
        return 1
    return 3 if UNDECIDED in verdicts or not lines else 0


def table(lines: list[Line]) -> str:
    """The comparison to print, and its summary."""
    cell = max((len(line.cell) for line in lines), default=0)
    what = max((len(line.what) for line in lines), default=0)
    rows = [f"{ln.verdict:<9}  {ln.cell:<{cell}}  {ln.what:<{what}}  {ln.detail}" for ln in lines]
    count = {v: sum(ln.verdict == v for ln in lines) for v in (OK, BREACH, UNDECIDED)}
    summary = f"{count[OK]} within budget, {count[BREACH]} past it, {count[UNDECIDED]} undecided"
    return "\n".join([*rows, "", summary])


def summary(result: dict) -> str:
    """One result file on its own: median and 95th percentile per cell."""
    rows = []
    for cell, held in result["cells"].items():
        parts = [f"{held['exact']['rows']} of {held['exact']['total']} rows"]
        for metric, samples in held["samples"].items():
            unit, divisor, _, _ = METRICS[metric]
            ordered = sorted(samples)
            middle, tail = quantile(ordered, 0.5) / divisor, quantile(ordered, 0.95) / divisor
            parts.append(f"{metric} {middle:.1f}/{tail:.1f} {unit} n={len(ordered)}")
        rows.append(f"{cell}: " + "; ".join(parts))
    return "\n".join(rows)
