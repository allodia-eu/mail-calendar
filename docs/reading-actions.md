# Reading-view actions: cross-platform contract

**Scope.** The action row above an open message: which actions sit on it as buttons, which sit
behind the **overflow menu** at its end, and what exporting a message writes. It binds every
client that draws a reading view.

**Principle.** The row carries the actions someone reaches for on most messages; the overflow
carries the ones a smaller number of people reach for often. Both are the same actions on every
platform, in the same order, because "the menu at the end of the row" has to mean one thing when
a user moves between their phone and their desk.

## The row

Reply, reply-all and forward at the **start**; archive and delete at the **end**; the overflow
button **last of all**, after both of them. Nothing is added between the mailbox actions and the
overflow: it is the end of the row on every platform, which is what makes it findable without a
label. (Which of archive and delete comes first is each platform's own; only the overflow's place
is fixed here.)

**On a phone and a tablet the row leaves the page for the screen's bars**, and the tab bar stays
while a message is open so the calendar is one tap away. The same actions, in three groups: archive
and delete; the **default answer** with a chevron beside it holding the other answers; the overflow
last of all. **On iPhone and iPad** all three are the trailing end of the navigation bar: a tab bar
is for moving between sections, never for acting on one. **On Android** archive, delete and the
overflow are the top app bar's, and the answers are large buttons in a row of their own at the foot
of the screen, above the navigation bar: the default answer, Forward, then the chevron with the
other answer. That is where Android's own mail app keeps them, and where a thumb reaches on a phone
held in one hand; the default answer takes the most room. The default answer is
**reply-all when it would reach someone a plain reply does not** (the account's own address never
counting), else reply; the core decides it (`ReadingSnapshot.default_reply_all`) from the same two
suggestions the composers prefill, so the default never claims more people than the reply-all
composer then shows. Your own message to one person is reply-all as well: a plain reply would
address you, and reply-all also reaches them. Until the body arrives it is reply. The sun/moon is
the overflow's first item there, the top bar having no room for a seventh button. Everything between
the bars, the subject, the rest of the conversation, who sent it and the message itself, **scrolls
as one page**. A desktop keeps the row above the message, with every answer on it.

In a dark app the **sun/moon toggle** sits immediately before archive and delete, an icon at every
width like the overflow. It is a view of the message rather than an action on it, so it opens the
trailing group instead of joining the replies, and it is absent in a light app
([`reading-dark-mode.md`](reading-dark-mode.md), rule 3).

Labels collapse to icons on a narrow pane ([`../clients/apple/Packages/MailcalKit/Sources/MailcalUI/ReadingView.swift`](../clients/apple/Packages/MailcalKit/Sources/MailcalUI/ReadingView.swift)
and its Windows twin measure this); the overflow button is an icon at every width and carries the
same accessible name, `a11y_more_actions`, everywhere.

**The row fits the pane, whatever that costs it.** Labels go first, then the control size itself:
six touch-sized icon buttons are wider than any phone, and a row that outgrows its pane is not
clipped on its own, it *sets* the pane's width, so the header above it and the message below it
hang off both edges of the screen. Measuring is what decides, never a width written down here or
in a client: a longer language, a larger text size and a narrower phone each move the answer. What
may not move is the target a finger gets, so a smaller control stays a 44-pt button.

**The row stays put; the rest of the header does not.** Who sent the message, who else got it,
what it carries and any banner over it belong to the *message*, so wherever a client can do it they
scroll away with the body and the action row alone stays on screen. A reader who has scrolled to
the end of a newsletter is exactly the reader who wants to archive or reply to it, and having to
scroll back up first is a cost paid on every message to save one line of chrome.

Where a client cannot do it the header stands still above the body, which is the fallback, not a
second design; each such client says so in the matrix below.

**It is the same control as the buttons beside it**, at both of the row's widths. Each platform
uses whatever gets it there: Windows and Android hang a native menu off a button, and the Mac
builds an ordinary button that presents a popover, because a SwiftUI `Menu` cannot be made to match
a bordered button's height and breaks the row's width measurement
([`client-traps.md`](client-traps.md)). In a navigation bar, where iPhone and iPad put it, it is a
system `Menu` like every other bar item. What the contract fixes is the result, not the mechanism:
a reader should not be able to tell the overflow apart from its neighbours except by its glyph.

