# Recorded timings of the mail list

One directory per kind of machine, named for its hardware (`linux-i7-6700hq`), never for its owner
or its host name:

- `machine.json`: processor, memory, system.
- `<commit>-core.json`: one campaign of
  [`scripts/dev/list-baseline.py run`](../../scripts/dev/list-baseline.py) at that commit, with every
  sample. Only a full campaign of a clean checkout on a quiet machine is written here.

What a cell measures, and what the figures leave out:
[`crates/mailcal-bench/README.md`](../../crates/mailcal-bench/README.md).

## Judging a change

Budgets, on the median and on the 95th percentile:

- the time to the first list, and for a landed change also the time until all its work is done: 10%
  more, or 2 ms where that is more;
- memory that is no file's, at the end and, on Linux and Android, at its peak (each run's peak less
  the file pages it held at the end): 10% more. Where a system does not tell files apart, the whole
  peak;
- the server is not asked more often;
- the first list shows the rows the app settles on, in every cell but `land`;
- no fewer rows, in the first list or at the end, and no shorter reach. A lower total is a breach only
  in `reach-client`: elsewhere it may count no more than what the app has read so far.

Where the new build shows more rows in a cell, that cell's time and memory are undecided: it did more
work. More runs do not settle that; read the figures.

The rest is recorded and not judged.

**Do not judge a change against a recording.** Between two days the system, its temperature and the
toolchain move a time by more than 2 ms. Run both builds in one campaign:

```sh
scripts/dev/list-baseline.py build --out ../old    # in a checkout of the old commit
scripts/dev/list-baseline.py build --out ../new    # in a checkout of the new one
scripts/dev/list-baseline.py judge --machine linux-i7-6700hq --old ../old --new ../new
```

`judge` runs the cells it cannot decide again, doubling their runs up to 480 of each build, before it
answers. While other programs are at work it drops the runs it was doing, waits, and does them again,
as `run` does, up to ten times in a campaign. `judge` and `compare` exit with 0 within every budget, 1 past one, 2 when refused and 3 when
undecided.

- **Refused:** another machine, architecture, build profile or set of mailboxes, or a cell or metric
  that only one of the two has.
- **Undecided:** a median of fewer than 20 runs, a 95th percentile of fewer than 60, or a difference
  so close to the limit that the interval lies on both sides of it. The interval is the 95% one, and
  the 99% one for a cell that was run again, because each further look is another chance to be wrong
  by luck. Always when a result was forced, came from a checkout with changes that were not
  committed, or still shared the machine with other programs, using more than one processor, after
  the ten repeats. Undecided is not a pass.

On macOS a memory verdict is weak: only the whole peak is known, mapped files included, and those
follow the page cache as much as the code.
