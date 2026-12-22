"""The verdict of `list-baseline.py compare`: did the mail list get slower or larger?

Raw samples in, one line per cell and metric out. Statistics are worked out here and never stored,
so a rule can change without a new run.
"""

from __future__ import annotations

import random
from dataclasses import dataclass

SCHEMA = 2

# A regression is judged against whichever is larger, 10% of the old value or 2 ms.
RELATIVE = 0.10
ABSOLUTE_US = 2_000

# Below these a statistic is one or two unlucky runs, and undecided.
MEDIAN_RUNS = 20
P95_RUNS = 60

# `judge` runs an undecided cell again, doubling its runs, up to this many of each build.
MOST_RUNS = 480

RESAMPLES = 2_000

# Processors that programs other than the runs may keep busy. An idle desktop reads 0.3 to 0.5, with
# or without the runs (Linux, eight threads); one compiler beside it passes 1.
OTHERS_LIMIT = 1.0

OK, BREACH, UNDECIDED, NOTED = "ok", "BREACH", "undecided", "noted"
EXIT_UNDECIDED = 3

# What does not vary between two runs of one program.
EXACT = ("rows", "total", "first_rows", "steps", "digest", "server_calls")

# metric: unit, divisor for printing, absolute allowance. Which are judged: [`is_judged`].
METRICS = {
    "first_us": ("ms", 1_000, ABSOLUTE_US),
    "settled_us": ("ms", 1_000, ABSOLUTE_US),
    "peak_kib": ("MiB", 1_024, 0),
    "anonymous_kib": ("MiB", 1_024, 0),
    "file_kib": ("MiB", 1_024, 0),
    "first_allocations": ("allocations", 1, 0),
    "first_allocated_bytes": ("MiB", 2**20, 0),
    "settled_allocations": ("allocations", 1, 0),
    "settled_allocated_bytes": ("MiB", 2**20, 0),
}


def is_judged(cell: str, metric: str, recorded: dict) -> bool:
    """Whether a metric has a budget, or is only printed."""
    if metric == "settled_us":
        # The first list after a change is made in memory; the store is read, and the list built
        # again, behind it.
        return cell.endswith("/land")
    if metric == "peak_kib":
        # The peak counts the mapped pages of the program and the database, which follow the page
        # cache and not the code.
        return "anonymous_kib" not in recorded
    return metric in ("first_us", "anonymous_kib")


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


def compare_metric(
    cell: str, metric: str, old: list[int], new: list[int], judged: bool
) -> list[Line]:
    """The median and the 95th percentile of one metric of one cell."""
    unit, divisor, allowance = METRICS[metric]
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
        elif fewest < enough:
            verdict, detail = UNDECIDED, f"{detail}, fewer than {enough}"
        else:
            verdict = judge(old, new, share, allowance)
        lines.append(Line(cell, f"{metric} {name}", verdict, detail))
    return lines


def compare_exact(cell: str, old: dict, new: dict) -> list[Line]:
    """What a run does not vary in: the server's requests and the rows shown. Fewer rows are quicker
    to show, so fewer is a breach and never a gain."""
    calls = (old["server_calls"], new["server_calls"])
    asked = BREACH if calls[1] > calls[0] else OK
    lines = [Line(cell, "server calls", asked, f"{calls[0]} -> {calls[1]}")]
    worse, differs = False, old["digest"] != new["digest"]
    parts = []
    for key, name in (("first_rows", "in the first list"), ("rows", "rows"), ("total", "total")):
        before, after = old[key], new[key]
        # `None` is a page that added no rows.
        worse |= (after or 0) < (before or 0)
        differs |= before != after
        if before is not None or after is not None:
            shown = ["no more rows" if n is None else str(n) for n in (before, after)]
            parts.append(f"{name} {shown[0]} -> {shown[1]}")
    if old["steps"] != new["steps"]:
        differs = True
        parts.append(f"pages {old['steps']} -> {new['steps']}")
    verdict = BREACH if worse else NOTED if differs else OK
    return [*lines, Line(cell, "rows shown", verdict, ", ".join(parts))]


