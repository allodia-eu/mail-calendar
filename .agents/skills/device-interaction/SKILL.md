---
name: device-interaction
description: Measure gesture feel (scroll, swipe, pinch, fling, frame budget) on a PHYSICAL Android device with real data. Use for "it feels laggy / skipped my swipe / stutters" or before claiming a performance win. Covers data-loss traps and lying instruments.
---

# device-interaction: measuring what a hand can feel

An emulator cannot judge feel, and a scripted gesture waits for the last animation to settle, so it
never reproduces a finger arriving *while the grid is still moving*, which is where the bugs are.

## 0. Before you touch the device: the data-loss checks

The phone holds the developer's **real mail and calendar**.

### A signature mismatch means an uninstall, and an uninstall takes the accounts with it

```sh
adb shell dumpsys package <pkg> | grep -E "pkgFlags|versionName"   # DEBUGGABLE = a debug build
adb pull "$(adb shell pm path <pkg> | sed 's/package://')" /tmp/installed.apk
apksigner verify --print-certs /tmp/installed.apk | grep "SHA-256"  # what is ON the phone
```

Sign the **release** APK with whatever key the installed app carries (often the Android debug key,
even for a release build), then update in place:

```sh
apksigner sign --ks ~/.android/debug.keystore --ks-pass pass:android \
  --ks-key-alias androiddebugkey --key-pass pass:android app-release.apk
adb install -r app-release.apk          # fails SAFELY on mismatch; it never uninstalls
```

`INSTALL_FAILED_UPDATE_INCOMPATIBLE` is the good outcome: nothing was touched. **Never answer it with
`adb uninstall`**; ask the user, every time.

### A swipe on the mail list is a swipe ACTION

A horizontal `input swipe` on the wrong screen **archives or deletes real mail**.

- **Assert what is on screen before every injection**, and refuse otherwise:

  ```sh
  adb exec-out uiautomator dump /dev/tty | grep -qE "20[0-9]{2}" || exit 1   # the calendar header
  adb exec-out uiautomator dump /dev/tty | grep -qi "inbox" && exit 1        # NOT the mail list
  ```

- **Keep the screen from locking**: a lock and unlock drops you on the default screen, and the rest
  of the script lands on mail. `adb shell svc power stayon usb`.
- A canvas-drawn UI has **no text nodes**: assert on chrome that is still a real composable (a
  header title) or on the accessibility overlay.

### The display is the developer's too

Write down `wm size`, `wm density` and `settings get system font_scale` before overriding any, and
put each back. ⚠️ A Samsung phone at FHD+ reports `Override size: 1080x2316` with no density
override, and `wm size reset` / `wm density reset` leave a 560 density override that draws
everything a third larger. Choose the resolution again under Settings → Display → Screen
resolution, then check `wm size` and `wm density` read as before.

### Never log content

Tracing runs against a real calendar: counts, durations and ids only
([`docs/logging.md`](../../../docs/logging.md)).

## 1. Release builds only

An unminified Compose build is several times slower, so a debug number describes the debug build.
`clients/android/build-release.sh`, then re-sign as above.

## 2. The obvious instruments both lie

- **`gfxinfo`'s "Janky frames %"** rated two grids within a point while one dropped three times as
  many frames: a good build settles and goes idle, a bad one keeps animating, so the denominators
  differ.
- **`mpdecimate` over a `screenrecord`** scored the fixed build worse than the broken one.
  `screenrecord` caps at about 60 fps and its encoder perturbs the app.

**Record video to see behaviour; measure timing with `framestats`.** `dumpsys gfxinfo <pkg>
framestats` gives per-frame completion times; the script diffs them and drops gaps over 60 ms (the
hand pausing, not jank):

```sh
scripts/dev/calendar-perf.sh frames    # gaps between frames, in motion
scripts/dev/calendar-perf.sh flicks    # flicks seen (must equal flicks thrown) and landings
```

A gap over about 12.5 ms at 120 Hz is a lost frame. Report **p90 / p99 / % dropped**, never the
median: good and bad grids both sit at the refresh rate for half their frames.

## 3. Read the gesture trace, not just the pixels

`adb shell setprop log.tag.MailcalCal DEBUG`, then relaunch (a log tag, so it works in a release
build). The line that matters is what the gesture owner decided each finger was (`pan_x` / `pan_y` /
`zoom` / `tap`): it shows a real pinch misread as a pan, which `adb` cannot produce.

- **Cost rising while work falls is a clue.** A pinch frame costing 3.4× a swipe frame while drawing
  half the blocks was a text-shaping cache keyed on a width the pinch changes.
- **Check the instrument.** A trace that flushes only on the frame path drops the tail of a burst
  that ends idle, and under-reporting invents bugs.

## 4. The race a script cannot reproduce

A gesture arriving during the previous one's animation. Reproduce it in a JVM test by taking the
clock from Compose (`clients/android/app/src/test/.../CalendarFlickTest.kt`):

```kotlin
compose.mainClock.autoAdvance = false
repeat(8) {
    flickLeft()
    compose.mainClock.advanceTimeBy(16)   // ONE frame: the last coast is still running
    assertTrue(position(state) > last)    // each flick adds to the strip
}
compose.mainClock.autoAdvance = true
compose.waitForIdle()                     // and the grid rests on a day
```

A gesture test that lets the previous one settle first tests the case that already worked.

## 5. Ask the human for what `adb` cannot do

- **Pinch and zoom by hand**: `adb` cannot inject two fingers.
- **A screen recording** (`adb shell screenrecord /sdcard/x.mp4`) to watch behaviour, not to time it.
- Their verdict is data: "it skips my swipes" was precise and reproducible.

## Related

- [`docs/calendar.md`](../../../docs/calendar.md) §6 (one gesture, one owner), §7 (frame budget),
  §9 (how this is kept honest), §11 (the bar a new platform must clear).
- **`debug-app`**: the emulator and simulator loop, the `MAILCAL_*` launch hooks.
- **`mail-harness`**: its living week re-anchors calendar fixtures on the current Monday at every
  seed, so the grid opens on a week with events.
- **`apple-frame-budget`**: the same question on macOS and iOS.
