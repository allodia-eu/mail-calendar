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

Budget: the time to the first list and the peak memory. A median or 95th percentile may rise by 10%,
or by 2 ms where that is more; memory by 10%; the server may not be asked more often. The rest is
recorded and not judged.

**Do not judge a change against a recording.** Between two days the system, its temperature and the
toolchain move a time by more than 2 ms. Run both builds in one campaign:

```sh
scripts/dev/list-baseline.py build --out ../old    # in a checkout of the old commit
scripts/dev/list-baseline.py build --out ../new    # in a checkout of the new one
scripts/dev/list-baseline.py judge --machine linux-i7-6700hq --old ../old --new ../new
```

`judge` and `compare` exit with 0 within every budget, 1 past one, 2 when the two are not comparable
and 3 when undecided: too few runs, a cell that was not run, or a difference so close to the limit
that the 95% interval lies on both sides of it. Undecided is not a pass; more runs settle it.
