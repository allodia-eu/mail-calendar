# Reading and composer windows: cross-platform contract

**Scope.** Opening a message, or a draft, in a window of its own on a desktop. It binds every
client that can have more than one window: macOS, Windows and Linux. The phones and the iPad have
one window by construction and are out of scope, and nothing here may change what they do.

**Principle.** A window is a *view of the running app*, never a second instance of it. Everything
a window shows comes from the one core over the one store, and everything a window does goes
through the paths the pane already uses. What a window adds is a place to put a message, not a
second way to read one.

## One process, one store

**A client may hold exactly one core.** The core opens the SQLite store
(`Engine::open(mailcal.sqlite)`), so a second core is a second connection to the same file: two
writers, two caches, and whichever wrote last winning. Every window shares the one model and
through it the one core.

Two consequences, and neither is optional:

- **No "New Window" for the main window.** A toolkit that offers one by default has it removed:
  SwiftUI adds ⌘N to a `WindowGroup`, and that command builds a whole second app. The windows a
  client offers are the two named below.
- **A second launch of the app is not a second app.** Where a platform can be asked to hand a
  second launch to the running process, it is.

## The reading window

**A double-click on a message row opens that message in a window of its own.** The row is a
message: a flat row, or one message inside an expanded conversation. A **conversation header** is
not, and keeps whatever a double-click already did there (on macOS, expand and collapse; on Linux,
its own disclosure).

**One window per message.** Double-clicking a row whose window is already open brings that window
forward rather than opening a second one on the same message.

**It leaves the pane alone.** The pane keeps the message it had and the list keeps its selection:
opening a second reader must not disturb the first, which is the whole point of the window.

Where the toolkit delivers a double-click as its own event, nothing else happens first and the
gesture can never raise the unsent-draft prompt either, because it takes nothing away. Where the
list raises an ordinary click on the first press, the pane is put back instead, and that weaker
form is a **known gap** rather than a different rule: the end state is the same and the prompt is
the part that is lost.

**The window is a full reading view**, and `reading-actions.md` binds it entire: the same header,
recipients, invitation card, attachment bar and body, and the same action row in the same order,
overflow included. Two rules are the window's own:

- **Archive and delete close the window.** The message has left the folder, so there is nothing
  left for the window to be about. The pane advances to the next message down
  (`capabilities.md`) because it is a place in a list; a window is one message.
- **Reply, reply-all and forward open a composer window** (below), never the pane's inline
  composer: a draft that answers the window in front of you does not belong in a different window
  behind it.

**The core keeps one reading slot per reader.** `Intent::OpenMessage` names its reader, so a
window's open is the pane's open into a different slot: same fetch, same bounded retry for an
account still dialing, same threshold before a loading state is announced
(`sync-progress.md`), same mark-read. **No client may fetch a body for a window any other way.**
A second path is a second answer to "when is a message read", and the two will disagree.

**A closed window's body is freed**, on both sides: the host forgets it and tells the core to drop
its slot (`close_reading_window`). A sanitised body carries every inline image resolved into it,
so a session that opened twenty messages would otherwise hold twenty of them for as long as it
ran. Closing is not an `Intent`: it moves nothing, marks nothing and signals nothing.

**So is the window itself**, reading and composer alike: once it has closed, nothing the app keeps
refers to it or to anything it held, its view and its web view included. A closed window that is
still held draws nothing, and where closing a web view ends its process regardless (WebView2 does)
even a process count stays flat, so only a count of what the app holds can see it; on Windows that
is `Mailcal.UiTests/Suites/ReleaseProbeTests.cs`, on macOS `ComposerReleaseTests` in MailcalKit's
suite, on Linux the weak references in `clients/linux/src/ui/detached_tests.rs`.

On Windows the empty window is the one exception: it is hidden and shown again for the next open,
never destroyed before the app exits, because destroying a window extended into its title bar
leaks native objects (`docs/client-traps.md`). Its view, web view and body are freed as above, and
a kept window is closed to anything outside the app.

**A window's reader id is the host's to mint, and cannot name the pane.** The pane's slot is a
different kind of thing in the core, not a reserved string, so no host bug can empty the pane by
closing a window.

## A message from a file

**A saved message the OS hands over opens in a reading window of its own**
([`os-integration.md`](os-integration.md), "Opening a message file"). It is the reading window
above, with three differences:

- **The core reads it, not the store.** `open_message_file(window, path)` publishes the same
  `ReadingSnapshot` into the window's slot, marked `from_file`, with the message's own date in
  `date`. It needs no account, marks nothing and fetches nothing. A slot that held a file keeps the
  file's bytes for its attachments and frees them with the body when the window closes.
