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

## Running it on a Mac

The Release app from `clients/apple/Scripts/build-and-run.sh --macos`, once per process start:

```bash
open -n -W --env MAILCAL_LIST_CROSSING=1 --env MAILCAL_LIST_CROSSING_CASE=Sync AllodiaMail.app
```

The app times the calls on its main actor behind an empty window, opens no account, appends to
`~/.local/share/mailcal/list-crossing.jsonl` and quits. `list-crossing.py sum` reads that file; its
`run` starts the Windows app only. `open` hides a failure: check for 980 lines per start.

## Results on a Mac

An Apple M2 with 24 GB, macOS 27.3.1, on mains power, Low Power Mode off. It was left alone, but
not idle: a browser, the Claude app and a system monitor stayed open, with a load average of
1.3 to 3.6. Five process starts for `Sync`, three for each other case, as on Windows.

The median paced call takes 2.7 to 3.9 times the tight one for **whole** and 5 to 18 times
for **changes**, depending on the case. The likely cause is the processor's clock, or the kind of core, after
a pause; neither was measured. The tight run shows the work itself.

Swift has no garbage collector and the bytes were not measured, so both columns say n/a.

### Release

| Case | Calls | Handed over | n | Median | p95 | Min | Max | Bytes | Collections |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|
| Sync | first | whole | 5 | 9708 | 10918 | 6564 | 10918 | n/a | n/a |
| Sync | first | window | 5 | 9925 | 10739 | 9101 | 10739 | n/a | n/a |
| Sync | first | changes | 5 | 2469 | 3686 | 2301 | 3686 | n/a | n/a |
| Sync | first | pane | 5 | 858 | 888 | 490 | 888 | n/a | n/a |
| Sync | first 20 | whole | 100 | 10011 | 11210 | 6564 | 13056 | n/a | n/a |
| Sync | first 20 | window | 100 | 9897 | 11010 | 6624 | 11637 | n/a | n/a |
| Sync | first 20 | changes | 100 | 2906 | 3527 | 1320 | 3686 | n/a | n/a |
| Sync | first 20 | pane | 100 | 518 | 624 | 190 | 888 | n/a | n/a |
| Sync | warm | whole | 100 | 10180 | 11285 | 6809 | 12436 | n/a | n/a |
| Sync | warm | window | 100 | 9886 | 11362 | 7880 | 12170 | n/a | n/a |
| Sync | warm | changes | 100 | 2964 | 3544 | 1568 | 3745 | n/a | n/a |
| Sync | warm | pane | 100 | 500 | 575 | 182 | 626 | n/a | n/a |
| Sync | tight | whole | 1000 | 2726 | 3029 | 2674 | 9359 | n/a | n/a |
| Sync | tight | window | 1000 | 2678 | 2952 | 2623 | 8735 | n/a | n/a |
| Sync | tight | changes | 1000 | 513 | 574 | 505 | 2312 | n/a | n/a |
| Sync | tight | pane | 1000 | 55 | 68 | 54 | 256 | n/a | n/a |
| Sync | core | diff | 100 | 51 | 68 | 48 | 122 | n/a | n/a |
| OneFlag | first | whole | 3 | 9505 | 10129 | 9047 | 10129 | n/a | n/a |
| OneFlag | first | window | 3 | 10016 | 10831 | 9349 | 10831 | n/a | n/a |
| OneFlag | first | changes | 3 | 291 | 300 | 225 | 300 | n/a | n/a |
| OneFlag | first | pane | 3 | 472 | 520 | 372 | 520 | n/a | n/a |
| OneFlag | first 20 | whole | 60 | 9488 | 10918 | 6359 | 11419 | n/a | n/a |
| OneFlag | first 20 | window | 60 | 9383 | 10435 | 7337 | 10859 | n/a | n/a |
| OneFlag | first 20 | changes | 60 | 178 | 225 | 65 | 300 | n/a | n/a |
| OneFlag | first 20 | pane | 60 | 508 | 578 | 306 | 613 | n/a | n/a |
| OneFlag | warm | whole | 60 | 9411 | 10629 | 6364 | 11038 | n/a | n/a |
| OneFlag | warm | window | 60 | 9441 | 10703 | 6433 | 12626 | n/a | n/a |
| OneFlag | warm | changes | 60 | 182 | 218 | 65 | 255 | n/a | n/a |
| OneFlag | warm | pane | 60 | 521 | 583 | 200 | 612 | n/a | n/a |
| OneFlag | tight | whole | 600 | 2580 | 2887 | 2534 | 7714 | n/a | n/a |
| OneFlag | tight | window | 600 | 2529 | 2823 | 2482 | 9367 | n/a | n/a |
| OneFlag | tight | changes | 600 | 10 | 13 | 10 | 66 | n/a | n/a |
| OneFlag | tight | pane | 600 | 55 | 67 | 54 | 251 | n/a | n/a |
| OneFlag | core | diff | 60 | 28 | 35 | 28 | 47 | n/a | n/a |
| SyncOf500 | first | whole | 3 | 33499 | 33799 | 31419 | 33799 | n/a | n/a |
| SyncOf500 | first | window | 3 | 33540 | 33595 | 32185 | 33595 | n/a | n/a |
| SyncOf500 | first | changes | 3 | 3178 | 3380 | 2986 | 3380 | n/a | n/a |
| SyncOf500 | first | pane | 3 | 848 | 851 | 473 | 851 | n/a | n/a |
| SyncOf500 | first 20 | whole | 60 | 32282 | 34029 | 22824 | 34301 | n/a | n/a |
| SyncOf500 | first 20 | window | 60 | 31786 | 33797 | 26213 | 34855 | n/a | n/a |
| SyncOf500 | first 20 | changes | 60 | 3347 | 4371 | 1602 | 4443 | n/a | n/a |
| SyncOf500 | first 20 | pane | 60 | 511 | 586 | 234 | 851 | n/a | n/a |
| SyncOf500 | warm | whole | 60 | 32312 | 34193 | 20282 | 34992 | n/a | n/a |
| SyncOf500 | warm | window | 60 | 32029 | 33693 | 28065 | 34389 | n/a | n/a |
| SyncOf500 | warm | changes | 60 | 3373 | 4281 | 1579 | 4384 | n/a | n/a |
| SyncOf500 | warm | pane | 60 | 505 | 559 | 181 | 571 | n/a | n/a |
| SyncOf500 | tight | whole | 600 | 12124 | 12644 | 11907 | 19698 | n/a | n/a |
| SyncOf500 | tight | window | 600 | 12139 | 12640 | 11868 | 31727 | n/a | n/a |
| SyncOf500 | tight | changes | 600 | 656 | 697 | 634 | 1206 | n/a | n/a |
| SyncOf500 | tight | pane | 600 | 57 | 66 | 55 | 163 | n/a | n/a |
| SyncOf500 | core | diff | 60 | 163 | 197 | 161 | 238 | n/a | n/a |
| SyncWithoutLong | first | whole | 3 | 8240 | 9404 | 5312 | 9404 | n/a | n/a |
| SyncWithoutLong | first | window | 3 | 7522 | 7961 | 6668 | 7961 | n/a | n/a |
| SyncWithoutLong | first | changes | 3 | 3526 | 3590 | 2917 | 3590 | n/a | n/a |
| SyncWithoutLong | first | pane | 3 | 395 | 535 | 273 | 535 | n/a | n/a |
| SyncWithoutLong | first 20 | whole | 60 | 7941 | 9172 | 5312 | 9821 | n/a | n/a |
| SyncWithoutLong | first 20 | window | 60 | 7815 | 9542 | 5641 | 10671 | n/a | n/a |
| SyncWithoutLong | first 20 | changes | 60 | 2865 | 3579 | 1335 | 3593 | n/a | n/a |
| SyncWithoutLong | first 20 | pane | 60 | 505 | 586 | 244 | 605 | n/a | n/a |
| SyncWithoutLong | warm | whole | 60 | 7901 | 9247 | 4965 | 10672 | n/a | n/a |
| SyncWithoutLong | warm | window | 60 | 7742 | 8954 | 5008 | 9638 | n/a | n/a |
| SyncWithoutLong | warm | changes | 60 | 2821 | 3544 | 1351 | 3582 | n/a | n/a |
| SyncWithoutLong | warm | pane | 60 | 512 | 578 | 185 | 625 | n/a | n/a |
| SyncWithoutLong | tight | whole | 600 | 2034 | 2316 | 2015 | 5686 | n/a | n/a |
| SyncWithoutLong | tight | window | 600 | 1986 | 2263 | 1964 | 6453 | n/a | n/a |
| SyncWithoutLong | tight | changes | 600 | 510 | 589 | 506 | 3071 | n/a | n/a |
| SyncWithoutLong | tight | pane | 600 | 55 | 70 | 54 | 366 | n/a | n/a |
| SyncWithoutLong | core | diff | 60 | 44 | 56 | 43 | 88 | n/a | n/a |

