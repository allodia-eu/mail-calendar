# What a mail list costs crossing into a client

A measurement of handing over a list as a window of rows and then changes, against the whole
snapshot. This branch is not merged: the bindings link the bench.

## What is timed

`ListCrossing` (`crates/mailcal-bindings/src/list_crossing.rs`) seeds the bench's `2013` mailbox,
takes its threaded list before and after one sync through the core, and prepares every answer
before the first timed call. A call is the copy out of the core, the conversion, the crossing and
the native objects.

- **whole**: the snapshot, through the conversion `mailbox_list()` uses.
- **window**: the rows alone.
- **changes**: the ops, and applying them to the list already held.
- **pane**: the snapshot without rows, which is the folder pane's share of **whole**.
- **diff**: the core working the ops out, timed in Rust. No other row includes it.

| Case | Rows | Messages in them | Ops |
|---|---:|---:|---:|
| `Sync`: 17 new and 8 changed messages | 100 | 307 | 36 |
| `OneFlag` | 100 | 293 | 1 |
| `SyncOf500`: the same sync | 500 | 1350 | 38 |
| `SyncWithoutLong`: without the conversation of 90 | 100 | 218 | 36 |

The mailbox has one account and four folders, so **pane** is a small one. Drawing, and turning the
rows into what a view binds to, are not timed.

**Paced** calls are 250 ms apart, in shuffled rounds of the four; **first** and **first 20** are the
start of those, **warm** the 20 after. **Tight** calls follow with no pause. Times are microseconds;
bytes are managed allocations, the median of the calls; collections are the garbage collections that
fell inside a call, summed.

## Running it on Windows

`python scripts/dev/list-crossing.py run <Mailcal.exe> <results.jsonl>`, then `sum`. The app times
the calls on its UI thread in place of its window and opens no account.

## Results on Windows

An Intel i7-9700 desktop on mains power, the "Dell" power plan, minimum processor state 5%. In use
as a desktop, not idle: about 7% load from Docker and background programs. Five process starts for
`Sync`, three for each other case.

A paced call takes one of two times, about 0.8 or 3.7 ms for **whole** in `Sync`, in every process.
The likely cause is the processor's low clock between calls; the clock was not measured. Paced
medians therefore move with the mix of the two, and the minimum and the tight run show the work
itself.

### Release, compiled to native code

