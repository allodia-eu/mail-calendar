# Sync progress: cross-platform contract

**Scope.** What every Allodia Mail & Calendar client is allowed to say, on screen, about mail
arriving, and about it not arriving. There are exactly **three** things it may say, and which one
it says is decided by who started the sync and whether the server is accepting it, never by how
much it is downloading.

**Principle.** *A pass the user started may take space. A pass they did not may not.* The whole
contract follows from that one line.

## The three surfaces

| Surface | Belongs to | May take layout | What it says |
|---|---|:---:|---|
| **The bar** | A download the user **awaits**: adding an account, opening an unsynced folder, an explicit refetch, a cold first paint | ✅ its own row, **below** the message list | "Downloading 1,200 of 3,387…" |
| **The hint** | A pass **nobody asked for**: a poll tick, an `IDLE`/push notification, a boot catch-up, the body warm that follows a sync, and the older sent mail a writing style review fetches ([`ai.md`](ai.md) rule 11) | ❌ never: it goes inside a status line the client already draws | "Syncing eva@example.com: 3 of 12 folders" |
| **The pause** | An account whose **server asked to be left alone** for a while: a rate limit, not a fault | ❌ never: the same status line, in the hint's place | "Sync paused", with the wait behind a hover |

They do not overlap. The core reports an awaited download in
[`SyncProgressSnapshot::active`](../crates/mailcal-viewmodel/src/sync_progress.rs) and its counts;
a background pass appears only in `accounts`, a refused one only in `throttled`, and an account is
never in two at once. A client that rendered two of them for one account would be saying the same
thing twice, in two places.

### The pause is not an outage

