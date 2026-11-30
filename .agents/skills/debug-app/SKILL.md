---
name: debug-app
description: Boot a client (macos, iphone, ipad, android, linux, windows) against the local Stalwart harness, watch its log and screenshots, drive it (MAILCAL_* hooks, test agent, accessibility). Use to reproduce or verify UI behaviour without a personal account.
---

# debug-app: boot, observe, and control a client

Target the local harness (**mail-harness** skill) by default. Use `--account personal` only when
the user asks for their stored accounts. The scripts are in `scripts/dev/` and run by hand too.

## 0. Prerequisite

- `scripts/dev/harness.sh up` (or `--bulk` for a fuller mailbox), once.
- macOS drives `macos`, `iphone`, `ipad` and `android`; `windows` builds and runs only on a Windows
  host, `linux` only on a Linux host.
- Android: the SDK/NDK and an emulator or device (`adb devices`).
- Linux: the packages in `clients/linux/README.md`, including `/usr/bin/python3` and
  `python3-pyatspi` for control, and the GNOME SDK runtime from that page. `build-and-run.sh` (so
  `boot.sh linux`) and `test-linux-ui.sh` build and run inside it; `build-and-run.sh --host` is the
  runtime-free loop against the distribution's GTK.
- iPhone/iPad: every `control.sh iphone|ipad` verb except `agent` needs `idb`:
  `brew tap facebook/fb && brew install idb-companion && pip3 install fb-idb`. The CLI lands in
  `~/Library/Python/<ver>/bin`, which is **not on `PATH`**; `control.sh` reports it missing until
  you add it. The test agent and the `MAILCAL_*` hooks need no idb.

## 1. Boot

```
scripts/dev/boot.sh <macos|iphone|ipad|android|windows|linux> [--account stalwart|stalwart-imap|personal|demo] [-- <extra args>]
```

| `--account` | |
|---|---|
| `stalwart` (default) | The seeded `alice@test.local`, over JMAP. |
| `stalwart-imap` | The same account over IMAP, with SMTP submission and a CalDAV calendar on a separate server. Slower to connect; the only mode with **mail actions** (read, flag, archive, delete, move), **IDLE push** (pair it with `harness.sh deliver`) and an invitation that can be answered ([`docs/invitations.md`](../../../docs/invitations.md)): without CalDAV and SMTP the card correctly says the account cannot answer, and the code under test is never reached. Every platform. |
| `personal` | The developer's real accounts. Explicit request only; treat logs and screenshots as private. |
| `demo` | The in-memory demo provider. Apple and Linux only. |

- Arguments after `--` go to the client's build-and-run script: `-- --simulator "iPhone 16"`,
  `-- --no-core` (skip the Rust core rebuild), on Windows `-- -NoRun`.
- **`boot.sh` returns once the app is on screen, and the app keeps running.** Do not wait on it. On
  macOS a set `MAILCAL_*` var (`boot.sh` always sets one) launches the app directly rather than
  through LaunchServices, with its streams in `$TMPDIR/allodia-mail-launch.log`: diagnose a launch
  that showed nothing from there.
- On Linux `boot.sh` passes `--detach`: the launcher waits for `window on screen` in the diagnostic
  log, prints `READY` and leaves the app's streams in `mailcal-launch.log` beside it. It tells apart
  "window up", "client exited first" and "neither within two minutes". Run
  `clients/linux/build-and-run.sh` without `--detach` to keep the terminal attached.
- **Check before you build:** `pgrep -f "MacOS/AllodiaMail"` (the brand's
  `MAILCAL_APPLE_PRODUCT_NAME`) shows a running dev build. Screenshot it rather than booting again,
  and use `-- --no-core` when only client code changed. A boot `pkill`s the same binary first, so
  two processes never share one SQLite store; it costs a full build and the state on screen.
- The account switch injects a canned config at boot, bypassing setup, so it reaches the harness
  even where the setup form has no JMAP tab. It exists in debug builds only, as does trusting the
  harness's self-signed IMAP certificate, which `boot.sh` hands the core for `stalwart-imap`.