## Running it on an iPhone

```bash
scripts/dev/device.sh build --release && scripts/dev/device.sh install --release
scripts/dev/device.sh run MAILCAL_LIST_CROSSING=1 MAILCAL_LIST_CROSSING_CASE=Sync
```

One launch per process start, with the phone unlocked; wait until the app has quit before the next.
`list-crossing.jsonl` is beside `mailcal.log` in the app's container, and the log holds the battery,
Low Power Mode, thermal state and display rate before and after each run.

## Results on an iPhone

An iPhone 13 Pro (A15), iOS 27.2.1, on the cable and charging at 100%, Low Power Mode off, thermal
state nominal before and after every start, a display of up to 120 Hz. The same number of starts as
on the Mac, and the same empty columns.

The median paced call takes 4.2 to 8.3 times the tight one for **whole** and 10 to 17 times for
**changes**, depending on the case. The likely cause is the one given for the Mac, and it was not
measured here either.

### Release, on the phone

| Case | Calls | Handed over | n | Median | p95 | Min | Max | Bytes | Collections |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|
| Sync | first | whole | 5 | 17814 | 18919 | 17600 | 18919 | n/a | n/a |
| Sync | first | window | 5 | 17479 | 18760 | 16970 | 18760 | n/a | n/a |
| Sync | first | changes | 5 | 6371 | 7512 | 4972 | 7512 | n/a | n/a |
| Sync | first | pane | 5 | 592 | 1444 | 560 | 1444 | n/a | n/a |
| Sync | first 20 | whole | 100 | 17391 | 22262 | 7335 | 22817 | n/a | n/a |
| Sync | first 20 | window | 100 | 17044 | 21214 | 7131 | 21921 | n/a | n/a |
| Sync | first 20 | changes | 100 | 4503 | 6235 | 1490 | 7512 | n/a | n/a |
| Sync | first 20 | pane | 100 | 561 | 656 | 350 | 1444 | n/a | n/a |
| Sync | warm | whole | 100 | 17257 | 22191 | 16155 | 22470 | n/a | n/a |
| Sync | warm | window | 100 | 17030 | 21887 | 15852 | 22354 | n/a | n/a |
| Sync | warm | changes | 100 | 4474 | 4555 | 1434 | 4625 | n/a | n/a |
| Sync | warm | pane | 100 | 551 | 597 | 514 | 664 | n/a | n/a |
| Sync | tight | whole | 1000 | 2311 | 2495 | 2301 | 16618 | n/a | n/a |
| Sync | tight | window | 1000 | 2269 | 2390 | 2259 | 16493 | n/a | n/a |
| Sync | tight | changes | 1000 | 438 | 467 | 434 | 4310 | n/a | n/a |
| Sync | tight | pane | 1000 | 48 | 53 | 47 | 502 | n/a | n/a |
| Sync | core | diff | 100 | 48 | 52 | 46 | 74 | n/a | n/a |
| OneFlag | first | whole | 3 | 17334 | 19618 | 16520 | 19618 | n/a | n/a |
| OneFlag | first | window | 3 | 16524 | 19789 | 16421 | 19789 | n/a | n/a |
| OneFlag | first | changes | 3 | 505 | 2010 | 452 | 2010 | n/a | n/a |
| OneFlag | first | pane | 3 | 586 | 690 | 578 | 690 | n/a | n/a |
| OneFlag | first 20 | whole | 60 | 16631 | 20728 | 15792 | 21379 | n/a | n/a |
| OneFlag | first 20 | window | 60 | 16416 | 20747 | 16006 | 21373 | n/a | n/a |
| OneFlag | first 20 | changes | 60 | 150 | 201 | 124 | 2010 | n/a | n/a |
| OneFlag | first 20 | pane | 60 | 560 | 606 | 518 | 3413 | n/a | n/a |
| OneFlag | warm | whole | 60 | 16600 | 20092 | 15585 | 21396 | n/a | n/a |
| OneFlag | warm | window | 60 | 16323 | 19237 | 7508 | 21118 | n/a | n/a |
| OneFlag | warm | changes | 60 | 146 | 168 | 118 | 200 | n/a | n/a |
| OneFlag | warm | pane | 60 | 547 | 596 | 513 | 635 | n/a | n/a |
| OneFlag | tight | whole | 600 | 2188 | 2415 | 2182 | 10072 | n/a | n/a |
| OneFlag | tight | window | 600 | 2142 | 2267 | 2136 | 20611 | n/a | n/a |
| OneFlag | tight | changes | 600 | 9 | 10 | 8 | 62 | n/a | n/a |
| OneFlag | tight | pane | 600 | 48 | 53 | 47 | 474 | n/a | n/a |
| OneFlag | core | diff | 60 | 30 | 42 | 29 | 52 | n/a | n/a |
| SyncOf500 | first | whole | 3 | 43056 | 46598 | 42120 | 46598 | n/a | n/a |
| SyncOf500 | first | window | 3 | 42464 | 43866 | 41797 | 43866 | n/a | n/a |
| SyncOf500 | first | changes | 3 | 6017 | 7507 | 5960 | 7507 | n/a | n/a |
| SyncOf500 | first | pane | 3 | 593 | 1407 | 577 | 1407 | n/a | n/a |
| SyncOf500 | first 20 | whole | 60 | 42692 | 49160 | 41667 | 50508 | n/a | n/a |
| SyncOf500 | first 20 | window | 60 | 42544 | 49976 | 41149 | 50653 | n/a | n/a |
| SyncOf500 | first 20 | changes | 60 | 5530 | 5649 | 5081 | 7507 | n/a | n/a |
| SyncOf500 | first 20 | pane | 60 | 578 | 608 | 531 | 1407 | n/a | n/a |
| SyncOf500 | warm | whole | 60 | 42928 | 50794 | 42190 | 50901 | n/a | n/a |
| SyncOf500 | warm | window | 60 | 42694 | 49619 | 42034 | 50651 | n/a | n/a |
| SyncOf500 | warm | changes | 60 | 5589 | 5676 | 5257 | 5708 | n/a | n/a |
| SyncOf500 | warm | pane | 60 | 569 | 602 | 527 | 622 | n/a | n/a |
| SyncOf500 | tight | whole | 600 | 10199 | 10300 | 10170 | 19345 | n/a | n/a |
| SyncOf500 | tight | window | 600 | 10154 | 10265 | 10123 | 36600 | n/a | n/a |
| SyncOf500 | tight | changes | 600 | 555 | 566 | 552 | 4891 | n/a | n/a |
| SyncOf500 | tight | pane | 600 | 48 | 49 | 47 | 104 | n/a | n/a |
| SyncOf500 | core | diff | 60 | 164 | 171 | 162 | 207 | n/a | n/a |
| SyncWithoutLong | first | whole | 3 | 16671 | 17964 | 16238 | 17964 | n/a | n/a |
| SyncWithoutLong | first | window | 3 | 13973 | 14636 | 13684 | 14636 | n/a | n/a |
| SyncWithoutLong | first | changes | 3 | 6769 | 7078 | 6388 | 7078 | n/a | n/a |
| SyncWithoutLong | first | pane | 3 | 573 | 1393 | 569 | 1393 | n/a | n/a |
| SyncWithoutLong | first 20 | whole | 60 | 14494 | 17641 | 13448 | 17964 | n/a | n/a |
| SyncWithoutLong | first 20 | window | 60 | 14225 | 16939 | 5391 | 17271 | n/a | n/a |
| SyncWithoutLong | first 20 | changes | 60 | 4523 | 6153 | 1504 | 7078 | n/a | n/a |
| SyncWithoutLong | first 20 | pane | 60 | 576 | 658 | 287 | 1393 | n/a | n/a |
| SyncWithoutLong | warm | whole | 60 | 14442 | 17666 | 5300 | 17765 | n/a | n/a |
| SyncWithoutLong | warm | window | 60 | 14150 | 17120 | 5272 | 17320 | n/a | n/a |
| SyncWithoutLong | warm | changes | 60 | 4492 | 4633 | 1519 | 4753 | n/a | n/a |
| SyncWithoutLong | warm | pane | 60 | 557 | 625 | 435 | 683 | n/a | n/a |
| SyncWithoutLong | tight | whole | 600 | 1741 | 1946 | 1731 | 14592 | n/a | n/a |
| SyncWithoutLong | tight | window | 600 | 1694 | 1958 | 1686 | 7579 | n/a | n/a |
| SyncWithoutLong | tight | changes | 600 | 437 | 500 | 435 | 2225 | n/a | n/a |
| SyncWithoutLong | tight | pane | 600 | 48 | 55 | 47 | 199 | n/a | n/a |
| SyncWithoutLong | core | diff | 60 | 42 | 46 | 40 | 63 | n/a | n/a |