## Where the pane goes next

Archive and delete from a reading **pane** move it on to the next message down, or to the one
above when the message was the last, so working through a folder never means going back to the
list for each message. Only an empty list leaves the pane empty. A reading window closes instead,
being one message rather than a place in a list ([`reading-window.md`](reading-window.md)); a
phone, whose reading view is a screen of its own, goes back to the list; and a batch over a
selection clears the pane, because the row it would move to may be in the same batch
([`list-selection.md`](list-selection.md), rule 7).

**The pane lands where a click on that row would have taken the reader.** The core decides which
message that is (`stop_after_removing`, or `stop_after_removing_from` over rows a host built
without the engine facade), asked before the archive or delete is dispatched while the
message is still listed, so every client lands on the same one:

- A collapsed conversation is the message clicking it opens: its newest, whatever its kind
  ([`row-actions.md`](row-actions.md), rule 2), or in Drafts the draft its row summarises. An
  expanded one offers each of its messages. Which conversations are expanded is the client's to
  know, so the client names them.
- The answer says what kind of message it is, and the client opens it exactly as clicking its row
  does: a draft resumes in a composer ([`drafts.md`](drafts.md)), anything else opens for
  reading. A pane that moved on into a reader where a click would have resumed the draft shows
  the draft as something it cannot edit.

## What may go in the overflow

- **Actions on the message as a document**, rather than on its place in the mailbox: exporting it
  and printing it, and later reading its source.
- **Create rule**, which makes a mail rule from the message's sender and folder
  ([`mail-rules.md`](mail-rules.md), rules 23 and 24). It is the overflow's last item, after Print,
  and is left out where the message's account offers no rules
  (`MailcalApp::rules_offered(account)`). It dispatches
  `RulesIntent::NewFromMessage` and shows Settings → Rules; it writes nothing itself.
- **Labels…**, which opens the label picker on the message ([`labels.md`](labels.md), rule 27). It is
  the overflow's first item and is left out where the message's account offers no labels
  (`MailcalApp::labels_offered(account)`). The header shows the message's labels, all of them, and
  a press on one searches for it.
- **Never a duplicate** of a button already on the row. A user who cannot find archive does not
  need a second archive; they need a wider pane, which the icon collapse already gives them.
- **Never something irreversible.** Delete stays a button someone can see before they press it.
  An action that cannot be undone does not belong behind a menu that has to be opened first.

The menu is present on every platform including phones, where it is the same icon at the end of
the same row. It is not a desktop-only affordance: the actions behind it are no less useful on a
phone, and a menu costs one icon.

## Exporting a message

**The file is the message that arrived, byte for byte.** The core writes the raw RFC 5322 source
the engine cached (`Engine::message_source`), never a document assembled from the reading view.
The reading view is a *rendering*: its HTML has been sanitised, its inline images rewritten to
`data:` URIs, its parts decoded. A file built from that would open in another mail client as a
plausible message that is not the one the sender sent, and no signature over the original would
still verify.

**The name comes from the core**, through `message_export_file_name(subject)`. A client passes the
subject **it displays**, so an untitled message exports under that client's own "(no subject)"
rather than a second, English name. The core flattens path separators, drops control and
bidirectional characters, replaces the punctuation a filesystem reserves, bounds the length and
appends `.eml`. No client writes its own version of that: a subject is free text, and five answers
to "what is a safe file name" are five different files, some of them written somewhere nobody
chose.

**The host chooses where.** A save panel on the desktops, the share sheet on iPhone, iPad and
Android, exactly as saving an attachment already works. The bytes never cross the FFI; the host
hands down a path and Rust writes it.

**A failure is always reported**, with `message_save_failed`, in whatever way that client already
reports an attachment save. A message that could not be exported never reads as one that was, and
a half-written file is removed rather than left as a damaged message. Success is announced only
where that client announces an attachment save (`message_saved`, on Android and Linux); on the
other three the file appearing where the user put it is the confirmation.

