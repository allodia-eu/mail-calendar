---
name: verify-windows-ui
description: Assert on the running WinUI client, by a case in clients/windows/Mailcal.UiTests or by hand (uia.ps1, winapp.ps1, composer.ps1, touch.ps1). Use to prove a Windows UI change works, not just compiles. Covers the false passes and which dataset proves what.
---

# verify-windows-ui: prove a Windows UI change works

Windows only, against the built client in a desktop session. Booting is **debug-app**; this skill
asserts afterwards. Report what was observed, and name every check that could not run (no touch
screen, no harness) rather than narrowing the claim silently.

A rule goes in the UI suites (§0.5). A one-off question uses two instruments, and **neither is
reimplemented in a script**:

- **Finding and reading**: UI Automation in-process,
  [`clients/windows/uia.ps1`](../../../clients/windows/uia.ps1). Its header lists the traps a
  hand-rolled walk hits (§2); three of them pass green for something that is not on screen.
- **Pressing**: Microsoft's `winapp` CLI through
  [`clients/windows/winapp.ps1`](../../../clients/windows/winapp.ps1), which `uia.ps1` dot-sources.
  Every click, double-click, right-click, hover, drag, wheel and keystroke goes through it: it is
  DPI-aware and injects real pointer and keyboard input, so a flyout opens and a tooltip rises. No
  script P/Invokes `mouse_event` or calls `SendKeys`. Reading stays in UI Automation, because each
  `winapp` verb is a process of its own (`uia.ps1` header).

## 0. Prerequisites

```powershell
./clients/windows/build-and-run.ps1 -NoRun     # assertions run against the built exe
scripts/dev/harness.sh up                      # only for a REAL transport (§3)
winget install Microsoft.WinAppCLI             # 0.9 or later, once, for pressing and recording by hand
```

## 0.5. A rule belongs in the suite

If you are verifying a rule rather than asking once, add a case to
[`clients/windows/Mailcal.UiTests`](../../../clients/windows/Mailcal.UiTests) (run with
`./clients/windows/uitests/run-ui-tests.ps1`). Read its README first: commands, datasets, launch
fixtures, the test agent's traps and the rules for a case. `Mailcal.Tests` cannot link WinUI
(AGENTS.md), so nothing else watches bindings, projected properties or initial control state.
[`UnreadEmphasisTests.cs`](../../../clients/windows/Mailcal.UiTests/Suites/UnreadEmphasisTests.cs)
is a short suite to copy:

```csharp
[Collection(ShowcaseCollection.Name)]
[Trait("Dataset", "showcase")]
public sealed class UnreadEmphasisTests(ShowcaseApp showcase)
{
    [OfflineFact]
    public void AnUnreadMessageBoldsItsSubject() => showcase.Case(nameof(AnUnreadMessageBoldsItsSubject), app =>
        Assert.Equal(SemiBold, Weight(app, Unread.Title, Unread.Title)));
}
```

- **Suites sharing a fixture share one launch**, so a case may not assume a fresh app: `Case` puts
  back what the shared reset knows about; a case that leaves anything else passes a cleanup.
- **A `MAILCAL_*` switch reaches a suite through a fixture subclass's `Env`** (`SyncProgressApp` in
  [`SyncProgressPlacementTests.cs`](../../../clients/windows/Mailcal.UiTests/Suites/SyncProgressPlacementTests.cs));
  the launch clears every staging switch it was not given. A harness fixture picks its transport
  the same way: `MAILCAL_DEV_ACCOUNT=stalwart-imap` for the CalDAV half.
- **Fake the input, never the surface.** No server here reports a failed iTIP delivery, so
  [`InvitationReplyPromptTests.cs`](../../../clients/windows/Mailcal.UiTests/Suites/InvitationReplyPromptTests.cs)
  sets `MAILCAL_FAKE_REPLY_DELIVERY=failed:5.2`, which substitutes the server's verdict in the
  **core** and leaves everything downstream real. A hook that set the view-model's prompt directly
  would keep passing after the core-to-client wiring was cut.
- **Watch a new case fail.** Break what it covers, confirm *that* case goes red for *that* reason,
  put it back. A UI assertion scoped to the wrong element, or comparing two constants that happen
  to match, stays green forever.