## Running it on Android

A release build under an id of its own, so that it touches no installed app:

    MAILCAL_APP_ID=<id> clients/android/build-release.sh
    adb install clients/android/app/build/outputs/apk/play/release/app-play-release.apk
    python scripts/dev/list-crossing.py android <serial> <id> <results.jsonl>

Then `sum`. The app times the calls on its main thread behind an empty screen and opens no account.

## Results on Android

A Galaxy Note20 Ultra (SM-N986B), Android 13, on the cable at 84% and not charging, battery saver
off, thermal status 0 and the battery at 25 °C before and after. The screen was on and nothing else
was in front. Five process starts for `Sync`, three for each other case.

The package manager had compiled the app as it was installed, from a profile
(`speed-profile`, reason `install-speg-dm`), and that did not change during the run. Which of the
timed methods the profile covers was not checked.

Paced calls form one group, not two: the medians of the processes lie within 6% of each other. The
median warm paced call takes 3.2 to 7.4 times the tight one for **whole** and 4.8 to 10.9 times
for **changes**. The processor's clock and the core it ran on were not measured.

Bytes are the runtime's count for the whole process, which moves in steps of 16 KiB: a small call
reads as 0 or one step. Collections are those that ended inside a call. None did in a paced call; a
tight **whole** with one in it takes about 2.7 ms in `Sync`, against 1.5 without.