**It is not an `Intent`.** Exporting moves nothing, marks nothing and syncs nothing: it is a read
plus a host file write, so it is a direct FFI call like `save_attachment`, and the
dispatch → snapshot loop never sees it.

⚠️ **Fetches when the source is not cached**, so every client calls it off the main thread. A
message whose body has been read exports with no network at all; one that has not been opened
since a size cap dropped its source will fetch it.

## Saving every attachment

**Save all sits in the attachment list's header**, beside its title, as an ordinary button of the
same size as each file's Save. It is offered from **two files up**, which the core decides
(`attachments_offer_save_all`): with one file, the Save beside it already does exactly this.

**The core writes the files** (`save_all_attachments`), into a folder the host names, and returns
the paths it wrote in the order the list shows them. The bytes never cross the FFI.

- **Each file keeps the sender's name**, made safe for a filesystem by the same normalisation a
  composer attachment gets: no separators, no control or bidirectional characters, bounded length.
- **Nothing in the folder is written over.** A name already taken, by a file that was there or by
  an earlier attachment of the same name, is numbered before its extension (`scan (2).pdf`), as a
  file manager names a second copy. Each file is created exclusively, so one that appears between
  the check and the write is not truncated either.
- **All or nothing.** Every file is decoded before the first is written, and a write that fails
  removes what the save already wrote: a folder never holds part of a message's files with
  nothing saying which part.

**The host chooses where**, as it does for one file. A folder picker on the desktops, written into
directly. On iPhone and iPad the files go into a staging folder of the app's own and then to **one
share sheet**, whose "Save to Files" takes them all to one folder. Android has no path the core can
write to in a picked folder, so the core writes into a staging folder and the client copies each
file into a document it creates in the picked tree, under the same name; that copy is all or
nothing too.

**The button shows it is working** from the moment a folder is chosen until the files are written,
as each file's Save does ([`waiting.md`](waiting.md)), and a failure is reported with
`attachments_save_failed` wherever that client reports a failed attachment save. Success is
announced (`attachments_saved`) only where a single save is: on Android and Linux.

It is not an `Intent`, for the reason exporting is not one.

## Printing a message

**The page is built once, in the core**, through `render_message_print_html`: the subject, then the
lines the reading header draws (From, To, Cc, Bcc and the date, under the label **Sent**), then the
body. A client passes each line under the label it already shows and the date as it already
formats it; a line with nothing in it is dropped by the core, so no client filters. Every header
value is escaped, so a subject or an address is text on the page and never markup. The subject is
also the page's `<title>`, which WebKitGTK names the print job after; without one the job takes the
page's URL, which for a page loaded from a string is the message itself. The other clients name
the job themselves, from the same subject.

**It is the reading document with a header on top**, not a second renderer: the body is the
snapshot's sanitised fragment (or its plain text, escaped and kept to its own line breaks), wrapped
by the same `render_document`, so the CSP, the base stylesheet and the reflow are the reading
view's. The reader's remote-images choice for this message is passed through: **a print never
loads what reading did not**, so it cannot be the way a tracking pixel fires.

**It is laid out in a web view nobody sees**, carrying every native gate of
[`rendering-security.md`](rendering-security.md) that the reading host carries, and handed to the
platform's own print dialog, which owns the printer, the paper and saving as PDF. The reading
pane's web view is not reused: it holds no header, and a plain-text body is not in a web view at
all on Apple and Android. **Each print has a web view of its own**, because a dialog prints the
page its web view holds when the reader presses Print in it, not the page it opened on, so a later
print must never load into a web view an open dialog is still reading.

**The dialog belongs to the window Print was pressed in**: it opens in front of that window and
holds it until it closes, so it cannot open behind the app and a second press cannot reach it.

**Print is offered once the body has arrived.** Before that, while an open is still running, and
after a fetch that failed, the item is in the menu and disabled: a printout of a message with no
body is a header on a blank page. A client that could not lay the page out reports it with
`message_print_failed` where it reports a failed export.

It is not an `Intent`, for the reason exporting is not one.

## A message from a file

