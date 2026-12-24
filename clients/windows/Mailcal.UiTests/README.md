# Mailcal.UiTests

The Windows client's UI suites, which reach the app through its **test agent**: assertions against
the running app, made from inside it. Finding an element is a call on the app's UI thread rather
than a cross-process walk of the UI Automation tree, which is what lets a suite read the tree as
often as a rule needs.

```powershell
scripts/dev/harness.sh up                         # the seeded Stalwart harness
clients/windows/build-and-run.ps1 -NoRun          # a Debug build: the agent is not in a release one
dotnet run --project clients/windows/Mailcal.UiTests   # launches the app itself, and stops it after
```

The project is an xUnit v3 program, so what follows `--` goes to its runner: `-class`, `-method`
and `-trait "Dataset=showcase"` select cases, and `-?` lists the rest. `dotnet test` runs it too.

[`run-ui-tests.ps1`](../uitests/run-ui-tests.ps1) runs them by the dataset each suite declares
(`[Trait("Dataset", …)]`), with `-Filter` (`Drafts*` selects `DraftsTests`), `-Dataset` and
`-RequireHarness`, and summarises what passed, failed, skipped and was not selected. CI runs it with
`-Dataset showcase,first-run` against the ordinary Debug build, and at a tag, on a manual run and
twice a week on `main` against the app compiled to native code (`build-and-run.ps1 -Native`), which
is what ships; the harness suites run on a developer's machine, before a mail write is pushed.

A case **skips**, naming why, when the harness is down or there is no Debug build. Set
`MAILCAL_UITESTS_REQUIRE_HARNESS=1` and it fails instead, so a host meant to have both cannot pass
by having neither. `MAILCAL_UITESTS_TRACE=1` writes every agent call and its answer, timed, to
`%TEMP%\mailcal-uitests-trace.log`; lined up against the app's own log, it says which step a server
write followed. A failing case leaves a screenshot, the element tree the agent saw, the app's log and
the exception in `failures/`, which `run-ui-tests.ps1` empties as it starts. A case whose failure is
a moment rather than a state saves the desktop as it saw it (`UiApp.SaveScreen`). On CI, a crash of
the app also leaves a full dump, uploaded with them.

## Launches

The app reads its `MAILCAL_*` switches once, at startup, so a launch is a fixture: one per set of
switches (which accounts over which transport, a pinned appearance, a state staged in the core)
shared by every suite in its collection, which puts back what each case leaves. Each runs on one
dataset, and a suite declares it as a trait, which is what `run-ui-tests.ps1 -Dataset` selects on:

- **harness** ([`Suites/HarnessApp.cs`](Suites/HarnessApp.cs)): the seeded Stalwart server over a
  real transport, the only proof that a mail action survived a round trip. Cases are
  `[HarnessFact]`.
- **showcase** ([`Suites/ShowcaseApp.cs`](Suites/ShowcaseApp.cs)): the in-memory seed, two
  accounts, deterministic, English. No server, so CI runs it; it performs no real mail action. The
  launch refuses a build without the showcase driver, a process that did not enter showcase mode,
  and a desktop smaller than the 1440x900 window the suites measure. Cases are `[OfflineFact]`.
- **first-run**: an emptied store on the account-setup form, what a person sees once.

A suite that sets an account up through the form gets a launch of its own on an emptied first-run
store, because what a first run asks is asked once a store; so does one whose case quits the app,
as a notification click with the app closed does.

The suites run in one order on every machine: collections and the suites in each by name, a
suite's cases as written ([`Suites/RunOrder.cs`](Suites/RunOrder.cs)). xUnit's own order differs
between machines, so without it a green run here says nothing about the order CI runs. A suite
still starts from whatever the one before it left, so it opens what it reads.

## The agent

[`Mailcal/Services/TestAgent*.cs`](../Mailcal/Services) listens on the named pipe
`MAILCAL_TEST_AGENT` names and speaks the protocol every client's agent does
([`docs/test-agent.md`](../../../docs/test-agent.md)), only in a Debug build:
`cargo xtask check-test-agent` fails any change that would let it reach a release one. It walks
each window's **automation peers**, which are the objects UI Automation reads, so an AutomationId or
an accessible name a suite finds is the one a screen reader is given. It acts through the same
providers UI Automation calls: Invoke, SelectionItem, Value, Toggle, ExpandCollapse, ScrollItem
and Scroll.

Where the peers and UI Automation differ, the agent makes them agree, and each of these is a reason
an obvious reimplementation finds nothing:

- **A layout panel has no peer.** A window's content is usually one, so the walk starts at the
  highest descendants that have a peer.
- **A dialog's AutomationId is on its popup**, and a popup's peer reports no children in-process:
  the walk starts each popup at the popup and descends into its content.
- **A text box's value is not on its peer.** WinUI implements the value pattern of a `TextBox` and a
  `PasswordBox` inside the framework, so the agent reads and sets the box itself, which is what
  UI Automation's value pattern does to it.