### Release, minified, on the phone

| Case | Calls | Handed over | n | Median | p95 | Min | Max | Bytes | Collections |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|
| Sync | first | whole | 5 | 13065 | 13613 | 9598 | 13613 | 332592 | 0 |
| Sync | first | window | 5 | 11154 | 12529 | 10373 | 12529 | 327680 | 0 |
| Sync | first | changes | 5 | 4038 | 4308 | 3560 | 4308 | 65536 | 0 |
| Sync | first | pane | 5 | 1477 | 4208 | 1168 | 4208 | 16384 | 0 |
| Sync | first 20 | whole | 100 | 10483 | 12475 | 8607 | 13613 | 327680 | 0 |
| Sync | first 20 | window | 100 | 10125 | 11640 | 4836 | 12529 | 327680 | 0 |
| Sync | first 20 | changes | 100 | 3071 | 3601 | 1917 | 4308 | 65536 | 0 |
| Sync | first 20 | pane | 100 | 1191 | 1419 | 376 | 4208 | 16384 | 0 |
| Sync | warm | whole | 100 | 10110 | 11693 | 3585 | 12613 | 327680 | 0 |
| Sync | warm | window | 100 | 10029 | 11570 | 2858 | 12844 | 311296 | 0 |
| Sync | warm | changes | 100 | 2955 | 3334 | 1726 | 3411 | 65536 | 0 |
| Sync | warm | pane | 100 | 1142 | 1302 | 386 | 1373 | 16384 | 0 |
| Sync | tight | whole | 1000 | 1518 | 2799 | 1157 | 8564 | 327680 | 88 |
| Sync | tight | window | 1000 | 1462 | 2731 | 1144 | 6370 | 327680 | 79 |
| Sync | tight | changes | 1000 | 379 | 994 | 271 | 2268 | 65536 | 8 |
| Sync | tight | pane | 1000 | 120 | 228 | 78 | 2138 | 16384 | 6 |
| Sync | core | diff | 100 | 133 | 207 | 126 | 270 | 0 | 0 |
| OneFlag | first | whole | 3 | 11619 | 11766 | 10667 | 11766 | 311296 | 0 |
| OneFlag | first | window | 3 | 10944 | 11522 | 10719 | 11522 | 294912 | 0 |
| OneFlag | first | changes | 3 | 2234 | 2328 | 1775 | 2328 | 16384 | 0 |
| OneFlag | first | pane | 3 | 4057 | 4393 | 3535 | 4393 | 16384 | 0 |
| OneFlag | first 20 | whole | 60 | 10221 | 11916 | 7920 | 13094 | 311296 | 0 |
| OneFlag | first 20 | window | 60 | 10125 | 11522 | 8384 | 16439 | 305592 | 0 |
| OneFlag | first 20 | changes | 60 | 1002 | 1414 | 658 | 2328 | 0 | 0 |
| OneFlag | first 20 | pane | 60 | 1166 | 1421 | 810 | 4393 | 16384 | 0 |
| OneFlag | warm | whole | 60 | 9760 | 10920 | 3342 | 12206 | 311296 | 0 |
| OneFlag | warm | window | 60 | 9746 | 10403 | 7656 | 11261 | 294912 | 0 |
| OneFlag | warm | changes | 60 | 950 | 1101 | 293 | 1182 | 0 | 0 |
| OneFlag | warm | pane | 60 | 1152 | 1341 | 866 | 1444 | 16384 | 0 |
| OneFlag | tight | whole | 600 | 1412 | 2740 | 1105 | 10064 | 311296 | 34 |
| OneFlag | tight | window | 600 | 1391 | 2972 | 1076 | 5508 | 311296 | 57 |
| OneFlag | tight | changes | 600 | 87 | 217 | 64 | 1048 | 0 | 0 |
| OneFlag | tight | pane | 600 | 113 | 257 | 75 | 1954 | 16384 | 3 |
| OneFlag | core | diff | 60 | 58 | 81 | 56 | 139 | 0 | 0 |
| SyncOf500 | first | whole | 3 | 26454 | 27888 | 25144 | 27888 | 1425408 | 0 |
| SyncOf500 | first | window | 3 | 24188 | 28242 | 23764 | 28242 | 1409024 | 0 |
| SyncOf500 | first | changes | 3 | 3428 | 3576 | 2846 | 3576 | 81920 | 0 |
| SyncOf500 | first | pane | 3 | 3189 | 3990 | 2863 | 3990 | 16384 | 0 |
| SyncOf500 | first 20 | whole | 60 | 24778 | 27565 | 18120 | 29167 | 1425408 | 0 |
| SyncOf500 | first 20 | window | 60 | 24569 | 27643 | 20548 | 29564 | 1425408 | 0 |
| SyncOf500 | first 20 | changes | 60 | 2340 | 3457 | 909 | 3601 | 73728 | 0 |
| SyncOf500 | first 20 | pane | 60 | 991 | 1221 | 760 | 3990 | 16384 | 0 |
| SyncOf500 | warm | whole | 60 | 24322 | 27639 | 19269 | 28737 | 1425408 | 0 |
| SyncOf500 | warm | window | 60 | 25037 | 27991 | 14816 | 29752 | 1425408 | 0 |
| SyncOf500 | warm | changes | 60 | 2220 | 3215 | 1732 | 3622 | 81920 | 0 |
| SyncOf500 | warm | pane | 60 | 983 | 1152 | 655 | 1232 | 16384 | 0 |
| SyncOf500 | tight | whole | 600 | 7548 | 9253 | 6536 | 22986 | 1425408 | 165 |
| SyncOf500 | tight | window | 600 | 7452 | 9410 | 6413 | 15964 | 1425408 | 143 |
| SyncOf500 | tight | changes | 600 | 461 | 801 | 319 | 2059 | 65536 | 6 |
| SyncOf500 | tight | pane | 600 | 142 | 236 | 82 | 870 | 16384 | 0 |
| SyncOf500 | core | diff | 60 | 764 | 877 | 738 | 962 | 0 | 0 |
| SyncWithoutLong | first | whole | 3 | 11094 | 11106 | 10642 | 11106 | 245760 | 0 |
| SyncWithoutLong | first | window | 3 | 8797 | 9550 | 8766 | 9550 | 254792 | 0 |
| SyncWithoutLong | first | changes | 3 | 4993 | 5259 | 4090 | 5259 | 65536 | 0 |
| SyncWithoutLong | first | pane | 3 | 1373 | 4460 | 1268 | 4460 | 16384 | 0 |
| SyncWithoutLong | first 20 | whole | 60 | 8813 | 10642 | 2570 | 12670 | 245760 | 0 |
| SyncWithoutLong | first 20 | window | 60 | 8577 | 9718 | 4638 | 10705 | 245760 | 0 |
| SyncWithoutLong | first 20 | changes | 60 | 3095 | 4024 | 937 | 5259 | 65536 | 0 |
| SyncWithoutLong | first 20 | pane | 60 | 1197 | 1518 | 906 | 4460 | 16384 | 0 |
| SyncWithoutLong | warm | whole | 60 | 8684 | 9341 | 5213 | 9965 | 245760 | 0 |
| SyncWithoutLong | warm | window | 60 | 8249 | 9422 | 6028 | 9993 | 245760 | 0 |
| SyncWithoutLong | warm | changes | 60 | 2972 | 3300 | 2351 | 3514 | 65536 | 0 |
| SyncWithoutLong | warm | pane | 60 | 1178 | 1389 | 981 | 2248 | 16384 | 0 |
| SyncWithoutLong | tight | whole | 600 | 1180 | 2357 | 885 | 5065 | 245760 | 38 |
| SyncWithoutLong | tight | window | 600 | 1127 | 2456 | 852 | 7167 | 245760 | 49 |
| SyncWithoutLong | tight | changes | 600 | 374 | 918 | 269 | 2205 | 65536 | 8 |
| SyncWithoutLong | tight | pane | 600 | 115 | 234 | 76 | 1370 | 16384 | 1 |
| SyncWithoutLong | core | diff | 60 | 120 | 167 | 115 | 293 | 0 | 0 |