## 2. Read logs in the background

```
scripts/dev/logs.sh <platform>            # follow, as a background job started around boot; stop it when done
scripts/dev/logs.sh <platform> --dump     # print the current log once
scripts/dev/logs.sh ipad --device         # pull a physical device's log
```

Paths ([`docs/logging.md`](../../../docs/logging.md)): macOS `~/.local/share/mailcal/mailcal.log`;
a simulator's container `.../Library/Application Support/mailcal/mailcal.log` (resolved for you);
Android the Logcat `Mailcal` tag live, the on-device file with `--dump`; Windows
`%LOCALAPPDATA%\<the brand's MAILCAL_WINDOWS_DATA_DIR>\logs\app.log` (`MailCal` unbranded,
`Allodia\MailCalendar` under Allodia's brand). With personal accounts, read the current session's
slice, not the whole history: older logs can carry account identifiers.

## 3. See it: screenshots

```
scripts/dev/screenshot.sh <platform> [out.png]   # prints the path; macOS the screen, simulators simctl io, Android screencap
```

**On Linux, launch headless to photograph or drive the client:**

```
MAILCAL_DEV_ACCOUNT=demo clients/linux/build-and-run.sh --headless
scripts/dev/screenshot.sh linux            # the window, popovers and all
```

On the private compositor the output *is* the window, `screenshot.sh` and `control.sh` find the
session themselves, and nothing takes focus from the user. Without it you get the whole screen:
GNOME gives a script no per-window capture and no window position.

⚠️ **A desktop capture cannot see a popover** (an autosuggest list, a menu, a dropdown, a tooltip:
each is a surface of its own), so a working feature reads as broken. On the headless compositor a
missing popover is a real finding. `control.sh linux ui-dump` sees it either way. Table:
`clients/linux/README.md`.

The **store screenshot set** comes from `scripts/dev/showcase.sh <platform>`, never from taps: the
seeded in-memory `MAILCAL_SHOWCASE` dataset (no account, no network, background sync off), one
relaunch per screen, store-valid sizes into `showcase-screenshots/`
([`docs/debugging.md`](../../../docs/debugging.md), "Showcase mode").

## 4. Control it

**A known state comes from a launch hook**, layout-independent, then a screenshot:

```
MAILCAL_OPEN_FIRST=1 scripts/dev/boot.sh macos     # open the first message
MAILCAL_CALENDAR=1   scripts/dev/boot.sh iphone    # start on the calendar
```

Input:

```
scripts/dev/control.sh android tap <x> <y> | text "<s>" | key back|enter | swipe ... | ui-dump
scripts/dev/control.sh macos  agent <verb> [key=value...]    # first choice on macOS
scripts/dev/control.sh iphone agent <verb> [key=value...]    # first choice on the simulators
scripts/dev/control.sh iphone ui-dump | find "<label>" | press "<label>" | probe <x> <y> | tap <x> <y> | text "<s>"
scripts/dev/control.sh macos  tap <x> <y> | text "<s>" | key return|escape|... | find "<label>" | ui-dump
scripts/dev/control.sh linux  activate "<accessible name>" | find "<accessible name>" | set-text "<accessible name>" "<value>" | ui-dump
scripts/dev/control.sh linux  key Escape | key ctrl+k | text "<s>"   # a real keystroke or chord; needs --headless
```

**`ui-dump` is the assertion oracle**: it prints the accessibility tree (with coordinates where an
adapter needs them), so grep it rather than judging a screenshot. An `AXSheet` means a dialog is up;
a field's value proves a draft survived:

```
scripts/dev/control.sh macos ui-dump | grep -iE "AXSheet|Discard draft"
```

### The test agent: start here on Linux, macOS, iPhone and iPad

Every debug build `build-and-run.sh` (so `boot.sh`) launches, and on Linux every `dev-harness`
build, listens on a socket of its own per checkout and platform, which `control.sh <platform>
agent` finds. It answers in a fraction of a second, against the app's own widgets or accessibility
objects. Protocol, shared with Windows: [`docs/test-agent.md`](../../../docs/test-agent.md).

```
scripts/dev/control.sh linux agent dump                    # the tree: [handle] type "text" role state
scripts/dev/control.sh linux agent press text=Archive      # find exactly one, then click it
scripts/dev/control.sh linux agent press icon=mail-reply-sender-symbolic
scripts/dev/control.sh linux agent fill id=search value=invoice submit=true
scripts/dev/control.sh linux agent wait text="Message sent" timeoutMs=5000
scripts/dev/control.sh linux agent settle                  # until the app and the core are quiet
scripts/dev/control.sh linux agent screenshot path=/tmp/app.png
scripts/dev/control.sh linux agent verbs                   # every verb and its arguments
scripts/dev/control.sh linux stop                          # quit the app and its compositor

scripts/dev/control.sh macos  agent dump                    # [handle] type "text" AXRole state
scripts/dev/control.sh macos  agent press text="New Mail"
scripts/dev/control.sh iphone agent press text=Calendar role=AXButton    # the tab, not a heading
scripts/dev/control.sh iphone agent fill role=AXSearchField value=invoice submit=true
scripts/dev/control.sh iphone agent escape h=<field>        # VoiceOver's escape: ends the search
scripts/dev/control.sh iphone agent scroll h=<row> direction=up   # VoiceOver's three-finger scroll
scripts/dev/control.sh macos  agent settle
scripts/dev/control.sh macos  agent screenshot path=/tmp/app.png
```

- `press` and `fill` refuse to guess: no match lists what was near, two matches list both. Narrow
  with `type=`, `role=`, `window=`, `under=<handle>` or `has={"text": "..."}`. A refusal exits 1
  with its `code` on the first line of stderr.
- `settle` replaces a guessed sleep. `screenshot` is drawn by the app, so it works on any
  compositor, the GNOME desktop included; a popover is a surface of its own, so pass its handle.
- Linux: the agent activates list rows, expander rows and switch rows, which AT-SPI cannot, and
  `eval h=<web view> script=...` reads or drives the composer's page.
- Apple: roles are the platform's (`AXButton`, `AXStaticText`, `AXSearchField`; iOS traits are
  spelt the same), `id=` is the `accessibilityIdentifier`, and a press goes through the
  accessibility action, so a disabled control is refused. It needs no Accessibility permission and
  no idb, reports what VoiceOver gets, and lists the iOS navigation bar idb cannot.
