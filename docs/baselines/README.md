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
- memory that is no file's (the peak where a system does not tell that apart): 10% more;
- the server is not asked more often;
- no fewer rows, in the first list or at the end, no lower total and no shorter reach.

The rest is recorded and not judged.

**Do not judge a change against a recording.** Between two days the system, its temperature and the
toolchain move a time by more than 2 ms. Run both builds in one campaign:

```sh
scripts/dev/list-baseline.py build --out ../old    # in a checkout of the old commit
scripts/dev/list-baseline.py build --out ../new    # in a checkout of the new one
scripts/dev/list-baseline.py judge --machine linux-i7-6700hq --old ../old --new ../new
```

`judge` runs the cells it cannot decide again, doubling their runs up to 480 of each build, before it
answers. `judge` and `compare` exit with 0 within every budget, 1 past one, 2 when refused and 3 when
undecided.

- **Refused:** another machine, architecture, build profile or set of mailboxes, or a cell or metric
  that only one of the two has.
- **Undecided:** a median of fewer than 20 runs, a 95th percentile of fewer than 60, or a difference
  so close to the limit that the 95% interval lies on both sides of it. Always when a result was
  forced, came from a checkout with changes that were not committed, or shared the machine with other
  programs that kept more than half a processor busy. Undecided is not a pass.