A saved message opened from the file manager ([`os-integration.md`](os-integration.md)), or an
attachment opened as a message ([`reading-window.md`](reading-window.md)), has no account and no
place in a mailbox, so **its row offers only what needs neither**: the overflow
with **Print**, the sun/moon toggle in a dark app, and the attachment bar (each file's Save and
Open, and Save all). The core marks such a snapshot `from_file`, and a client decides from that
alone, never from where it opened the window.

- **No reply, reply-all or forward.** Each seeds the composer from a stored message (its quoted
  parts, staged attachments and thread), which a file does not have.
- **No archive or delete.** The message is in no folder.
- **No Save as `.eml`, no Create rule and no Labels….** The first is the file the user already
  has; the others need an account's rules or labels ([`labels.md`](labels.md)).
- **No invitation card**, even when the file carries a calendar part: answering needs an account
  and the delivery headers ([`invitations.md`](invitations.md)).
- **Attachments are decoded by the core from the file**, through `save_message_file_attachment`
  and `save_all_message_file_attachments`, under every rule of "Saving every attachment" above and
  of the attachment bar in [`rendering-security.md`](rendering-security.md).
- **People in the header keep their menu**: Copy address, and New message, which opens a composer
  from the default account as a `mailto:` link would.
- **The date under the subject is the message's own**, from the core (`date`), since no list row
  has supplied it.

## Per-platform

| | macOS | iOS/iPadOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|
| Overflow menu at the end of the action row | ✅ | ✅ | ✅ | ✅ | ✅ |
| Touch: actions in the screen's bars, default answer from `default_reply_all`, tab bar kept | n/a | ✅ navigation bar (`ReadingView.TouchActions.swift`) | n/a | ✅ top app bar, answers at the foot (`ReadingTopBar.kt`, `ReadingAnswers.kt`, `MainActivityMailboxTab.kt`) | n/a |
| Archive/delete moves the pane on to the core's `stop_after_removing`, opened as a click would | ✅ | ✅ (iPad) | ✅ | — | ✅ |
| Header scrolls, row stays put | ✗ | ✅ | ✗ | ✅ (`ReadingPage.kt`, `ReadingWebView.kt`) | ✗ |
| Save as `.eml` | ✅ | ✅ | ✅ | ✅ | ✅ |
| Destination | save panel | share sheet | save picker | share sheet | save dialog |
| Result reported | inline error | inline error | inline error | toast | banner |
| Print | ✅ | ✅ | ✅ | ✅ | ✅ |
| Create rule, where the account offers rules | ✅ | ✅ | ✅ | ✅ | ✅ |
| Labels…, where the account offers labels, and the labels in the header | ✅ | ✅ | ✅ | ✅ | ✅ |
| Save all attachments, from two files up | ✅ | ✅ | ✅ | ✅ | ✅ |
| Save all destination | folder picker | share sheet | folder picker | folder picker, copied in | folder dialog |
| Save all shows it is working | spinner | spinner | spinner | spinner | spinner |
| A message from a file: Print and the attachment bar only | ✅ | ✅ | ✅ | ✅ | ✅ |
| Print dialog | `NSPrintOperation` sheet | `UIPrintInteractionController` | `PrintManager`, with preview | `PrintManager` | `WebKitPrintOperation`, through the print portal in the Flatpak |

## Known gaps

- **View source is not built.** It is named here because the menu's rules were written for the
  set, not for the items it ships with: an item that is a duplicate of a row button, or that cannot
  be undone, is refused whichever arrives next.
- **No print shortcut.** On the desktops Print is reached through the menu only; neither Cmd+P
  nor Ctrl+P is bound to it yet.
- **The Linux print dialog is not attached to the window in the Flatpak.** Inside the sandbox
  WebKitGTK prints through the desktop's print portal and names no parent window to it, so the
  dialog opens as a window of its own rather than over the app, and the app stays usable while it
  is up. A print started meanwhile opens a second dialog; each keeps the page it was asked for.
  Outside the sandbox the toolkit's own dialog is modal to the window.