| Case | Calls | Handed over | n | Median | p95 | Min | Max | Bytes | Collections |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|
| Sync | first | whole | 5 | 1550 | 3976 | 1045 | 3976 | 317472 | 0 |
| Sync | first | window | 5 | 3857 | 4050 | 796 | 4050 | 314272 | 0 |
| Sync | first | changes | 5 | 325 | 1018 | 266 | 1018 | 58464 | 0 |
| Sync | first | pane | 5 | 116 | 191 | 66 | 191 | 3672 | 0 |
| Sync | first 20 | whole | 100 | 3008 | 4098 | 724 | 6881 | 317424 | 4 |
| Sync | first 20 | window | 100 | 2368 | 4119 | 684 | 6498 | 314224 | 6 |
| Sync | first 20 | changes | 100 | 517 | 886 | 157 | 1018 | 58416 | 0 |
| Sync | first 20 | pane | 100 | 114 | 154 | 38 | 191 | 3624 | 0 |
| Sync | warm | whole | 100 | 1377 | 3784 | 691 | 5700 | 317424 | 6 |
| Sync | warm | window | 100 | 1622 | 3835 | 691 | 5313 | 314224 | 4 |
| Sync | warm | changes | 100 | 665 | 826 | 156 | 872 | 58416 | 0 |
| Sync | warm | pane | 100 | 76 | 128 | 32 | 188 | 3624 | 0 |
| Sync | tight | whole | 1000 | 598 | 1039 | 572 | 2940 | 317424 | 50 |
| Sync | tight | window | 1000 | 594 | 1036 | 565 | 2966 | 314224 | 53 |
| Sync | tight | changes | 1000 | 114 | 162 | 109 | 2383 | 58416 | 6 |
| Sync | tight | pane | 1000 | 11 | 16 | 8 | 291 | 3624 | 1 |
| Sync | core | diff | 100 | 88 | 122 | 84 | 151 | 0 | 0 |
| OneFlag | first | whole | 3 | 3806 | 4146 | 2816 | 4146 | 301000 | 0 |
| OneFlag | first | window | 3 | 3871 | 3930 | 858 | 3930 | 297800 | 0 |
| OneFlag | first | changes | 3 | 96 | 170 | 75 | 170 | 1528 | 0 |
| OneFlag | first | pane | 3 | 457 | 481 | 163 | 481 | 3672 | 0 |
| OneFlag | first 20 | whole | 60 | 2643 | 3914 | 700 | 6019 | 300952 | 2 |
| OneFlag | first 20 | window | 60 | 3312 | 3877 | 660 | 5542 | 297752 | 3 |
| OneFlag | first 20 | changes | 60 | 66 | 102 | 22 | 170 | 1480 | 0 |
| OneFlag | first 20 | pane | 60 | 74 | 165 | 35 | 481 | 3624 | 0 |
| OneFlag | warm | whole | 60 | 2366 | 3713 | 674 | 5800 | 300952 | 4 |
| OneFlag | warm | window | 60 | 2426 | 3403 | 647 | 7981 | 297752 | 2 |
| OneFlag | warm | changes | 60 | 58 | 77 | 21 | 134 | 1480 | 0 |
| OneFlag | warm | pane | 60 | 63 | 123 | 32 | 125 | 3624 | 0 |
| OneFlag | tight | whole | 600 | 561 | 779 | 548 | 2760 | 300952 | 28 |
| OneFlag | tight | window | 600 | 555 | 893 | 543 | 2796 | 297752 | 29 |
| OneFlag | tight | changes | 600 | 4 | 6 | 3 | 29 | 1480 | 0 |
| OneFlag | tight | pane | 600 | 10 | 13 | 8 | 46 | 3624 | 0 |
| OneFlag | core | diff | 60 | 39 | 45 | 38 | 79 | 0 | 0 |
| SyncOf500 | first | whole | 3 | 7603 | 7959 | 6480 | 7959 | 1413864 | 0 |
| SyncOf500 | first | window | 3 | 12406 | 17488 | 10847 | 17488 | 1410664 | 0 |
| SyncOf500 | first | changes | 3 | 447 | 1141 | 265 | 1141 | 69424 | 0 |
| SyncOf500 | first | pane | 3 | 153 | 452 | 56 | 452 | 3672 | 0 |
| SyncOf500 | first 20 | whole | 60 | 6665 | 15281 | 2932 | 28923 | 1413816 | 15 |
| SyncOf500 | first 20 | window | 60 | 6452 | 15371 | 2963 | 21255 | 1410616 | 11 |
| SyncOf500 | first 20 | changes | 60 | 695 | 1009 | 177 | 12565 | 69376 | 1 |
| SyncOf500 | first 20 | pane | 60 | 76 | 128 | 34 | 452 | 3624 | 0 |
| SyncOf500 | warm | whole | 60 | 6043 | 10211 | 2942 | 17613 | 1413816 | 13 |
| SyncOf500 | warm | window | 60 | 6518 | 11392 | 2882 | 26235 | 1410616 | 13 |
| SyncOf500 | warm | changes | 60 | 615 | 917 | 182 | 6051 | 69376 | 1 |
| SyncOf500 | warm | pane | 60 | 114 | 126 | 35 | 130 | 3624 | 0 |
| SyncOf500 | tight | whole | 600 | 2666 | 4953 | 2542 | 5821 | 1413816 | 134 |
| SyncOf500 | tight | window | 600 | 2658 | 4959 | 2536 | 6982 | 1410616 | 136 |
| SyncOf500 | tight | changes | 600 | 140 | 160 | 131 | 1776 | 69376 | 9 |
| SyncOf500 | tight | pane | 600 | 13 | 18 | 8 | 50 | 3624 | 0 |
| SyncOf500 | core | diff | 60 | 235 | 328 | 229 | 377 | 0 | 0 |
| SyncWithoutLong | first | whole | 3 | 3659 | 3730 | 727 | 3730 | 238952 | 0 |
| SyncWithoutLong | first | window | 3 | 708 | 3098 | 634 | 3098 | 235752 | 0 |
| SyncWithoutLong | first | changes | 3 | 332 | 433 | 242 | 433 | 58464 | 0 |
| SyncWithoutLong | first | pane | 3 | 151 | 190 | 72 | 190 | 3672 | 0 |
| SyncWithoutLong | first 20 | whole | 60 | 1528 | 3243 | 549 | 5475 | 238904 | 1 |
| SyncWithoutLong | first 20 | window | 60 | 2255 | 3081 | 536 | 3127 | 235704 | 2 |
| SyncWithoutLong | first 20 | changes | 60 | 502 | 904 | 155 | 1832 | 58416 | 0 |
| SyncWithoutLong | first 20 | pane | 60 | 102 | 151 | 35 | 190 | 3624 | 0 |
| SyncWithoutLong | warm | whole | 60 | 1332 | 2844 | 547 | 7914 | 238904 | 3 |
| SyncWithoutLong | warm | window | 60 | 835 | 2734 | 520 | 7918 | 235704 | 3 |
| SyncWithoutLong | warm | changes | 60 | 260 | 794 | 159 | 803 | 58416 | 0 |
| SyncWithoutLong | warm | pane | 60 | 54 | 125 | 33 | 127 | 3624 | 0 |
| SyncWithoutLong | tight | whole | 600 | 450 | 634 | 432 | 2740 | 238904 | 25 |
| SyncWithoutLong | tight | window | 600 | 440 | 618 | 423 | 2455 | 235704 | 20 |
| SyncWithoutLong | tight | changes | 600 | 113 | 136 | 108 | 1986 | 58416 | 6 |
| SyncWithoutLong | tight | pane | 600 | 10 | 13 | 8 | 37 | 3624 | 0 |
| SyncWithoutLong | core | diff | 60 | 80 | 122 | 76 | 146 | 0 | 0 |