- **One window per file**, keyed by the file's path rather than a message key: opening the same
  file again brings its window forward.
- **What it offers** is [`reading-actions.md`](reading-actions.md)'s, "A message from a file": no
  reply, forward, archive or delete, so the two rules above that are the window's own never arise.

The rest binds as it stands: it is freed when it closes, closes with the main window and is not
restored across launches.

**A message attached to another opens the same way**, as Outlook opens one: a forwarded message
or a `.eml` someone sent. The core marks its attachment row `opens_as_message`, and Open (the
button, or a double-click where the attachment bar has one) calls `open_message_attachment(window, account, key, attachment)`, which
fetches the part when its source is not cached and publishes it into the window's slot as
`open_message_file` does. An attachment of a message from a file or an attachment opens through
`open_message_file_attachment(window, file_window, attachment)`, from the bytes that window holds.

- **One window per attachment**, keyed by the message and the attachment it came from; a message
  within a message has its own.
- **A refusal is said where a failed Open is said** (the attachment bar; the app's notice on
  Linux; a toast on Android), and no window opens. The words are the file's (`message_file_*`).
- **iPhone and iPad show it in a sheet** over the screen it was opened from, with Done to close
  it, and the same for a file the system hands over. A phone has no second window to give it.
- **Android shows it as a screen over the app**, for an attachment and a file alike. Such screens
  stack: Back closes the top one, and one opened again comes back on top.

## The composer window

**A reply, reply-all or forward raised inside a reading window opens the draft in a window of its
own.** It is the same composer the pane hosts, with the same seeding: the core's derived
`Re:`/`Fwd:` subject, the core's suggested recipients, the quoted original in the user's chosen
style, and a forward's staged attachments (`sending.md`, `signatures.md`,
`composer-security.md`, all of which bind it unchanged).

**Closing the window keeps the draft, and asks nothing**, exactly as a click elsewhere does for
the composer in the pane. Both are leaving the composer: what was written is saved to Drafts on the
way out, and the composer's own Discard is the one way to throw it away
([`drafts.md`](drafts.md), "Leaving a composer").

**The window is named after the draft**, so two open drafts are distinguishable in the window list
the OS draws.

**The main window's composer does not move on its own.** Where a client renders the composer
inline in place of the reading pane, it keeps doing so for a new message and for a reply raised
there: that is a shipped capability (`capabilities.md`) and this contract adds to it rather than
replacing it. The person moves it, below.

## Popping a composer out

**The composer in the main window carries a button that moves it into a window of its own**, at
its top right, where Outlook puts it: it is about the composer as a whole, not an action on the
message, so it stays out of the action bar. It is drawn as a box with an arrow leaving it
([`icons.md`](icons.md)) and named as the row menu's item is (`action_open_in_window`). Every
composer the pane hosts has it, a new message included, and no composer already in a window does.
This is how a new message gets a window: New Mail opens where it always did, and the person decides
when a draft needs the mailbox back beside it.

**The message moves, not a copy of it.** The window opens through `open_composer` like every
composer ([`drafts.md`](drafts.md)), with `ComposeOrigin::Moved` and **the composition the pane's
composer had**, which the core keeps as it was: the key its last save is stored under, the
conversation it joined, the parts its quote's pictures came from. The window's next save supersedes
what the pane saved, so Drafts holds one copy, and a reply is still a reply. A move into a
composition the core does not know is refused.

**It opens holding exactly what the pane held.** From, To, Cc, Bcc and Subject; the editor's
document, handed from one editor to the other through `setComposerDocument` and never read back
out of HTML, so the quote, the signature and every picture arrive as they were; the files; the
signature choice, so a signature picked for this message stays picked and one that followed the
account goes on following it; and whether anything had been written, so closing the window
untouched still keeps a draft written in the pane. What belongs to the view rather than to the
message starts again: the caret, the scroll position, a revealed Cc row, and the body's undo
history, which is the editor's own and stays with the web view it was made in
([`undo.md`](undo.md), rule 7).

**The pane lets go without leaving.** Leaving saves and forgets the composition, and the window
has just opened on it, so the pane's composer is released instead: it saves nothing, forgets
nothing, and the pane shows the reading view again. Until the core has answered, the composer stays
where it is; a move that did not happen leaves it there, saying so.

## Closing

**Closing the main window closes its reading and composer windows.** They were opened out of the
mailbox, and leaving them behind leaves the app running as a scatter of message windows with no
way back to the list.

**Reopening the app brings the mailbox back on the same core**, without a relaunch: the process
never ended, so no account reconnects and no sync starts again. Only where the platform keeps an
app alive with no windows; where closing the last window ends the process, there is nothing to
reopen and the rule that binds is the one above, that a second launch is not a second app.