A throttled account **reached its server**, which answered promptly and asked for less traffic.
Nothing is wrong with the network, the credential or the mailbox, and the user has nothing to do.
That is the one state neither of the other two can express: the hint says mail is arriving and the
outage badge says the server cannot be reached, and putting either over a rate limit sends someone
to check a network that is working perfectly. The engine's own half of this is
[`http-throttling.md`](https://github.com/allodia-eu/email-calendar-sync-engine/blob/main/docs/agent-guidance/http-throttling.md):
it absorbs a short wait silently and hands a long one back rather than sleeping a task through it,
which is what leaves a wait for this surface to explain.

**It takes the line ahead of the hint.** A pass that is downloading is already evident from the
list filling; a pass that is waiting is evident from nothing at all, which is the question the
line answers. The core keeps the two sets disjoint (`SyncProgressState::hint` drops an account
whose notice is up) so that ordering is decided once rather than in five clients.

**The wait is the server's own, and often absent.** About two Gmail refusals in three state the
quota without stating its window, so `resumes_in_minutes` is an `Option` and a client that has
none says "shortly" rather than inventing a figure. Where there is one it is **whole minutes,
rounded up, never zero**: the figure is read off a snapshot no client re-pulls on a clock, so a
second-by-second countdown would be visibly wrong within a second of being drawn, while "about a
minute" stays true for as long as it is up. Rounding up means the wait is overstated rather than
promised early.

**A hover, except where there is no hover.** The status line is shared with the message count and
the connection status, so on a desktop the line is a short label and the sentence is the tooltip.
A phone or tablet has no hover to put a tooltip behind, and its strip has a row to itself, so
there the line says the sentence. Either way the sentence is what assistive technology reads:
"Sync paused" alone never says when.

### Below the list, never above it

The bar had been in the banner stack above the list. Every appearance and disappearance resized
the list and moved every row under the pointer, for a background pass the user never started. It
now occupies its own row **between the list and the footer**: a row under the list can shrink the
viewport, it can never push the rows down.

The hint takes the rule further: it gets no row at all. On a quiet account a poll runs every few
minutes forever, and a strip that opened and closed on that timer would be the same defect on a
longer period.

### The hint waits for mail

An account reaches the hint only once its background pass has **actually committed a message**.
A poll that finds nothing says nothing: that is what keeps the hint meaning "something is
arriving" rather than "a timer fired". It is also why the follow-up sync after the user's *own*
archive, delete or send is excluded outright: that pass does download (the moved message is
re-committed in its new folder), and the row already left the list optimistically, so there is
nothing left to explain.

### Catching up has two phases

An account is in exactly one of them, in order:

1. **Folders**: the sync pass. `folders_done of folders_total`.
2. **Bodies**: warming the synced messages' bodies afterwards, so the mailbox reads offline
   (on a phone a message over 2 MB is left for the open that asks for it; a desktop warms
   every size). `warming_bodies` is set and
   `bodies_done` is what moves.

The second phase is in the contract because it was **invisible**, and it is the longer half.
Measured on a five-account first sync: the passes finished at 00:39, and the body warm of the
largest account ran until 06:34, nearly six minutes during which the app downloaded continuously
and said nothing at all. The user could tell only from CPU and network graphs.

There is no body **total**. The warm drains against "what is still missing" in batches rather than
walking a known list, so the honest figure is how many are down so far, the same indeterminate
case the bar handles with a `None` total. Do not invent a denominator.

The warm reports every 25 bodies, not every one: the hint is a line of text, and the signal it
raises costs every client a snapshot pull.

### Naming the account

The snapshot carries an **account id**, not an address. Each client resolves it against the
account list it already renders everywhere else, so one address is not formatted two ways in one
window. An id that no longer resolves (the account was removed while its pass wound down) is
shown as-is rather than dropped.

Several accounts share one line: a status line cannot name them all, so at two or more the
addresses give way to a plain count (`Syncing 2 accounts`) and **no** figures. One account on its
folders and another on its bodies have no shared unit to add up, and a number that silently means
two different things is worse than no number.

`folders_total` is the number of folders the pass set out to sync (**one**, for a push
notification that named its folder), so `folders_done` reaching it means the pass finished, not
that the mail ran out.

### A refresh someone asked for shows that it is working

A refresh the user started (the refresh button, ⌘R, pull to refresh) shows that it is running
until its pass ends, **on the control they used**: the button turns into a spinner and cannot be
pressed again, and a pull-to-refresh spinner stays up until the pass ends rather than until the
request is sent. It is not a fourth surface: it says nothing about how much is arriving, takes no
layout, and needs no copy beyond the control's own accessibility name, which says the refresh is
running. A pass that finds nothing still showed it was looked for; one that downloads still gets
the bar as well.

The core reports a refresh someone asked for as in flight from the moment it is requested until
its pass ends, so no client keeps its own timer or guesses from a snapshot that did not change.

**What the core holds.** `SyncProgressSnapshot::requested_refresh` carries one `ControlState`
(`docs/waiting.md`) for each of mail, calendar and contacts: `running` while a refresh of that
surface is in flight, and never `enabled` meanwhile, so the control cannot be pressed again. It
starts when a control calls `MailcalApp::request_refresh(surface)`, and ends when the last of these
has ended, whichever way each ends:

- the pass the refresh runs, including one that finds nothing, one that fails and one the engine
  declines because the scope is busy. A mail pass ends it once the mail is synced and the list
  rebuilt: the body warm that follows is a pass nobody asked for, and is the hint's;
- the re-dial of an unreachable account that the refresh started
  ([`accounts.md`](accounts.md) rule 16), with what follows the dial (a shared store dialled after
  its parent, a new look for the account's servers);
- a dial of any account that was already under way when the control was pressed, since that dial
  answers for the account the refresh would have dialled.

Both edges raise `Surface::SyncProgress`, and the client reads the flag from the snapshot it pulls
then. A client draws the hold only once that surface is delivered, so a second press can reach the
core first: `request_refresh` ignores a press while that surface's refresh is running. A refresh stays up for at least 800 ms, because that surface is delivered at most once per
window ([below](#one-signal-per-surface-per-250-ms-and-why-it-is-a-rule)) and a pass that finds
nothing would otherwise end before anything was drawn.

**Only a press holds the control.** A client calls `request_refresh` from the control a person
used (the Sync button and menu item, ⌘R and the menu entry, pull to refresh, the calendar's and
the contacts' refresh controls). A refresh it makes on its own account (launch, coming back to the
front or online, entering the calendar or contacts, a timer) is a plain `dispatch` of
`Intent::RefreshMail`, `RefreshCalendar` or `RefreshContacts`, which reports nothing: a control
that spun for a refresh nobody pressed would say the person did something they did not. There is
no field on the intent for it, since a generated binding drops a default.

The control that asks for a calendar or contacts refresh draws the same flag
([`calendar.md`](calendar.md) §4, [`contacts.md`](contacts.md) §3).

## Per-platform

| Platform | Bar | Hint and pause | The pause's detail | Refresh shows it is working | Where |
|---|:---:|:---:|---|:---:|---|
| macOS | ✅ under the list, above the footer | ✅ in the footer, beside the message count | hover (`.help`) | ✅ Sync on the command bar is a spinner, the Sync menu item says "Syncing" and is held | `Mailcal.Detail.swift`, `Mailcal.CommandBar.swift` |
| iPhone · iPadOS | ✅ a strip under the list, outside the pull-to-refresh box | ✅ the same strip (there is no footer); the bar wins when both are up | inline, wrapping as far as the list's column needs | ✅ the pull spinner stays until the core ends the refresh | `Mailcal.Layout.swift` |
| Windows | ✅ its own `Auto` row under the list | ✅ in the footer status line, between the message count and "Connected" | hover (`ToolTipService.ToolTip`) | ✅ Sync on the command bar turns its glyph and says "Syncing" | `Views/MailListView.xaml`, `Services/MailboxModel.SyncProgress.cs`, `MainWindow.CommandBar.cs` |
| Android | ✅ a strip under the list, outside the pull-to-refresh box | ✅ the same strip | inline | ✅ the pull indicator stays until the core ends the refresh | `SyncStatusParts.kt`, `MailboxScreen.kt` |
| Linux | ✅ a strip under the list; the bar wins over the hint | ✅ the mail list's bottom bar | hover (`set_tooltip_text`) | ✅ Sync on the command bar is a spinner and held | `ui/shell.rs`, `ui/sync_line.rs`, `ui/command_bar.rs` |

Copy for all three comes from the shared catalog (`sync_downloading*`, `sync_hint_*`,
`sync_paused*`; `action_refreshing` for a refresh that runs) and is assembled client-side like every other string
([`../AGENTS.md`](../AGENTS.md) → Client conventions). On every platform the sentence is also the
element's accessibility name, including the three that show it inline, so a screen reader never
hears the short label alone.

**An indeterminate bar keeps moving while its count does.** Linux is the one client that drives
its pulse by hand, from a timer. GTK's `set_fraction` takes a bar out of its pulse, and the next
pulse starts the block again from the left, so the strip writes a fraction only once there is a
total (`sync_line::show_fraction`). Written on every draw, it restarted the pulse each time the
caption's count moved.

## Proving it

Both surfaces are up for a fraction of a second against any local fixture, too short for a UI
suite to catch, which is how the bar's placement came to be checked by eye on every platform and
asserted on none. Two debug-only environment variables substitute **the snapshot the host reads,
and nothing else**, so the surface signal, the FFI record, the bound properties and the layout
pass beneath them are all real:

```sh
MAILCAL_FAKE_SYNC_PROGRESS=1200/3387          # the bar: 1,200 of 3,387 (omit "/3387" for indeterminate)
MAILCAL_FAKE_SYNC_HINT=eva@example.com:3/12   # the hint, folders: 3 of that account's 12
MAILCAL_FAKE_SYNC_HINT=eva@example.com:2022   # the hint, bodies: 2,022 warmed so far
MAILCAL_FAKE_SYNC_HINT=a@x.test:3/12,b@y.test:0/5
MAILCAL_FAKE_SYNC_PAUSED=eva@example.com:5    # the pause: syncing continues in about 5 minutes
MAILCAL_FAKE_SYNC_PAUSED=eva@example.com      # the pause, untimed: the server named no window
```

The pause is the one of the three that cannot be caught without staging: it needs a real server to
refuse a real account under load, which no suite can arrange. It is also the one where the label
and the detail are bound to **different** properties, only one of which is on screen, so a client
that bound the caption and forgot the tooltip renders a plausible "Sync paused" that never says
when, and nothing headless notices.

They are compiled out of a release build
([`sync_progress_staged.rs`](../crates/mailcal-app/src/sync_progress_staged.rs)), so no shipped
binary can be talked into reporting a download that is not happening, and each logs a warning
whenever it is in force: a run whose log does not say so was not staged.

A hook that instead set a client's own visibility flag would be a mock of the thing under test,
and would go on passing after the wiring between core and client was cut. Which pass raises which
surface is decided upstream of all of this, and is covered by
[`sync_progress_tests.rs`](../crates/mailcal-app/src/sync_progress_tests.rs) (the policy) and
`tests_sync.rs` (the wiring that reaches it).

## One signal per surface per 250 ms, and why it is a rule

Both surfaces are driven by a streamed pass, and every commit signals `MailboxList` and then
`SyncProgress`. Neither may reach a client per commit: each signal costs a full snapshot pull and
list reconcile on the thread the client renders on. `DebouncedObserver` coalesces **both**, to at
most one notification each per window.

Coalescing only one of them achieves nothing: an undebounced `SyncProgress` following each
`MailboxList` flushes the pending one on its way through, so every commit delivers both. That is
what a five-account first sync of 7,107 messages cost when a commit was one message: ~26 ms of
main-thread work per signal, one core saturated for three minutes, and a reading pane that had
been published in **1 ms** sat on its spinner for 2 min 24 s: the `Reading` signal was queued
behind the backlog in the host's FIFO.

A commit is a **chunk** of messages ([`STREAM_CHUNK_SIZE`](../crates/mailcal-app/src/sync.rs)),
which removes that rate rather than capping it, and removes the matching per-message cost inside
the core, which no client-side coalescing could reach. The debounce stays regardless: it bounds
the surface whatever drives it, and an IDLE burst, a folder switch and a reconcile pass each
signal on their own schedule.

A signal carries no payload; the host pulls current state when it arrives. So coalescing cannot
show a stale figure, the trailing fire after the last commit always delivers the final state, and
a download that finishes inside one window simply never raises a bar, which is the right answer
for a download that is already over.

## The reading spinner obeys the same rule

Opening a message is a wait too, and the rule above decides it identically: **a wait the user
does not notice is never announced.**

`open_message` publishes **once** (the body) when it resolves inside
[`READING_PENDING_AFTER`](../crates/mailcal-app/src/reading.rs) (500 ms). Only if it is still
running at that point does it publish a second snapshot first, carrying
[`ReadingSnapshot::pending`](../crates/mailcal-viewmodel/src/reading.rs) and no body, and only
then may a client draw its loading indicator.

**A client must not spin merely because it has no snapshot yet.** That was the defect: every
client derived "loading" from *"the published snapshot's key is not the message I opened"*, which
is true from the instant of the click. A stored body comes back in single-digit milliseconds, so
moving between messages raised an indicator and removed it inside one eyeblink, read as
flickering rather than as fast, on macOS, iOS, Windows and Linux alike. Until `pending` arrives a
client draws the body area **empty**; the reading header is already filled from the row that was
clicked, so the pane reads as the message opening rather than as broken.

The threshold covers the *whole* open, including the bounded retry a cold open does while its
account is still dialing: timing only the first fetch would leave a genuine multi-second wait
silent.

### Empty is a blank page, not a hole in one

Drawing nothing is only half the rule, and on its own it produced the flicker by a different
route. The body area is the **page a message is drawn on**, and it is that page for the whole of
an open (the gap before the body lands, the spinner, a plain-text body, a load error, a message
with no content) so a body arriving changes what is written on the page and never the page
itself. Left transparent, the gap punched a hole in it: against a dark theme the body area went
white, black, white on every message opened, for as long as the open took (75–82 ms, measured over
a real account). Every client painted a hole, because every client had only been told what *not*
to draw.

The colour is shared, the engine's `MessageScheme::canvas` in `engine-html` (reaching a client as
`message_canvas(scheme)`), and it is the same constant `base_css` gives the reading document in
that scheme, so the sheet a client paints and the page a web view paints inside it cannot drift
into two colours. The scheme is the **message's**, not the
app's: a dark app reading with dark messages switched off draws a white page
([`reading-dark-mode.md`](reading-dark-mode.md)). So the ink over the area follows the page rather
than the app, or a dark theme's label colours are white on white, and each client reaches that its
own way: Apple and Windows give the area the message's appearance and let the platform resolve every
colour in it, Android and Linux set the content colour from the record's `foreground` and let their
toolkit inherit it down. Either way it is the accent as well as the text: a Material dark scheme's
`primary` is a pale lavender that all but disappears on a white page, and the spinner and the retry
button are drawn in it. The chrome
around the page stays themed: the header, the toolbar, the remote-images bar, and the "no message
selected" state, which is not a message and so has no page.

**A web view needs one thing more: it may not be revealed until it has painted.** The page it is
about to render is white, but the surface it composites on is not: WebKitGTK presents a **black**
frame until the document's first paint, which on a heavy message at full screen is 467 ms, and
`webkit_web_view_set_background_color` does not reach it (that colour is what the *page* renders
on, not what the compositor shows before there is a page). So the client holds the canvas and
reveals the view only once its load reports finished. Across six navigations between heavy HTML
messages at 3840×2000 the body area then stays between 230 and 235 of 255 throughout, where before
it dropped to 16.

| Platform | The page behind the body area | Draws nothing until `pending` | Indicator |
|---|---|---|---|
| macOS · iPadOS · iOS | `.background` + the message's `colorScheme` on `ReadingView.bodyArea` | `Color.clear` over it | `ProgressView` + `reading_loading` |
| Windows | `BodyArea.Background` + the message's `RequestedTheme` | `ShowState()` with every state off | `LoadingRing` |
| Android | `.background` + `LocalContentColor` and the message's scheme's `primary` on the body `Box` | `body == null -> Unit` | `CircularProgressIndicator` |
| Linux | the message's canvas class on the body stack | the `blank` stack page | the `loading` stack page |

The pause's own policy (raising, clearing, the rounding, and keeping it disjoint from the hint) is
covered by `sync_progress_tests.rs` → `pauses`, and which pass verdicts raise it by
`sync_account_tests.rs`.

`a_fast_open_never_announces_a_wait` and
`an_open_that_outlasts_the_threshold_announces_the_wait_first` (`mailcal-app`) hold both halves:
one publish for a fast open, and a `pending` one ahead of the body for a slow one.

## Known gaps

- **Only Linux holds its web view back until the document has painted.** The black first frame
  above was measured on WebKitGTK, and the other two desktop web views have since been measured for
  one of their own and present none. WKWebView: over five navigations between 1.2 MB HTML messages
  on macOS the body area stays between 215 and 234 of 255 for the whole 400 ms open, with nothing
  behind it but the canvas. WebView2: over six navigations between a 743 KB HTML message and
  another, sampled at 60 Hz for 1.5 s after each open, all 526 frames read between 243 and 255,
  none below 100. Android's WebView has not been measured; if it presents an unpainted surface the
  way WebKitGTK does, the page will flash there too, and only on messages heavy enough to be slow
  to lay out.
- **Windows also holds the *whole* rendered pane for 300 ms**
  ([`ReadingHandover`](../clients/windows/Mailcal/Services/ReadingHandover.cs)): header,
  recipients, bar and body move together, so the pane changes once. That is a second answer to the
  same question, and no other client implements it. The two do not conflict (the canvas covers what
  the grace window does not: an open that outruns it, an error, a body-less message), but a client
  that adopted the grace would be showing the previous message's header over actions that already
  act on the new one, which is why it has not been made the rule.
- **The hint and the pause are mail-only.** A calendar or contacts sync in the background says
  nothing, on any platform: nothing reports per-account progress for those passes yet, and a
  calendar refused for rate is silent for the same reason. One account's mail and calendar often
  share a provider and therefore a quota, so the line can be up for the mail half while the
  calendar half is being refused just as hard.
- **A pause is not badged on the account itself.** The status line explains that mail has stopped
  arriving, but the account switcher shows a throttled account exactly as it shows a healthy one,
  so a user looking at the sidebar rather than the footer learns nothing. The badge beside an
  account is currently reserved for states that need the user to act (an outage, an expired
  sign-in, a missing scope) and a pause needs nothing from them, which is why it has not been
  given one.
- **Nothing re-reads the clock.** The wait is recomputed whenever a client pulls the snapshot, and
  the surface is signalled when the notice is raised, when it changes by a whole minute and when
  the pass that resumes runs. Between those the figure ages: a five-minute notice still reads
  "about 5 minutes" four minutes in. Rounding up bounds the error at the honest side, and the
  notice clears itself the moment its instant passes.