- **It cannot do a gesture or real input**: a drag, a swipe action, a pull to refresh (the only way
  back to an iPhone search field folded under the title), a held tap, a keystroke or chord. Those
  stay with the tools below. A physical device has no agent.
- ⚠️ **The macOS agent's `screenshot` is not what the screen shows.** It leaves out vibrancy, so
  the text of a sidebar `List` (the Settings sheet's included) and of the title bar's items (New
  Mail) comes out dark grey on a dark window. Judge colour and contrast from
  `scripts/dev/screenshot.sh macos` or `screencapture -x -R x,y,w,h`.
- ⚠️ **On macOS, reading the tree scrolls the mail list for you.** `dump`, `query` and `settle`
  walk every row of a `List`, which makes the table realise the last one, so its `onAppear` asks
  for the next page: the list grows a page per call with nothing scrolled. Judge paging by the
  log's `rebuild_snapshot: N row(s) of M` with no agent call in between, or on the iPhone, where
  the walk realises only the rows on screen. The agent's `scroll` does not move a SwiftUI `List`
  (`not-scrollable`), on the Mac or in the iPhone's folder drawer. A folder row out of view is
  reached on the Mac by zooming the window (`activate` the button `query role=AXButton
  textLike=zoom hidden=true` finds), or by `select h=<the sidebar> index=<row>`; on the iPhone by
  a swipe from the iOS Simulator tool or `idb ui swipe`.
- **A UI test that waits can be read while it waits.** The app the suite launches listens on
  `~/Library/Caches/mailcal-agent/uitests-<first 8 characters of the simulator's UDID>.sock`. Start
  the run in the background, wait for the test's `started` line in its log, and dump a few seconds
  into the wait to see the sheet nobody expected or the menu that already closed:

  ```
  python3 scripts/dev/agent.py --socket ~/Library/Caches/mailcal-agent/uitests-E6E1FD65.sock dump
  ```

### Linux: AT-SPI, keys and the pointer

⚠️ **A data directory of its own does not isolate the accounts.** Credentials live in the desktop
keyring, so a fresh `XDG_DATA_HOME` still opens every stored account and syncs the developer's real
mail. Use `MAILCAL_DEV_ACCOUNT` (`stalwart`, `demo`) for a store of its own.

- **AT-SPI is the judge of what a screen reader gets.** `activate` exact-matches the accessible
  name, needs a sensitive node and invokes only an exposed `activate`, `click`, `press` or `open`
  action; `set-text` uses the editable-text interface. Neither falls back to coordinates. GTK list
  rows often expose no action (the agent's `press` activates them); the debug-only subject hook
  sets up reading state at launch:

  ```
  MAILCAL_OPEN_SUBJECT="HTML message with a remote image" scripts/dev/boot.sh linux
  scripts/dev/control.sh linux activate "Load images"
  ```

- `key` and `text` cover a shortcut, a Tab, a dismissal. Prefer `activate` for anything that acts:
  a keystroke lands wherever focus is.
- A real pointer covers a gesture and the wheel. Compose it with `locate`, never a stored
  coordinate:

  ```
  scripts/dev/control.sh linux click $(scripts/dev/control.sh linux locate "Lunch on Friday?")
  scripts/dev/control.sh linux drag <x1> <y1> <x2> <y2> | scroll <x> <y> <dy>
  ```

- ⚠️ **Each `key` or `text` call is a new virtual keyboard**, and focus leaves the window and comes
  back to receive it. A recipient suggestion list (To, a meeting's invitees) closes on that, and
  Down then moves focus instead. Type and press in one session:
  `WAYLAND_DISPLAY=<the headless display> wtype "bob" -s 1500 -k Down -k Return`.
- ⚠️ **`locate` answers in the node's own window.** A dialog is a toplevel of its own, so clicking
  its reported point lands on the main window behind. Click a dialog's controls only where the
  dialog's position on the output is known.
- ⚠️ **Never `wlrctl`.** It cannot hold a pointer open long enough to deliver anything, yet creates
  the device, so it looks as if it works (`clients/linux/README.md` has the measurements).
- **The complete proof** is `scripts/dev/test-linux-ui.sh --start-harness`: a private compositor,
  D-Bus and AT-SPI session running named legs on the harness, then on the showcase. `--list-legs`
  says what each covers; `--leg <name>` runs one after the legs it needs, the loop while a leg is
  red. Artifacts (screenshots, both trees, logs, timings) land in `target/ui-test-artifacts/linux/`.
  Spam and permanent delete are not covered: verify those by hand.

### macOS: by label, never by pixel

For what the agent cannot do, `find` resolves a label to coordinates for `tap`:

```
scripts/dev/control.sh macos tap $(scripts/dev/control.sh macos find "Reply")
scripts/dev/control.sh macos text "hello"
scripts/dev/control.sh macos find "Reply" --all     # every hit, when a label is ambiguous
```

- ⚠️ **It needs Accessibility permission for the terminal's host app** (Terminal, iTerm, VS Code,
  Claude Code): System Settings → Privacy & Security → Accessibility. Without it reads come back
  empty and synthetic clicks are swallowed silently, which looks like the app ignoring them.
  `control.sh macos` exits 3 with that instruction; ask the user to grant it.
- SwiftUI `.swipeActions` do not fire from synthetic events. Ask the user to try a swipe on a real
  trackpad rather than concluding it is unsupported.

### iPhone and iPad: idb

For what the agent cannot do. `describe-all` frames and `idb ui tap` are both in points, and
`ui-dump` prints the macOS dump's `Role [x,y] Label` lines, so a label resolves straight into a tap:

```
scripts/dev/control.sh iphone ui-dump | grep AXButton
scripts/dev/control.sh iphone press "Accept this invitation"     # find + tap in one call
scripts/dev/control.sh iphone find "Reply" --all                 # "Reply" vs "Reply all"
```

- **Never hand-roll a bare `idb` call.** `control.sh` resolves the booted simulator, starts its
  `idb_companion` and always passes `--udid`. Without it, once a second simulator has been used,
  idb dies with *"No udid provided and there are multiple companions"*, and `idb connect` alone
  leaves a stale socket that refuses connections.
- ⚠️ **idb does not enumerate the navigation bar**: it arrives as one unlabelled
  `AXGroup [220,89]`, so `find` and `press` cannot reach Compose, More, Send or Cancel. The limit is
  idb's (Apple's Settings app stops the same way), so **never report a missing toolbar item as an
  app bug**. Use `agent dump`, or identify the item by pixel and tap:

  ```
  scripts/dev/control.sh iphone probe 400 89      # -> AXButton [395,84] Compose
  scripts/dev/control.sh iphone tap 400 89
  ```

- **An assertion or a gesture belongs in `clients/apple/Scripts/test-ui.sh`** (idb has no pinch or
  rotate). It finds and presses through the agent and keeps XCUITest for the launch, real keys and
  gestures: repeatable, and no use for exploring.
- ⚠️ **Assert VoiceOver reachability, not pixels.** `.accessibilityLabel` on
  `.accessibilityElement(children: .contain)` stays expanded on macOS but **collapses into one node
  on iOS**, so every control inside is unreachable while the picture looks right. After adding or
  wrapping a container, dump both platforms and compare:

  ```
  scripts/dev/control.sh iphone ui-dump | grep -cE "Organiser|When|Where"   # 0 on a collapsed card
  scripts/dev/control.sh macos  ui-dump | grep -cE "Organiser|When|Where"   # macOS keeps the children
  ```

- ⚠️ **A `Toggle` needs a held tap; an instant one is silently swallowed.** `idb ui tap` posts down
  and up together, and a `UISwitch` inside a `UIScrollView` waits out `delaysContentTouches`
  (~150 ms) and never sees it. A `Button` is unaffected, so it reads like a broken switch. Verify
  against `AXValue` (`0`/`1` in `idb ui describe-all`), never against a tap that did not error:

  ```
  idb ui tap --udid <U> --duration 0.25 <x> <y>     # a Toggle / UISwitch
  idb ui tap --udid <U> <x> <y>                     # a Button is fine instantly
  ```

- **Re-read the frame after every change.** A centred screen re-centres when a disclosure expands,
  so an earlier frame lands on the wrong element. Resolve and tap in the same step.
- ⚠️ **The on-screen keyboard stays down while the simulator simulates a hardware keyboard.** With
  Device Hub's *Device > Keyboard > Simulate Hardware Keyboard* on, the first key typed from outside
  (the Mac's, or `idb ui text`) makes iOS treat a keyboard as attached, and no field raises the
  on-screen one again, reboot included: a field it would cover reads as visible and a form never
  scrolls for it. `build-and-run.sh` and `test-ui.sh` turn it off; by hand,
  `scripts/dev/control.sh iphone hardware-keyboard off`. Check rather than assume:
  `ui-dump | grep -c "AXButton.* return$"` is non-zero with the keyboard up.
- ⚠️ **`idb ui text` can leave Shift held.** After `@` or `:` later text arrives shifted
  (`alice@TEST>LOCAL`), and no Shift or Caps Lock event or keyboard toggle clears it. Rebooting the
  simulator does, and also turns the hardware keyboard off, so the on-screen one covers a form until
  `control.sh iphone hardware-keyboard on`. Read a typed field back before pressing anything that
  sends it.
- ⚠️ **After an XCUITest run, idb sees an empty app** (`ui-dump` prints only `AXApplication [0,0]`),
  and relaunching or restarting the companion does not help. Reboot the simulator, or use the agent.

## 4b. Paste and the clipboard (macOS, iPhone, iPad)

`scripts/dev/clipboard.sh` sets the Mac's clipboard (`set-html`, `set-png`, `set-text`) and reads it
(`html`, `types`). The read is the oracle for what the **composer holds**: paste, Select All, Copy,
then `clipboard.sh html`. WebKit copies the editor's own DOM, `data-attachment-id`s and `data:`
pictures included.

```
scripts/dev/clipboard.sh set-html word-list.html "Apples"
scripts/dev/control.sh macos tap <x> <y>        # into the body
scripts/dev/control.sh macos key cmd+v
scripts/dev/control.sh macos key cmd+a && scripts/dev/control.sh macos key cmd+c
scripts/dev/clipboard.sh html
```

- ⚠️ **Send chords with `control.sh macos key`, never `osascript … keystroke`.** `control.sh`
  brings the debug build forward; `osascript` types into whichever app is in front, so a ⌘V meant
  for the composer has landed in Word, and a click on a window that was not frontmost may only
  activate it.
- **An iOS simulator follows the Mac's clipboard both ways**, so the same calls set what it pastes
  and read what it copied. Paste through the edit menu: tap the caret, then `Paste`.
- ⚠️ **`simctl pbcopy` / `pbsync` can report success and write nothing** on a long-running
  simulator (`xcrun simctl pbinfo <udid>` says "Pasteboard is empty"). Restart it:
  `xcrun simctl shutdown <udid> && xcrun simctl boot <udid>`.
- ⚠️ **After that restart every `idb ui tap` fails** ("The dtuhidd connection … has been
  invalidated"), and `idb kill` does not cure it. Drive the simulator with a scratch XCUITest class
  under `clients/apple/UITests`, run with `Scripts/test-ui.sh --only <Class>`.
- ⚠️ **An XCUITest must never read `UIPasteboard`**: reading another app's data raises "Allow
  Paste" and the runner blocks on it for good. Writing is fine, so seed from the runner and read the
  result on the Mac with `clipboard.sh html`.
- **On iOS a page does not receive what the clipboard holds.** WebKit rebuilds HTML from another
  app through an attributed string first (Word's `mso-list` is gone), which is why the composer
  reads it itself (`docs/composer-security.md`, Gate 7). To see what WebKit hands the page,
  temporarily return the raw `getData("text/html")` as escaped text from `pasteContent` in
  `clients/composer/src/paste.ts`, rebuild, paste, read it back, then restore the file.
- **Capture a real clipboard rather than writing one from memory.** In Word for Mac: open a
  document, `copy object text object of document "<name>"`, then `clipboard.sh html out.html`;
  `apply list format template (list format of <range>) list template (list template 1 of (get list
  gallery bullet gallery))` makes a native list. Word is sandboxed: `save as` outside
  `~/Library/Containers/com.microsoft.Word/Data/Documents` opens a hidden "Grant File Access"
  dialog and the script hangs until it times out. Close what you opened with `saving no`, and leave
  the user's own documents alone.

## 5. Debug the state source first

For a UI mismatch, find the Rust/FFI snapshot field that drives the copy, then trace the `Surface`
signal that should make the client pull it again. A view can be correct over a stale cached
snapshot; settings and connectivity bugs often live there. The **inspect-mail-store** skill shows
what the engine persisted.

## Background sync

A simulator cannot run `BGTaskScheduler` or show a banner: a physical iPhone or iPad does, through
the **ios-device-bgsync** skill (`scripts/dev/device.sh`). For a pass on a simulator or emulator,
trigger it with `MAILCAL_RUN_BGSYNC=1` (iOS) or
`adb shell am broadcast -a eu.allodia.mailcal.DEBUG_RUN_SYNC -p eu.allodia.mailcal` (Android), and
inject inbound mail with `scripts/dev/harness.sh deliver`.

## Typical flow

1. `scripts/dev/harness.sh up`
2. `scripts/dev/logs.sh macos` as a background job.
3. `scripts/dev/boot.sh macos`
4. `scripts/dev/screenshot.sh macos`, and read the log.
5. Reproduce, fix, boot again, observe again. A bug fix gets its regression test (AGENTS.md,
   "Product hard rules").