The test agent also answers by hand ([`docs/test-agent.md`](../../../docs/test-agent.md)): launch
with `MAILCAL_TEST_AGENT` naming a pipe, then
`python scripts/dev/agent.py --socket <pipe> press text=Calendar role=ListItem`. A `role` is the UI
Automation control type (`Button`, `Edit`, `ListItem`); `screen` in an answer is the physical screen
rectangle a press is aimed in. `MAILCAL_DEV_ACCOUNT=demo` runs on the core's in-memory demo
account, which `scripts/dev/agent_conformance.py` is written against.

## 1. The loop

```powershell
cd clients/windows
./control.ps1 home                 # relaunch into a known state (single-instanced: hooks need a fresh process)
. ./uia.ps1                        # dot-source the primitives

$rows = Get-MailRows                                  # scoped to the message list, NOT the sidebar
Invoke-UiaElement $rows[0]                            # opens it (Invoke, not Select: see §2)
$send = Wait-UiaElement -AutomationId 'SendButton'    # poll; never a fixed Start-Sleep
Set-UiaText (Find-UiaElement -AutomationId 'ToBox') 'someone@test.local'
Invoke-UiaElement (Find-UiaElement -Name 'Discard' -Type Button)
Wait-UiaGone -AutomationId 'SendButton'

Invoke-WinappClick $rows[1] -Right                    # found here, pressed by winapp: the row's flyout
Send-WinappKeys esc                                   # real keystrokes, so accelerators fire
Invoke-WinappHover (Find-UiaElement -AutomationId 'SelectionClear' -Type Button)   # raises its tooltip
```

- **Pattern before pointer.** Where a pattern does what the user does (Invoke, Toggle, Select, Set),
  use it: milliseconds, no window in front needed. Use a `winapp` press when the thing under test
  *is* the pointer or keyboard: a flyout, double-click, drag, hover, accelerator, or a drawn surface
  with no patterns.
- **Discovery**: `./control.ps1 ui-dump` prints the live tree (control type / name /
  `#automationId`). Assert on `AutomationId` where one exists; names are localised.

## 2. The traps (why you dot-source rather than hand-roll)