- **A Windows printout is page images, not text.** Windows' print dialog previews and prints XAML
  elements, and the page reaches it as a PDF that WebView2 lays out at the chosen paper size, which
  Windows' PDF renderer draws to an image per page at 300 dpi. On paper the difference does not
  show; in a PDF saved through the dialog the text cannot be selected or searched. WebView2's own
  system dialog prints text, but it has no preview and opens as a window of the web view's process
  rather than of the app, so Windows may put it behind the app.
- **No multi-message export.** Selecting several messages and exporting them is not offered
  anywhere; the export acts on the open message only.
- **The header scrolls with the message on iPhone and iPad only.** Everywhere else it stands still
  above the body. On macOS the obstacle is the platform's: the scroll the header would have to ride
  is the web view's own, and `WKWebView` exposes no scroll view there to read it from, which is the
  same limit [`reading-zoom.md`](reading-zoom.md) records for measuring a message's width. Windows,
  Android and Linux are simply not done yet, and none of them has that obstacle: WebView2, Android's
  `WebView` and `WebKitGTK` all report a scroll position.

## People in the header

**Scope.** The sender and every recipient the reading header names, and what each one offers.
Binds every client that draws a reading header.

1. **Each person is a target of their own.** A header never draws recipients as one joined string:
   the core hands the people apart (`sender`, `to_people`, `cc_people`, `bcc_people`), and a client
   makes each one an element a menu can attach to. The look is the same as one line of text:
   `Name <address>`, a comma after all but the last, wrapping where the line did.
2. **The core decides the menu.** `participant_actions(address)` lists the entries in the order to
   draw them: **Copy address**, then **New message**. It lists none for an address the composer's
   own recipient check refuses (the one a `mailto:` link is held to: one `@`, no quotes, brackets,
   separators, whitespace, control or bidi format characters), and the client then draws that person
   as plain text, with no menu. No client builds its own list. *Add to contacts* is not offered yet; nothing in the
   contracts says where a message seeds a contact.
3. **New message** opens the composer through the path a `mailto:` link takes, with the address as
   the only recipient (`participant_new_message(address)` returns that pre-fill, decoded by the same
   function a link is, and nothing when it would name no recipient). The reader decides where it
   opens, as for reply: the pane's composer for the pane, a composer window for a reading window.
   Nothing is sent.
4. **How it opens.** A click or tap, the platform's context menu (right click, Menu key,
   Shift+F10, long press) and a screen reader's action list all open the same menu, so it is
   reachable without a pointer. The target is named **Actions for \<person>** (`a11y_person_actions`).
   On a phone the people are in the details under the recipients line, and the sender's name and
   address lines are targets as well.
5. **Long lines fold.** `people_fold(count)` says how many people of a To, Cc or Bcc line are
   drawn (ten) before the rest fold into one **+N more** target (`reading_people_more`, named
   `a11y_people_more`), which expands that line in place; one more than the limit is shown, not
   folded. Folded people are not built, so they are neither on screen nor in the tab order, and a
   different message folds the line again. A very long name wraps inside the line, never past it.
6. **On behalf of.** When the message's `Sender` names none of its `From` addresses (compared
   without regard to case), `ReadingSnapshot` carries that person as `sent_by`, and the header reads
   "*sender* on behalf of *author*" (`reading_on_behalf_of`), the author staying the primary name and
   avatar. A message without a `Sender`, or with one equal to the `From`, is drawn as it always was,
   on every provider (IMAP and Microsoft Graph fill the sender from the `From`). Each of the two is
   a person with a menu; the phone's name line acts on the author, and the delegate is a target in
   the details. Gmail carries no `Sender` until the engine asks for it, so a Gmail message shows
   none.

| | macOS | iOS/iPadOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|
| Each person its own target | ✅ | ✅ | ✅ | ✅ | ✅ |
| Menu: Copy address, New message | right click, click | tap, long press | click, right click, Menu key | tap, long press | click, right click, Menu key |
| Named action for a screen reader | ✅ | ✅ | ✅ | ✅ | ✅ |
| "On behalf of" | ✅ | ✅ | ✅ | ✅ | ✅ |
| Long lines fold behind "+N more" | ✅ | ✅ | ✅ | ✅ | ✅ |