**Windows are not restored across launches.** A window is a view onto a message this session
opened; at the next launch its header and its body are both gone, so it would open blank. Where a
platform restores windows by default, that is turned off for these two.

## Staying in front

**A window opens in front of the mailbox and stays there until the reader asks for the mailbox.**
It was asked for; a reader who double-clicks a message and watches the window slide behind the list
has been given nothing. And **the mailbox can always be raised over it**, the moment the reader
clicks it: these are peer windows, as a message window is in every other mail client on the desktop.

Every toolkit here leaves a new top-level window in front on its own. What breaks the rule is an app
that activates its **main** window afterwards, and on Windows three separate things did. Two were
ours and are gone at the cause: a focus move made through the focus manager rather than through an
element, and showing the window from inside the gesture that asked for it. The ⚠️ below states each
as a rule. The third is the toolkit's and is under "Known gaps".

⚠️ **A window that a toolkit stacks above the mailbox breaks the second half of the rule**, and
this is the shape it takes: GTK's `transient_for`, which is `xdg_toplevel.set_parent` on Wayland,
tells the compositor the child belongs above its parent and it is honoured as a constraint, not a
starting order. Such a window never falls behind, which reads as the rule above being satisfied
rather than broken. The mailbox and a message window are peers, so neither names the other as its
parent, and each client's own sweep is what closes them together.

⚠️ **Nothing here may reach for a focus manager's "move focus" call.** Those act on whichever
element holds focus *now*, which is in the window being moved away from, so a call meant to put
focus in a new window focuses the old one and activates it. That was this contract's own bug on
Windows, at 64 opens out of 64. A window that wants focus somewhere names the element.

⚠️ **A window is shown once the input that asked for it has been delivered, never from inside it.**
A double-click raises its "open a window" event in the middle of the second press, and the list
still has that press to finish: it focuses the row under the pointer, and focusing an element
activates the window it is in, so the mailbox climbs back over the window it has just opened. The
same gesture through the row's context menu never showed it, because a menu item's invoke leaves no
press behind. On Windows the shell shows a window a dispatcher turn after it is asked for, which
costs nothing measurable and is what holds the rule above; the reader it draws is minted at once, so
the body is already being fetched while the press finishes. This is the app's own arrangement, not a
toolkit defect: a control focusing what was clicked is what a list is supposed to do.

## One application's windows

**Every window a client opens is the app's own window in the desktop's window list, switcher and
dock.** A window filed under a second application is one the reader has to hunt for: it carries
neither the app's name nor its icon, and the switcher the desktop offers for moving between one
application's windows will not reach it. macOS and Windows get this from the toolkit, where a
window belongs to the running application by construction. GTK does not: a window that is in no
`GtkApplication`, which both of these deliberately are not, carries the **process name** as its
Wayland `app_id`, so the process claims the application id as its program name instead
(`client-traps.md`).

## An action reaching more than one window

**A body that changes underneath its readers reaches every reader showing that message.**
Answering an invitation rewrites its card, and a window still offering Accept over times the user
has already agreed to is the failure this exists to prevent. The core republishes by message, so
the pane and every window on it move together, and a reader on a different message is untouched.

## Reachable without a pointer

**A double-click is not an affordance for everyone.** It cannot be reached from the keyboard or
invoked by a screen reader, so every client also offers the same thing as a **named item on the
message row's context menu** (`action_open_in_window`). That item, not the gesture, is what the
capability matrix claims.

## Per-platform

| | macOS | Windows | Linux | iOS/iPadOS | Android |
|---|:---:|:---:|:---:|:---:|:---:|
| One core per process (no second main window) | ✅ | ✅ | ✅ | — | — |
| Double-click a row → reading window | ✅ | ✅ | ✅ | — | — |
| "Open in new window" on the row's context menu | ✅ | ✅ | ✅ | — | — |
| Full action row in the window | ✅ | ✅ | ✅ | — | — |
| Reply / forward → composer window | ✅ | ✅ | ✅ | — | — |
| The pane's composer pops out into a window, holding all it held | ✅ | ✅ | ✅ | — | — |
| Main window closing sweeps both | ✅ | ✅ | ✅ | — | — |
| A closed window is freed, with what it held | ✅ | ✅ (the empty window is kept) | ✅ | — | — |
| A window stays in front of the mailbox | ✅ | ✅ | ✅ | — | — |
| The mailbox can be raised back over it | ✅ | ✅ | ✅ | — | — |
| The windows are all one application's | ✅ | ✅ | ✅ | — | — |
| A message file opens in a reading window, one per file | ✅ | ✅ | ✅ | ✅ a sheet | ✅ a screen over the app |
| An attachment that is a message opens in a reading window, one per attachment | ✅ | ✅ | ✅ | ✅ a sheet | ✅ a screen over the app |