def check_comparable(old: dict, new: dict) -> None:
    """Raises [`Refused`] for two results whose numbers do not belong beside each other."""
    for result in (old, new):
        if result.get("schema") != SCHEMA:
            raise Refused(f"a result file of schema {result.get('schema')}, not {SCHEMA}")
    for field in ("machine", "dataset", "build", "architecture"):
        if old[field] != new[field]:
            raise Refused(f"{field} differs: {old[field]} and {new[field]}")
    if unmatched := sorted(old["cells"].keys() ^ new["cells"].keys()):
        raise Refused(f"only one of the two has {', '.join(unmatched)}")


def doubts(result: dict) -> list[str]:
    """Why a result can settle nothing, however clear its samples look."""
    found = []
    if result["dirty"]:
        found.append("the checkout had changes that were not committed")
    if result["forced"]:
        found.append("--force was given")
    if result["others"]["busiest"] > OTHERS_LIMIT:
        found.append(f"other programs kept {result['others']['busiest']} processors busy")
    return found


def compare(old: dict, new: dict) -> list[Line]:
    """Every comparison between two results, in the old one's order."""
    check_comparable(old, new)
    lines = []
    for cell, before in old["cells"].items():
        after = new["cells"][cell]
        lines.extend(compare_exact(cell, before["exact"], after["exact"]))
        # A page that added rows on one side only was timed to its first list on that side only.
        added = [side["exact"]["first_rows"] is not None for side in (before, after)]
        one_sided = added[0] != added[1]
        for metric in METRICS:
            old_runs, new_runs = before["samples"].get(metric), after["samples"].get(metric)
            if old_runs and new_runs:
                judged = is_judged(cell, metric, before["samples"])
                lines.extend(compare_metric(cell, metric, old_runs, new_runs, judged))
            elif (old_runs or new_runs) and not (one_sided and metric.startswith("first_")):
                raise Refused(f"only one of the two has {metric} for {cell}")
    return lines


def runs_wanted(old: dict, new: dict) -> dict[str, int]:
    """How many more runs of each undecided cell to do: enough for the 95th percentile, then as many
    again as there are, never past [`MOST_RUNS`]."""
    wanted = {}
    for line in compare(old, new):
        if line.verdict != UNDECIDED:
            continue
        held = min(len(r["cells"][line.cell]["samples"]["settled_us"]) for r in (old, new))
        more = min(max(held, P95_RUNS - held), MOST_RUNS - held)
        if more > 0:
            wanted[line.cell] = more
    return wanted


def exit_code(lines: list[Line]) -> int:
    """0 within every budget, 1 past one, 3 when it takes more runs to say. 2 is a refusal."""
    verdicts = {line.verdict for line in lines}
    if BREACH in verdicts:
        return 1
    return EXIT_UNDECIDED if UNDECIDED in verdicts or not lines else 0


def table(lines: list[Line]) -> str:
    """The comparison to print, and its summary."""
    cell = max((len(line.cell) for line in lines), default=0)
    what = max((len(line.what) for line in lines), default=0)
    rows = [f"{ln.verdict:<9}  {ln.cell:<{cell}}  {ln.what:<{what}}  {ln.detail}" for ln in lines]
    count = {v: sum(ln.verdict == v for ln in lines) for v in (OK, BREACH, UNDECIDED)}
    counts = f"{count[OK]} within budget, {count[BREACH]} past it, {count[UNDECIDED]} undecided"
    return "\n".join([*rows, "", counts])


def summary(result: dict) -> str:
    """One result on its own: the rows, then median and 95th percentile of each metric."""
    rows = []
    for cell, held in result["cells"].items():
        exact = held["exact"]
        parts = [f"{exact['rows']} of {exact['total']} rows"]
        mailbox, name = cell.rsplit("/", 1)
        if name.startswith("reach"):
            parts.append(f"after {exact['steps']} pages")
            parts.append(f"the folder holds {result['seeded'][mailbox]['inbox_conversations']}")
        elif exact["first_rows"] is None:
            parts.append("no more rows")
        for metric, samples in held["samples"].items():
            unit, divisor, _ = METRICS[metric]
            ordered = sorted(samples)
            middle, tail = quantile(ordered, 0.5) / divisor, quantile(ordered, 0.95) / divisor
            parts.append(f"{metric} {middle:.1f}/{tail:.1f} {unit} n={len(ordered)}")
        rows.append(f"{cell}: " + "; ".join(parts))
    return "\n".join(rows)