| Trap | What it looks like | The fix |
|---|---|---|
| `FindFirst`/`FindAll` with `TreeScope.Descendants` **under-walks** WinUI's tree | Missed an entire open composer; reads as the feature being broken | `Get-UiaTree` (recursive **children** walk) |
| Matching on **`-Name` alone** also matches the inert `TextBlock` inside a control | `-Name Archive` found the reading pane's *label* and PASSed for a menu item that did not exist | **Always pass `-Type`** for anything you press |
| A bare `ListItem` sweep also matches the **sidebar** | "Click row 3" opened *Add account* and hid the shell | `Get-MailRows` |
| Rows open on `ItemClick`, which `SelectionItem.Select()` never raises | Row highlights; message never opens | `Invoke-UiaElement` (prefers `Invoke`) |
| A **category list** (Settings' General/Calendar/…) switches on **selection**; `Invoke` on a `ListViewItem` is a no-op | Detail pane stays on "General" | `SelectionItemPattern.Select()` on the item |
| `Find-UiaElements -Name X` returns **duplicates** across shells (a Settings category and the sidebar's `Calendar`), in no fixed order | `$items[-1]` navigated the app *behind* the modal: "nothing happened" | Disambiguate by `Current.BoundingRectangle.X` (dialog content is inset), never by index |
| A `ToggleSwitch` has neither `Invoke` nor `SelectionItem`, and `Toggle()` *cycles* | A blind `Toggle()` on an on switch turns it **off**: an "opt in" test withdraws consent | `Set-UiaToggle $el -On` (idempotent), `Get-UiaToggle` to assert |
| `BoundingRectangle` is **physical** pixels; XAML sizes are **device-independent** | At 200% a `MaxHeight="176"` measures 352; a floor of 120 silently accepts 60 | `ConvertTo-UiaPixels <dip>` before comparing with a XAML constant |
| A bare layout **Grid**/**StackPanel** has no automation peer, so an AutomationId on it reaches nothing | The wait times out as "the pane never rendered", at any timeout | Measure through a **control** inside it (`ScrollViewer`, `TextBlock`; its `x:Name` is its AutomationId) |
| `BoundingRectangle` of an element collapsed or scrolled off the surface | Infinities on both sides, and a confident **PASS** about something nobody can see | `Get-RenderedBounds $el -What '<name>'` |

Four of these fail **green**. An assertion that passes first time and surprises you is probably one.

## 3. Which dataset: this decides whether your test proves anything

| | accounts | engine | use it to |
|---|---|---|---|
| **showcase** (`showcase.ps1 -Locale en -Screen <list\|reply\|settings\|add-account>`) | **two** | in-memory, deterministic | multi-account UI, and any screen that needs no real mail action |
| **harness** (`MAILCAL_DEV_ACCOUNT=stalwart`, `control.ps1`'s default) | one | **real transport** | prove a destructive action or a send **actually landed** |

**The showcase engine does not perform mail actions.** A committed archive or delete there
dispatches into a void, and the row reappears when the commit-grace un-hide fires. Verify anything
destructive against the **harness**.

## 4. What UI Automation cannot reach

### The pointer and the keyboard: `winapp.ps1`

`Invoke-WinappClick` (`-Right`, `-Double`, `-Modifiers ctrl|shift`), `Invoke-WinappHover`, `Invoke-WinappDrag`,
`Invoke-WinappWheel` (`-Horizontal` for the tilt wheel) and `Send-WinappKeys` take an element a
script already found; `Invoke-WinappPress` takes a point. Each is one `winapp` process, about half a
second (a hover adds its dwell), so never put one in a polling loop. The rules (detail in
`winapp.ps1`'s header):

- **A press goes to a point, never a selector**: the middle of the element, hit-tested in-process
  first. It throws for a row built below the fold and for an element under a flyout, rather than
  pressing whatever is on top. A part of a control (the header line of an open folder row, a spot in
  the composer's page) is `Invoke-WinappPress -Point`.
- **Ctrl+click and Shift+click are `-Modifiers`, never `winapp ui click --modifiers`**: winapp lets the
  keys go before a WinUI list has read them, so the click replaces the selection and reports success.
- **The wheel has no point**, so it names the element by AutomationId (or name) with `--type` and
  `--class-name`; winapp refuses with `ambiguous_selector` when that answers for two elements.
- **`-a <pid>` picks the foreground window** when the app has several; the bridge names the
  element's own window with `-w`. A flyout hangs under its window, so its items resolve through it.
- **A caption button (`Minimize`, `Close`) is refused**: its point belongs to Windows' non-client input
  sink. Press it through its pattern.

The suites send their own input (`Mailcal.UiTests/Driver/Input.cs`) from their own process, with no
`winapp` process per press.

By hand, `winapp ui` itself: `inspect -i` (interactive elements and their slugs),
`search <text> --root <selector> --type <type>` (or `--class-name CalendarSurface` alone),
`get-property -p FontWeight`, `invoke --action toggle-on` (idempotent, fails rather than falling
back), `click --at x,y`, `screenshot` (a window's open popups come out as separate panels beside it;
`--capture-screen` shows a menu in place over the window), `record --cursor` for video with the
pointer drawn and open menus in full (`--audio system` adds everything the machine plays, Narrator
included, so other apps' sound too). A text selector matches substrings: an exact AutomationId or name wins, and with
`--type` winapp refuses rather than guesses, so pass `--type` on every press. An element inside the
composer's page cannot be pressed by selector ("belongs to a different process"); use `--at`. An
element's AutomationId is its stable selector; others get per-run hashes. ⚠️ Read `inspect --json` under `windows[].elements[]`: `.elements` at the root is `$null`,
and an audit over `$null` passes having examined nothing.

### Gestures: real touch (`touch.ps1`)

Win32's `InitializeTouchInjection` / `InjectTouchInput` inject at the pointer-device level, so they
drive the real gesture pipeline (`SwipeControl`, `ScrollView`, the calendar grid's pointer owner)
from an ordinary unelevated, unpackaged process. (The WinRT `InputInjector` needs the
`inputInjectionBrokered` capability and package identity, which the dev loop lacks.)

```powershell
. ./clients/windows/touch.ps1
Initialize-Touch
$w = Get-MailcalBounds                                   # foregrounds the app; physical pixels
Invoke-TouchFlick -FromX ($w.Right-300) -ToX ($w.Left+300) -Y $w.MidY    # turn the calendar week
Invoke-TouchPinch -CenterX $w.MidX -CenterY $w.MidY -FromSpread 150 -ToSpread 700 -AngleDeg 45
```

`winapp ui touch` does taps, swipes and pinches, a diagonal one with `--angle 45`
(`touch --at x,y --gesture stretch --distance 400 --angle 45 -w <hwnd>` zooms the grid on both
axes); `touch.ps1` is for the frame-paced gestures `calendar-perf.ps1` measures. Its header has
five traps: no `POINTER_FLAG_NEW` on the DOWN frame (error 87), **physical** coordinates (the
injector must be DPI-aware), UP at the last UPDATE's point, paced frames, and **it is a real
finger**: it lands on whatever window is under the point, so assert what is on screen *before*
injecting.

**A synthetic gesture cannot land a flick one frame into the previous gesture's animation**, which is
where a swallowed swipe lives ([`docs/calendar.md`](../../../docs/calendar.md) §9). Put that race in
a unit test that owns the clock (`Mailcal.Tests/CalendarFlickTests.cs`). Use both.

### The system save/open picker

`FileSavePicker` (*Export as .eml*, Settings → Diagnostics → *Export log…*) opens a `#32770` dialog
**owned** by the app window, which UI Automation files under its owner: find it through
`EnumWindows` (the app's process, class `#32770`), never the desktop's children. The name box is
`#1001` under `#FileNameControlHost` (the address band has its own `#1001`, met first unscoped);
set the path through its value, since keys sent as it opens lose their first characters. Save is
`#1`. [`Driver/SaveDialogs.cs`](../../../clients/windows/Mailcal.UiTests/Driver/SaveDialogs.cs) does
all of it. Assert on the **written file's bytes**, never existence: the dialog creates it empty and
the app writes it afterwards.

### The composer's message body: DevTools (`composer.ps1`)

UI Automation sees the body's WebView2 as one group, "Write your message". Read the page itself:

```powershell
./clients/windows/control.ps1 home -DevToolsPort 9222   # or showcase.ps1 … -DevToolsPort 9222
. ./clients/windows/uia.ps1; . ./clients/windows/composer.ps1
Reset-ComposerBody '<p>Before |after</p>'               # the caret goes where the | is
Send-WinappKeys 'ctrl+v'
Get-ComposerHtml                                         # the markup the editor now holds
```

`-DevToolsPort` sets the process-wide `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` for that one launch
and removes it afterwards.

**Test a paste with what Office really writes**: `clients/windows/office-clipboard.ps1 -From Word`
or `-From Excel` fills the clipboard through the installed Office, `-Close` afterwards. Excel
renders its clipboard only when asked, so close it **after** the paste; the header has the rest.

### Asserting on a DRAWN surface

The calendar grid is one Win2D canvas: `ui-dump` shows one element. Its content is exposed through a
custom `AutomationPeer`, which is what a screen reader and a test see:

```powershell
$cond = New-Object System.Windows.Automation.PropertyCondition(
  [System.Windows.Automation.AutomationElement]::ClassNameProperty, 'CalendarSurface')
$surface = (Get-MailcalWindow).FindFirst([System.Windows.Automation.TreeScope]::Descendants, $cond)
# children: HeaderItem per day column, Text per event/band, Button per "+N" chip
```

Each node's `BoundingRectangle` comes from the renderer's own geometry, so it also checks that what
is announced is where it is drawn. The nodes have no Invoke pattern: `Invoke-WinappClick` on one
opens the event, aiming at the published rectangle. (`GetClickablePoint()` hit-tests onto the canvas
and reports none.)

### The live XAML tree and UI-thread timings: `winapp devtools`, `winapp perf`

Both attach to the app as `control.ps1` or `showcase.ps1` launched it; neither needs `winapp run`.

- `winapp devtools attach --pid <pid>`, then `devtools search --of-type Button`,
  `get-property <selector> --all` (each value with its source), `get-layout` and
  `diagnose-binding`: XAML properties, bindings and measured layout, which UI Automation does not
  carry. `set-property` changes the running app only; nothing is written to source. It takes a theme
  colour by name (`set-property <selector> Foreground '{ThemeResource <key>}'`), which follows light
  and dark.
- `winapp perf start -a <pid> --output <empty dir> --duration-sec 10`, drive the scenario, then
  `perf analyze <dir>`: layout, render and composition time on the UI thread, and the process's
  counters. It is elapsed occupancy, not a frame budget; `calendar-perf.ps1` measures frames. The
  raw ETL can hold mail content, so it stays on the machine.

### Microsoft's `win-dev-skills` plugin

Do not adopt its workflow: `winui-dev-workflow` assumes `dotnet new winui-mvvm` and forbids
`<WindowsPackageType>None` (this client is unpackaged and framework-dependent in the dev loop, Rust
cdylib first); `winui-code-review` assumes `CommunityToolkit.Mvvm` ViewModels (this client renders
core snapshots) and flags `ReadingView.xaml`'s deliberate white message canvas; `winui-packaging` is
dev-cert grade, not `.msixupload`. Its WinUI analyzer *is* in the build (AGENTS.md, "Toolchain, lints
and CI").

The debug-only `MAILCAL_*` launch hooks (`MailboxModel.Debug.cs`, the swipe hook in
`MailListView.Swipe.cs`) stay useful as deterministic shortcuts past a gesture you are not testing.

## 5. Gotchas that are not UI Automation's fault

- **Single-instanced.** An env var takes effect only in a **fresh** process; `control.ps1` kills and
  relaunches. Setting `MAILCAL_*` over a running instance does nothing.
- **`MAILCAL_SHOWCASE` leaks process-wide: a silent dataset swap.** `showcase.ps1` sets it with
  `$env:`, so a later relaunch from that shell comes up on the in-memory seed while printing
  `account=stalwart`, and a destructive-action test **passes** into a void. `control.ps1` and the
  suites' launch clear it; clear it yourself when launching the exe by hand.
- **No showcase capture on a 2880×1800 display at 200%**: the pinned 1440×900 frame plus resize
  border is wider than the display, and `screenshot.ps1` refuses the off-screen shot. The suites take
  no capture; `showcase.ps1 -NoCapture` launches the dataset by hand with both safety asserts. Store
  screenshots need a smaller frame or another display.
- **Two build output trees.** `build-and-run.ps1` writes `bin\arm64\Debug\…`, a bare
  `dotnet build -r win-arm64` writes `bin\Debug\…`, and scripts pick the **newest** `Mailcal.exe`,
  so a stray `dotnet build` becomes the thing under test. Build with `build-and-run.ps1`.
- **PowerShell variables are case-insensitive**: a local `$kids` clobbers a script-scope `$KIDS`.
- **Poll transient state, never sleep.** The undo bar closes after about 4 s and the harness syncs
  over the wire: `Wait-UiaElement`, `Wait-MailRowCount`.
- **Accounts added through the form under `MAILCAL_DEV_ACCOUNT` go to a dev credential namespace**,
  `eu.allodia.mailcal:dev:` (store subdir `dev` for `stalwart`, `dev-imap` for `stalwart-imap`;
  `CredentialStore.UseDevNamespace`), and persist across dev relaunches, the canned account injected
  on top. Reset with `clients/windows/clear-dev-namespace.ps1 -Namespace <dev…>`, which drops
  every credential under `…:<dev…>:` and the store directory (`-CredentialsOnly` keeps that),
  never past the prefix. The suites refuse to launch on a namespace holding a sign-in they did not
  make, since a launch would use it, and name this command. Add a *second* seed account
  (`bob@test.local` / `harness-bob-pw`) so the
  canned one stays untouched. ⚠️ A form add in a **non-dev** run writes the real
  `eu.allodia.mailcal:` store and index: remove surgically there, never delete the index.
- **Preference files are dev-isolated too** (`AppPaths.PrefsDir`: language, window placement, pane
  width, log level). The rotating `app.log` is **shared**, so a log assertion must tolerate lines
  from real runs.

## 5.5. When the screen cannot see the bug

- **A foreground or z-order assertion misses a 20 ms steal.** The app can activate the mailbox and
  get the front back before any read lands, so "the window is in front" passes over a fault that
  reproduces every time. **Assert the cause**: log it at DEBUG, launch with
  `ALLODIA_LOG_LEVEL=debug` (`DebugLogHarnessApp`), read `app.log` through `Driver/AppLog.cs`. State
  the rule of the activation ("the mailbox takes no activation of its own after a window opens"),
  not of the foreground.
- **Pick the fixture closest to the risky path, not the easiest to assert on.** An invitation's card
  is native XAML where an ordinary body is a WebView2 document, so a suite that always opened the
  invitation exercised the one safe message type.
- **The driver is part of the measurement.** Every real press raises its element's window first
  (`Input.BringToFront`), and `App.CloseExtraWindows` activates the mailbox, so a loop opening a
  window every 1.5 s stamps activations into the log that read as a fault with a fixed delay. Settle
  well past what you will read, and read only up to the driver's next move.
- **An idle mailbox hides faults a real account shows.** The harness reconciles a handful of times;
  a real account continuously. Run the final check against `MAILCAL_DEV_ACCOUNT=personal` as well,
  read-only (opening messages).
- **A negative result counts only if the stimulus arrived.** Before a quiet result rules anything
  out, assert the thing tested for happened (a row count that changed, a collection that was
  touched); otherwise the probe may have been inert from the start.