### Debug, not compiled to native code

Both halves are unoptimised, the core included.

| Case | Calls | Handed over | n | Median | p95 | Min | Max | Bytes | Collections |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|
| Sync | first | whole | 5 | 4385 | 23100 | 2523 | 23100 | 318376 | 0 |
| Sync | first | window | 5 | 4471 | 7871 | 2371 | 7871 | 315048 | 0 |
| Sync | first | changes | 5 | 3434 | 6343 | 2728 | 6343 | 58896 | 0 |
| Sync | first | pane | 5 | 12362 | 12867 | 657 | 12867 | 4920 | 0 |
| Sync | first 20 | whole | 100 | 4862 | 9483 | 1826 | 23100 | 318256 | 5 |
| Sync | first 20 | window | 100 | 3918 | 9276 | 1674 | 9891 | 314928 | 1 |
| Sync | first 20 | changes | 100 | 752 | 2938 | 378 | 7656 | 58704 | 4 |
| Sync | first 20 | pane | 100 | 197 | 437 | 102 | 12867 | 3816 | 0 |
| Sync | warm | whole | 100 | 4888 | 9439 | 1715 | 9564 | 318256 | 2 |
| Sync | warm | window | 100 | 5151 | 9210 | 1682 | 9552 | 314928 | 8 |
| Sync | warm | changes | 100 | 1342 | 1982 | 390 | 2008 | 58704 | 0 |
| Sync | warm | pane | 100 | 225 | 390 | 102 | 476 | 3816 | 0 |
| Sync | tight | whole | 1000 | 1610 | 2130 | 1538 | 6246 | 318256 | 57 |
| Sync | tight | window | 1000 | 1576 | 2049 | 1506 | 6126 | 314928 | 43 |
| Sync | tight | changes | 1000 | 312 | 385 | 296 | 1767 | 58704 | 12 |
| Sync | tight | pane | 1000 | 43 | 59 | 36 | 724 | 3816 | 2 |
| Sync | core | diff | 100 | 220 | 288 | 211 | 300 | 0 | 0 |
| OneFlag | first | whole | 3 | 8794 | 18925 | 3315 | 18925 | 301824 | 0 |
| OneFlag | first | window | 3 | 2958 | 6804 | 2578 | 6804 | 298496 | 0 |
| OneFlag | first | changes | 3 | 2288 | 2730 | 2112 | 2730 | 1752 | 0 |
| OneFlag | first | pane | 3 | 11650 | 17424 | 874 | 17424 | 4920 | 0 |
| OneFlag | first 20 | whole | 60 | 4191 | 9443 | 1626 | 18925 | 301704 | 3 |
| OneFlag | first 20 | window | 60 | 4752 | 8857 | 1643 | 9249 | 298376 | 3 |
| OneFlag | first 20 | changes | 60 | 111 | 240 | 57 | 2730 | 1560 | 0 |
| OneFlag | first 20 | pane | 60 | 237 | 494 | 104 | 17424 | 3816 | 0 |
| OneFlag | warm | whole | 60 | 4861 | 6636 | 1694 | 9162 | 301704 | 2 |
| OneFlag | warm | window | 60 | 5095 | 8666 | 1568 | 8970 | 298376 | 3 |
| OneFlag | warm | changes | 60 | 144 | 192 | 59 | 1117 | 1560 | 1 |
| OneFlag | warm | pane | 60 | 222 | 391 | 104 | 419 | 3816 | 0 |
| OneFlag | tight | whole | 600 | 1507 | 1890 | 1455 | 4565 | 301704 | 31 |
| OneFlag | tight | window | 600 | 1474 | 1791 | 1431 | 3729 | 298376 | 26 |
| OneFlag | tight | changes | 600 | 15 | 19 | 10 | 69 | 1560 | 0 |
| OneFlag | tight | pane | 600 | 42 | 49 | 36 | 157 | 3816 | 0 |
| OneFlag | core | diff | 60 | 144 | 192 | 141 | 211 | 0 | 0 |
| SyncOf500 | first | whole | 3 | 11066 | 24329 | 9448 | 24329 | 1417248 | 0 |
| SyncOf500 | first | window | 3 | 10331 | 11804 | 8482 | 11804 | 1413920 | 0 |
| SyncOf500 | first | changes | 3 | 6560 | 8054 | 3380 | 8054 | 69888 | 0 |
| SyncOf500 | first | pane | 3 | 12876 | 13481 | 2590 | 13481 | 4920 | 0 |
| SyncOf500 | first 20 | whole | 60 | 12121 | 30596 | 7296 | 32296 | 1417128 | 15 |
| SyncOf500 | first 20 | window | 60 | 12134 | 29489 | 7197 | 33656 | 1413800 | 9 |
| SyncOf500 | first 20 | changes | 60 | 1442 | 3380 | 444 | 8054 | 69696 | 3 |
| SyncOf500 | first 20 | pane | 60 | 178 | 463 | 105 | 13481 | 3816 | 0 |
| SyncOf500 | warm | whole | 60 | 11976 | 30710 | 7348 | 32798 | 1417128 | 13 |
| SyncOf500 | warm | window | 60 | 11499 | 27496 | 7214 | 30878 | 1413800 | 15 |
| SyncOf500 | warm | changes | 60 | 2246 | 2313 | 442 | 5627 | 69696 | 2 |
| SyncOf500 | warm | pane | 60 | 366 | 416 | 104 | 429 | 3816 | 0 |
| SyncOf500 | tight | whole | 600 | 7106 | 9494 | 6745 | 13417 | 1417128 | 139 |
| SyncOf500 | tight | window | 600 | 7080 | 9366 | 6743 | 13420 | 1413800 | 134 |
| SyncOf500 | tight | changes | 600 | 374 | 457 | 348 | 1720 | 69696 | 5 |
| SyncOf500 | tight | pane | 600 | 50 | 74 | 37 | 198 | 3816 | 1 |
| SyncOf500 | core | diff | 60 | 801 | 962 | 770 | 1032 | 0 | 0 |
| SyncWithoutLong | first | whole | 3 | 12889 | 13532 | 2123 | 13532 | 240800 | 0 |
| SyncWithoutLong | first | window | 3 | 4750 | 4902 | 2366 | 4902 | 236512 | 0 |
| SyncWithoutLong | first | changes | 3 | 3006 | 3707 | 2796 | 3707 | 58896 | 0 |
| SyncWithoutLong | first | pane | 3 | 1196 | 12523 | 930 | 12523 | 3960 | 0 |
| SyncWithoutLong | first 20 | whole | 60 | 3925 | 7225 | 1370 | 13532 | 239720 | 2 |
| SyncWithoutLong | first 20 | window | 60 | 3754 | 6392 | 1281 | 7431 | 236392 | 1 |
| SyncWithoutLong | first 20 | changes | 60 | 742 | 2226 | 376 | 3707 | 58704 | 0 |
| SyncWithoutLong | first 20 | pane | 60 | 190 | 494 | 100 | 12523 | 3816 | 0 |
| SyncWithoutLong | warm | whole | 60 | 3651 | 6370 | 1330 | 7281 | 239720 | 1 |
| SyncWithoutLong | warm | window | 60 | 3564 | 6935 | 1273 | 7163 | 236392 | 3 |
| SyncWithoutLong | warm | changes | 60 | 828 | 2023 | 384 | 5147 | 58704 | 2 |
| SyncWithoutLong | warm | pane | 60 | 164 | 380 | 103 | 430 | 3816 | 0 |
| SyncWithoutLong | tight | whole | 600 | 1208 | 1636 | 1168 | 2267 | 239720 | 23 |
| SyncWithoutLong | tight | window | 600 | 1169 | 1488 | 1131 | 3663 | 236392 | 21 |
| SyncWithoutLong | tight | changes | 600 | 307 | 403 | 295 | 930 | 58704 | 10 |
| SyncWithoutLong | tight | pane | 600 | 42 | 56 | 36 | 306 | 3816 | 0 |
| SyncWithoutLong | core | diff | 60 | 208 | 250 | 199 | 390 | 0 | 0 |