**How each desktop satisfies the first row**, the question this contract opened and each client
has now answered of its own toolkit. macOS had a real second core behind SwiftUI's ⌘N and that
command is removed. WinUI offers no such command, the shell creates exactly one `MainWindow`, and
a second launch redirects to the running process (`AppInstance.FindOrRegisterForKey`). GTK offers
none either, and `GApplication` hands a second launch to the process already running.

## Known gaps

- **On Windows the mailbox still activates itself after a window opens, and the shell puts the
  window back.** The cause is not known. It is seen during a WebView2's creation, a few times in
  25 opens with a CPU load alongside and rarely on an idle machine, with nothing of ours on the
  stack and four candidates ruled out by measurement (`docs/client-traps.md`). So the Windows
  client corrects rather than prevents: **one** activation, within **750 ms** of a window opening,
  is undone. Both bounds are the point, because a correction cannot tell the fault from a person:
  750 ms is twice the slowest activation ever measured with the app left alone, and correcting only
  once means a mailbox raised a second time is never fought. A press in the mailbox ends it too,
  though Alt-Tab and the taskbar raise no press, which is the whole reason the reach is small. The
  UI suite is deliberately blind to the correction: it fails on the activation itself, so the
  correction cannot launder a regression.

  ⚠️ **A quiet mailbox hides all of this**, which is why the suite's own gate is not enough on its
  own. The seeded harness reconciles a static list a handful of times; a real account reconciles
  continuously, and both the fault and the honest all-clear look different there. A change to any
  of this is checked against a real account by hand as well as by the suite.
- **On Linux nothing gates the stacking itself.** The widget tests assert that neither window names
  the mailbox as its parent, which is the mechanism, but the acceptance suite runs on a **tiling**
  compositor, where a second window is placed beside the first and "in front" means nothing. That a
  window opens in front and that the mailbox can be raised back over it are hand-verified on a
  GNOME session; what a capture there can show is the `app_id` each window carries
  (`swaymsg -t get_tree`), which is the other half of the rule.
- **On Linux, Windows and macOS the first press of a double-click still opens the row in the pane,
  and is undone.** The list raises its own click on that press, before anything can know a window was
  wanted, so the pane and the selection are put back once the double-click arrives (on Windows the
  trailing click is refused as well). The end state is the contract's, and on Windows the pane
  usually never repaints, because it goes on drawing what it had while the correction runs; on
  macOS the message it goes back to is opened again. A composer in the pane is left by that first
  press, and its draft kept in Drafts, as any click on a row leaves it. Anyone who finds a way to
  defer that press without adding latency to every single click should take it. macOS defers it
  in nothing: its list's selection is the toolkit's, so a click opens as Mail's own does.

  In the Drafts folder the first press resumes the draft into the composer ([`drafts.md`](drafts.md)),
  and a composer cannot be put back the way the pane is, so a double-click there opens no window:
  the draft is already open where a draft opens.
- **Closing the mailbox ends the app on Windows and Linux**, so "reopening on the same core" does
  not arise on either: GTK quits with its last application window and Windows has no state where an
  app outlives its windows, and both are their desktop's own convention. The sweep still matters,
  because it is what stops the message windows outliving the list they were opened from, and a
  second launch is still not a second app.
- **Archive and delete closing the window is hand-verified on Windows, not gated.** Proving it
  automatically spends a seeded message on the shared harness and nothing puts one back, so the UI
  suite covers every other rule and leaves that one to a person
  (`clients/windows/Mailcal.UiTests/Suites/ReadingWindowTests.cs` says so in place).
- **A reading window does not follow the message.** Moving or deleting the message from somewhere
  else leaves the window showing what it had; only an invitation's own card is republished. The
  window is closed by the archive and delete on *its* action row, not by the same action taken
  elsewhere.
- **On macOS a composer window's close is not held open.** The draft is kept by the composer as
  it goes, through the same way out a composer in the pane takes. Windows holds its close on
  `AppWindow.Closing`, the toolkit's own hook, while the composer saves.

  ⚠️ On macOS that is the *safe* answer, not only the simple one. Intercepting a SwiftUI
  window's close means taking over its `NSWindowDelegate`, which is SwiftUI's own: doing that
  broke `dismiss()` so thoroughly that a closed draft left an empty window on screen. Any client
  tempted to hold the window open should reach for its toolkit's supported hook or leave it alone.
