---
name: apple-frame-budget
description: Measure the Apple calendar's frame budget on the Mac and a PHYSICAL iPhone/iPad (Release build, scripted motion) and profile the Mac main thread, via scripts/dev/calendar-perf-apple.sh. Use when it feels laggy, to compare builds, or before claiming a win.
---

# apple-frame-budget: the Apple calendar's frames, in numbers

The instrument is the app's frame trace (`CalendarFrameTrace.swift`): one line per burst of motion
with gaps at p50/p90/p99/worst, missed deadlines, what moved the grid and weeks built.
`MAILCAL_CALENDAR_TRACE=drive` opens the calendar and moves it identically every run (hours, days,
a two-axis zoom). The rule and its numbers: [`docs/calendar.md`](../../../docs/calendar.md) §7, §9.

```sh
scripts/dev/calendar-perf-apple.sh mac          # Release Mac app, one line per axis
scripts/dev/calendar-perf-apple.sh mac-profile  # the same run under the Time Profiler
scripts/dev/calendar-perf-apple.sh device       # the connected iPhone/iPad (unlocked)
```

Each builds first; `--no-build` measures what this checkout last built. Read **dropped %** and
**p99** per axis, never the median.

## The traps

- **A Debug core or Debug Swift build measures the wrong build.** The script builds the core with
  `build-core.sh --release --slices device,macos` (one core for Mac and phone), as does
  `device.sh build --release`. A simulator build afterwards rebuilds the core for its own slice.
- **A Release build opens on the mailbox with the developer's real accounts**, never the harness
  (`MAILCAL_DEV_ACCOUNT` is Debug-only). Drive mode opens the calendar itself; the plain trace
  (`MAILCAL_CALENDAR_TRACE=1`) does not.
- **One copy of the app on the Mac at a time**: the Release build and an installed copy share a
  store. The script refuses while another runs and quits its own after each run.
- **The phone must stay unlocked**: iOS refuses a launch when locked, and a lock mid-run backgrounds
  the app and stops the drive. The script checks before the build and again before the launch;
  auto-lock can catch you during the build.
- **Instruments' command line cannot reach an app on the phone** (by name, pid or launch), and a
  whole-device recording warms the phone and yields gigabytes `xctrace export` cannot read. On the
  phone the trace lines are the instrument; find the cost with `mac-profile` (`xctrace record
  --attach` works there), then confirm on the phone with `device`.
- **A `.trace` stores the recording process's environment, tokens included.** The script records
  with an empty one; never hand around a recording made from a shell.
- **Scripted motion compares builds; a hand judges feel.** The drive moves the grid's position
  directly, so it costs drawing only. Compare the same verb on the same machine. For feel, a hand
  with `MAILCAL_CALENDAR_TRACE=1` (`device.sh run MAILCAL_CALENDAR_TRACE=1`, then
  `device.sh logs --grep 'calendar frames'`); the person's verdict is data.
- **Load moves the numbers.** At a load average near 10 one build's zoom dropped 3.4% to 5.7%,
  against 0.4% quiet. The script prints the load: compare on a quiet machine, two or three runs each,
  in the same week (the drive starts from today).
- **The Time Profiler costs frames** (13.9% dropped zoom frames on one build). Read where time goes
  from `mac-profile`, how many frames drop from `mac`.

## Reading `mac-profile`

It prints the trace lines, the main thread's busy milliseconds per second, then per axis the share
of the four seconds the main thread was busy, its innermost busy frames and the app's own frames. A
burst busy for most of its four seconds has no room for a frame's work. The summariser is
`scripts/dev/xctrace_summary.py`; the printed `.trace` opens in Instruments for the full call tree.

## Related

- **`device-interaction`**: the same on a physical Android device (`scripts/dev/calendar-perf.sh`).
- **`ios-device-bgsync`**: `scripts/dev/device.sh`, which `device` drives (signing team, Developer
  Mode, terminate before launch).