- **An element hidden from assistive technology is in no lookup.** An avatar or a print page sets
  `AccessibilityView.Raw`, which puts it in UI Automation's raw view only; the control view a
  screen reader reads leaves it out, and so does every agent lookup. The failure dump still lists it.
- **A shut tree's rows are in no lookup.** UI Automation keeps a collapsed tree item's children,
  offscreen; the agent's walk does not reach them. Ask whether a row is on screen, never whether it
  exists.
- **A closed picker names its selection by the bound object.** Its items have no containers until
  it opens, so read a ComboBox's selection with it open, where the label is the one drawn.
- **An open picker lists its items twice, and its handles do not hold.** The open list is a popup
  whose parent is the ComboBox, walked as a popup of its own, so a lookup under the ComboBox does
  not reach it; the ComboBox also lists the items directly, by the same names and in the same
  place. UI Automation makes the ComboBox's peers anew between two lookups, so it and its own items
  return under new handles. Read the open list with `App.OpenList`, which finds the popup by its
  parent.
- **A text box's placeholder is a text under it.** The agent sees the box's template, so an empty
  box with a placeholder holds one Text element and one with a header holds another; count against
  a box known to have the one being asked about.
- **A WebView2's content is not walked.** It is the browser's own tree, and searching across the
  composer's editor costs UI Automation seconds a call; nothing a suite looks up lives in it.
- **A peer measures from its window's client area, in physical pixels.** The agent answers the
  protocol's `bounds` in the window's logical pixels, and `screen` in the physical screen pixels a
  press is aimed in, which is what `Element`'s rectangle holds.
- **A peer can refuse its children.** The invitation card's Expander, while offscreen, answers
  `E_OUTOFMEMORY` (raised as `OutOfMemoryException`) every time it is asked; the walk passes over
  it, as UI Automation passes over a subtree it cannot read.

## Writing a case

- **Open a picker with `App.OpenList` and a menu button with `App.Open`**, never one `Expand`:
  either may be found closed before its items are read, and these open it again (`App.Pickers.cs`).
- **Wait for the thing, never for a time.** `Agent.Wait` checks on every turn of the app's UI
  thread; a sleep is a guess that is either too long or occasionally too short. `Agent.Settle` is
  for the one question a condition cannot ask: that something did *not* happen, such as a dialog
  not being raised. Give it the floor the app needs to have raised it.
- **A moment the app knows and the screen does not show** gets a signal:
  `TestAgent.Signal(element, "state")` in the app, `Filter { Signal = "state" }` in the suite. The
  composer's editor signals `seeded` once its page is loaded and filled; typing before then lands
  in a page that is still being set up.
- **A dialog has not closed until its dimming layer has.** A ContentDialog's own popup goes the
  moment it is dismissed, but the layer behind it stays until the close completes, and the app
  opens no other dialog before then: `App.CloseDialogs` waits for both.
- **A row far down the message list has not been built.** The list is virtualised, so a row
  scrolled well out of view is in no tree at all: `App.RowTitled` scrolls down the list to find
  it. And a case that leaves the calendar on screen leaves no list: `App.RowsList` puts the mail
  back.
- **A folder's list is not that folder's until its header names it.** The rows on screen in the
  meantime are the last folder's, and a press meant for the new list lands on one of them.
- **A text box has the keyboard before it can take characters.** It reports focus before Windows'
  text input has attached to it, and keys typed in between are dropped without a trace, usually
  the first two or three. Type with `App.TypeInto`, which waits past the focus and checks the box
  holds what was typed; and press Enter only once it does, or the Enter commits nothing.
- **A pressed element is read once it has stopped moving.** A scroll is animated, so a rectangle
  read mid-scroll aims the press where the element was: `App.Steady` returns it once two reads
  agree. Beneath the fold, a peer still answers but reports no size; scroll first.
- **What the system draws is not in the agent's tree.** The print dialog, a classic Save As and a
  window's caption buttons are read through UI Automation ([`Driver/PrintDialogs.cs`](Driver/PrintDialogs.cs),
  [`Driver/SaveDialogs.cs`](Driver/SaveDialogs.cs), [`Driver/Desktop.cs`](Driver/Desktop.cs)). UI Automation files an owned window under its owner,
  so a search of the desktop's children never meets a dialog the app's own window owns; the window
  list does.
- **Real input only for a press that has to be a press**: a double-click, a click into the
  editor's web page, typing into it or into a field whose own key handling the case asserts. Everything else goes through the agent, which needs no window
  in front and cannot be intercepted by one.
- **Quote an id where it is looked up** (`Filter.ById("SendButton")`): `cargo xtask
  check-automation-ids` reads the quoted ids and fails one the app no longer carries.
- **Cleanup goes to `Case`'s cleanup**, not to a `finally`: a cleanup that fails after the case
  failed would replace the case's own failure with its own.
