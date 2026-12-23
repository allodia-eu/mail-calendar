# Drafts: cross-platform contract

**Scope.** Keeping an unfinished message on the server so the user's other devices and their
webmail see it, what triggers a save, where the words live between one save and the next, and
how one is picked back up. Binding on every platform that ships a composer.

**Principle.** *A draft belongs on the server, and the copy there is named by a key the server
chooses, not by anything the message carries.* Everything below follows from those two facts.

The verbs are the engine's (`Engine::put_draft`, `Engine::delete_draft`), reached through this
core's `Intent::Drafts`. Both go through the durable outbox, so a save made with no network is
queued rather than lost.

## The key is the join, never the `Message-ID`

`put_draft` answers with the key the draft is now stored under, and **that key is what names the
draft next time**. It is not necessarily the key that went in:

| Transport | On a re-save | What moves |
|---|---|---|
| IMAP | writes the new message, removes the old | the key |
| JMAP | writes the new message, removes the old | the key |
| Graph | rewrites the draft in place; writes a new one and removes the old when the draft carries an iTIP part or was deleted elsewhere | nothing; the key when it writes a new one |
| Gmail | updates the draft object in place | the `Message-ID` |

So the key moves on every re-save over IMAP and JMAP and on some over Graph, and Gmail, which
keeps it, moves the header instead. There is no field that survives a save on all four, which is
why the caller keeps what the save returned
and passes it back as `replacing`. A caller that matched on the `Message-ID` would work
everywhere except Gmail, and on Gmail it would store a second copy on every save.

The core holds that key per open composition and hands it to the next save. A client never sees
it and never needs to: it names its composition, and the core does the rest.

**A save the outbox stored hands its key back the same way.** A save made with no network
settles during a later drain, with nobody watching, and a settled op is not in the queue read:
the drain report is the only place that key is ever named. The core takes it from there and puts
it on the composition, so a composer left open through an outage supersedes its own stored copy
when the network returns rather than leaving a second one behind.

## A save supersedes; a send does not

Saving is the one mail write this app repeats on purpose. The engine makes that safe from both
ends: a queued save withdraws the one it supersedes, so five saves with no network leave the
server one write rather than five, and the provider call replaces the stored copy rather than
adding to it.

This is the opposite of [`sending.md`](sending.md)'s rule, and the two must not be confused. A
send that reached the server is final and is never repeated. A save is repeated every time the
user pauses.

**A save whose answer was lost is held, not repeated and not failed.** It may be on the server or
not, and on most transports saving again by itself would store a second copy. `DraftStatus` is
`Unconfirmed` and the composer says the draft may not have been saved; the row in the Outbox offers
**Save Again** and **Discard** ([`sending.md`](sending.md)). Nobody has to answer it: a save of
other words takes its place, as does the composition's send, and a draft nobody goes on writing
keeps its row, since that may be the only copy of the words. A save of the **same** words, from the
idle timer, Save as draft or a composer that closes, changes nothing: the row stays and the status
stays `Unconfirmed`, because only the person can ask for those words to be stored a second time.

If the lost save did store a copy, the next sync lists it as a draft of its own: its key was in the
answer that never came, so no save can name it as the one to replace. Once the Outbox has taken the
message, or the draft is discarded in its composer, the core syncs and removes the drafts that carry
the composition's `Message-ID`, which every save of it has and the sent message does not. IMAP, JMAP
and Graph keep that header on a stored draft. The copy stays in Drafts, for the person to delete,
when the account is a Gmail one, which writes a `Message-ID` of its own; when that sync did not
list it, as without a network; and when the composer was closed or the app restarted between the
lost save and the send.

**A save that waits is worded as waiting**, whether the server is out of reach or an older save of
the same draft is still on its way. The newer one goes out after it, and was queued before the older
one had a key, so both copies are in Drafts until a send or a discard removes them as above. A send
takes the waiting saves of its own draft out of the queue.

**A send the Outbox holds takes the stored draft away.** Once Send is pressed the Outbox is
the message's one place ([`sending.md`](sending.md)), whether it has gone out, is waiting,
awaits confirmation or was refused, and a copy left in Drafts is a second one: the user would
find it weeks later unable to tell whether it went, or send it a second time. The composer
names its composition on the submit and the core removes the draft; a client that does not
name it leaves one behind.

**A send that never reached the Outbox keeps it.** No account or provider to send through:
nothing holds the message but the draft, and the composer that held the words has already
closed. Removing it there would make sending a way to lose mail.

**Edit on a queued send moves it back here.** It is the one way out of the Outbox into Drafts,
and it saves the message as a draft before the send leaves the queue, so nothing is ever in
neither place. The composer it opens adopts that draft's composition and holds every file, as
a resumed draft's does, and keeps a reply's threading headers on every save and on the send.

**The send owns the composition from the submit on, and a client must not close it.** A composer
is dismissed the moment its submit is accepted, which is validation only: the message has not
been anywhere yet. The close and the send reach the core as separate tasks, so a client that
forgot the composition on its way out would routinely win the race and leave the send with no
record to find, and the draft in Drafts for ever with the message already delivered. The core
finishes with the composition itself when the send settles, whichever way it went.

## When a save happens

**Autosave fires when the composer has been idle for `DRAFT_AUTOSAVE_IDLE`, not on a fixed
clock.** A client starts the interval again on every keystroke, so a user who is still typing is
not interrupted by an upload, and one who stops gets their words on the server a moment later.

The interval is the core's constant, read by every client, so the four cannot disagree about it.

**A keystroke in the message body is something the host has to ask for.** The editor is a web
view and the page has no channel back to its host, which is a security gate rather than an
oversight ([`composer-security.md`](composer-security.md)). So the shared editor bundle counts
its own changes and each host samples that count, at a third of the interval: a draft reaches the
server between one and one-and-a-third intervals after the last keystroke, and never during
typing. The header fields need no sampling on three of the four platforms, because they are the
host's own state and raise their own change.

**The count is read once the editor is seeded, as the baseline.** Taken on the first sample
instead, it would hold whatever was typed before that sample, and a short reply written straight
after opening would never be saved. Taken before the seeds, the quote and the signature would read
as an edit and every composer would save moments after opening. So a host reads it in the same
batch that snapshots the seeded document, before the caret moves, and no sample counts until it
has. A header field the host fills as the composer opens is the same: its change event for that
value is not an edit, including one the toolkit raises after the composer has started listening
(WinUI raises `TextChanged` for a value set in code on a later turn).

**An unchanged draft costs no write.** The core compares what it is given, with the keywords it
asks for, against what it last put on the server and returns without calling the provider when
they match. Pressing "Save as draft" twice, or an idle timer firing on a composer nobody touched,
reaches no server. A composition with a save still waiting never matches: the drain is on its way
to change what the server holds, so nothing there is settled enough to compare against.

**Two saves of one composition never overlap.** A composer has two triggers, the idle timer and
the Save button, and nothing stops both firing. Each save reads the stored key before it writes,
so the second would read it before the first had recorded one, put with nothing to replace, and
leave the server holding two copies of the message still being written. The core serialises
them.

The engine keeps the two provider calls themselves from overlapping, because both saves of one
composition share a resource key and an op leases it. That covers the round trips and nothing
else: the stale read happens here, before the engine is asked anything, which is why this
failure would have been quiet rather than an error.

**A save carries the composer's files.** The write replaces the copy on the server, so a save
that left an attachment out would take it off a draft the user is still writing. A composer
holding files, whether the user picked them or a resume opened with them, saves through the
path that reads their bytes.

**A save carries every keyword the stored copy is to have, on every save.** Most transports store
a new message on a re-save, so a keyword one save leaves out is gone from the copy. The one this
app asks for is the drafted-reply mark: on every save of a composition a drafted reply went into,
and on none otherwise ([`ai.md`](ai.md) rule 25). A resume reads it back from the synced
message. Each save's answer says whether the server kept it, and a server may decline it without
failing the save:

| Transport | Kept as | Declined when |
|---|---|---|
| IMAP | a keyword on the stored message | the Drafts folder takes no keyword of a client's own (`PERMANENTFLAGS` without `\*`), so the server would drop it |
| JMAP | a keyword on the stored message | never on a server that stores drafts |
| Graph | a category, set after the save | the write that sets it is refused; the draft is saved all the same |
| Gmail | a hidden label, set on the message each save stores | the write that sets it is refused; the draft is saved all the same |

**Saving is never something the user waits for.** It has no modal, no blocking spinner and no
error the composer refuses to be dismissed over. `DraftStatus` is a hint, on the same footing as
the sending hint.

**The hint belongs to one composer, not to the app.** A `Surface::DraftStatus` signal says that
some composition's save moved, not which, so every open composer re-pulls its own by naming its
composition. One that has saved nothing yet, and one that has closed, both read `Idle`: never
the state of the composer beside it. This is the rule the reading windows follow
([`reading-window.md`](reading-window.md)), and it binds for the same reason: a desktop opens a
reply in a window of its own, so two composers saving different drafts is the ordinary case, not
an edge.

## Every composer opens the same way

**One call opens every composer, and one call sends from it.** A new message, a reply, a reply to
all, a forward and a draft resumed from Drafts all open through `open_composer`, and a queued send
moved back out of the Outbox raises the same answer, `ComposeOpening`. So does a composer moved from
one view to another, the pane's popped out into a window: it opens on the composition it already
had, holding what the view it left held ([`reading-window.md`](reading-window.md)). A mail link, a share and an
assistant's draft are a new message, or a reply when the assistant names the message it answers,
with a prefill laid over it field by field. A client builds its composer from that one record in
one way, and every composer sends through `submit_composition` on the composition it opened on.
No route can open a composer holding less than another.

**The composition is joined when the composer opens, not when it sends.** The core takes the
conversation the message belongs to (a reply's original as the message it answers and the chain
behind it, a forward's chain alone, a stored message's own headers) and the parts its quoted
original's pictures came from, and puts both on every save and on the send. So a reply saved
before it was ever sent is stored as a reply, still one when it is resumed, and still one when it
finally goes; Thunderbird and Outlook, opening the same draft, see the same `In-Reply-To` and
`References`.

**What the composer opens with comes from the message, not from the screen.** A reply quotes the
message as the core reads it, so one raised from a list row nobody opened quotes its original as
fully as one raised from the reading pane. The quoted original travels as `ComposeOpening::quote`
and the host words its attribution in the user's language, both styles of it, because the core
carries no runtime locale.

**The kind is the message's.** `ComposeOpening::kind` names what the composer is doing. A stored
message in a conversation is a forward when its subject opens with a forward prefix (`Fwd:`,
Outlook's `FW:` and its translations) or when it only continues the conversation without answering
a message, and a reply when it answers one; one in no conversation is new. The subject is needed
because Thunderbird and Outlook both set `In-Reply-To` on a forward, to the message forwarded. So a
resumed reply opens as a reply, titled as one, rather than as a new message. Which reply it was is
not something any header says, so it reopens as a reply.

## Picking one back up

A draft opens into a composer, not into the reading view, wherever it is listed: in Drafts, in a
search result, or inside a conversation shown from another folder. The composer it opens saves
**over** that copy rather than beside it. A conversation's own row in Drafts does the same with its
latest message, which in Drafts is a draft. The row says whether it is a draft (`FlatRow::draft`,
`ThreadMessage::draft`), read from the same keyword the first gate below asks, so a client never
decides it by the folder it is showing. The core joins the two: the composition
takes the stored draft's key, so its first save supersedes and a discard removes, and the draft's
own `Message-ID`, so every save of it goes on naming the one message. A draft written elsewhere may
carry no `Message-ID`, and a new one serves as well: what that header has to be is the same on
every save of one composition, and it is the key that names the copy being replaced.

**Everything the composer does not open with, its next save deletes.** That is what makes a
resume stricter than a forward, which only shows less when it carries less. Three gates follow
from it, and all three refuse rather than open a composer that would save over the draft:

- **The message must be a draft.** Asked of the message, never of the folder it was opened
  from: the engine normalises every transport's own tell onto one keyword, so the answer is
  the same in a search result and inside a thread. A composition that adopted an ordinary
  message's key would have its first save rewrite received mail and its discard delete it.
- **Its content must be readable.** A composer opened on an error and saved anyway replaces
  the draft with whatever was on screen.
- **Its files must be staged first.** They are written into the host's staging directory
  before the composer opens, exactly as a forward's are ([`sending.md`](sending.md)), and
  staging is all or nothing. A composer that opened without the file the user attached
  yesterday takes it out of their mailbox on the next save.

**Opening one can take a moment.** A draft is opened from a list row, not from the reading
view, so unlike a forward it cannot count on the message already being cached: the first open
fetches it. A client does what it does for a slow reading open rather than freezing, and the
composer appears when the answer does.

**The body comes back as it was written.** The core hands the composer the draft's HTML,
sanitised as a reading view's is, with every picture the draft carries as a part already turned
into the `data:` URI the editor shows it from (`ComposeOpening::body_html`). The editor reads it
back into its own document (`setComposerBody`, `clients/composer/src/read_html.ts`): the
formatting, the lists and tables, the pictures, the quoted original and the signature. A draft with
no HTML opens as its text.

**What this app saved reopens as exactly the document it was saved from.** Every part of that is
carried in the HTML itself, in markup any client reads, so nothing about it is particular to this
app:

- **Spaces and tabs as typed.** A space that would collapse is written as `&nbsp;`, alternating
  with ordinary ones so a line still wraps, and a tab sits in a `white-space: pre` span. The reader
  lays whitespace out as a browser does, so it reads back exactly the spaces that were on screen.
  The same markup is what keeps them for a recipient.
- **One form for each line.** The editor emits neighbouring runs with the same formatting as one,
  which is all an HTML reader can recover.
- **A quote's and a signature's text follow their markup.** The `text/plain` half of either is
  derived from its HTML whenever the editor emits it, so a quote the user trimmed is trimmed in both
  halves, and reopening derives the same text again. Their markup goes out as the editor held it:
  re-sanitised (Gate 10, [`composer-security.md`](composer-security.md)) but never linkified.
- **Pictures keep their names.** A picture keeps the `Content-ID` of the part it came from, and a
  signature's picture is given one made from its bytes, so a second save names it as the first did.

This is checked rather than assumed. The core generates documents across the editor's whole schema,
passes each through the save's own builder and the reopen's own sanitiser, and writes the result
to `clients/composer/tests/fixtures/reopened.json`; the editor's suite then reads every entry back
and requires the document it was saved from.

**What Thunderbird and Outlook saved reopens as they show it.** A draft is one more message in
the user's mailbox, and the same person picks it up in whichever client is in front of them, so a
draft started in either opens here holding what that client showed, and one saved here opens there
the same way, because everything the editor writes is standard HTML:

- **Lines and paragraphs.** A line is set without spacing, as Enter makes one here and as Outlook
  and Gmail write every line, spacing a message with blank lines; a paragraph is set apart from the
  next, as Thunderbird writes one. The renderer writes a line as a `<div>` and a paragraph as a `<p>`
  with its spacing stated inline, because Word, which every Windows Outlook renders with, gives a
  bare `<p>` 14pt above and below, and an Outlook draft saved here would come back spread across
  the page. A `<br>` inside a paragraph breaks the line, not the paragraph.
- **Formatting.** Headings, alignment, an indent at the depth the other client gave it (Outlook
  indents by a quarter or half inch, Thunderbird and Gmail by 40px), a horizontal rule, a typeface,
  and a size at the exact size it was set, read from pixels, points or `<font size>`. Thunderbird's
  `<blockquote>` used as an indent is an indent; Word's paragraph holding a single no-break space is
  a blank line; a list written directly inside another list belongs to the item above it.
- **The quoted original.** Thunderbird's `.moz-cite-prefix` over `<blockquote type="cite">`, Gmail's
  `.gmail_attr` over `.gmail_quote`, Thunderbird's forward container with its header table, and
  Outlook's top-bordered block of bold `Label:` lines all become the quote region, with the
  attribution they show. A `<blockquote>` nobody marks as a quote is an indent.
- **The signature.** Thunderbird's `.moz-signature`, Outlook on the web's `#Signature`, and the
  paragraphs Word bookmarks `_MailAutoSig` become the signature region, kept as they were written.

The core's sanitiser keeps the markup each of these is read by: `<font>`'s colour, face and size,
`type` on a blockquote, and `name` on an anchor ([`composer-security.md`](composer-security.md)).
This is checked against drafts each client stored by hand on the harness, kept byte for byte under
`clients/composer/tests/fixtures/interop/`: the core opens each through `open_composer` and writes
what the editor receives to `interop.json`, and the editor's suite requires what that client drew.

**A reopened quote shows both attributions.** A stored quote carries the style it was saved in,
the one-line "On … wrote:" or the header block, and nothing of the other. When the message it
quotes is still in the store, found in the draft's own conversation by the `Message-ID` its
headers name, its headers come with the opening (read from the store, so this works offline, and
without its body, which the draft already holds), and the host completes the missing style from
them (`completeComposerQuoteAttribution`). Only the empty half is filled, so the half the draft was
saved with stays exactly as it was written. A draft stored as text alone holds its quote in its
words, so it is handed no original to quote again. The style picker opens on the style the quote was
saved in. A quote whose original cannot be found (a queued send moved back out of the Outbox is not
stored yet, and an original can have left the synced window) keeps the one style it has, and no
picker is offered for it, since switching would show an empty attribution.

**A resumed composer seeds no signature, and never touches the one it opened with.** The body
already carries the signature it was written with: seeding one would put a second under it, and
resolving "none" for it, on open or when the sender changes, would take that signature off and the
next save would store the draft without it. It is the same reason a message withdrawn from the
Outbox seeds none ([`sending.md`](sending.md)).

**Files it opened with are not something written.** A resumed draft's files, like a forward's,
are already in the mailbox, so a composer closed over them unchanged is a composer nothing was
written in and writes nothing on the way out.

**The first save after a resume always writes.** The unchanged check compares against what
this app last put on the server, and the composer renders its own document rather than the
stored bytes, so claiming the two match would skip a save the user can see is needed.

## The draft is never in three places

The core keeps **no copy of its own on disk**. A draft is either on the server, or in an outbox
op waiting to reach it, and both of those are durable already. A third copy under the app's data
directory would be a second place holding the user's mail, and it would buy nothing: the outbox
records the save before the provider call, so an attempted save survives a crash without it.

What the core does hold, for as long as the composer is open, is the small record joining a
composition to its stored key. That is session state, and losing it costs nothing: the draft is
in the Drafts folder, where it is opened again by the key it already has.

## What the body passes through

A saved draft is rendered by the same builder a sent message is, so the quoted original and the
signature are re-sanitised to the inert subset on the way to the server
([`composer-security.md`](composer-security.md)). A draft is read back later by a mail client,
this one included, which makes it exactly as much of a rendering surface as a received message.

## Leaving a composer

**Leaving a composer keeps the draft, and asks nothing.** A click on another message or folder, a
link or a share opening a new composer, a closed composer window and Android's back gesture all
leave it: the composer saves what it holds and closes. Autosave already put the words on the
server, so a question at that point would offer only one way to lose them.

**The save and the close are one call**, `save_draft_and_close`. Each intent is its own task, so
a close sent after a save could land first, leaving the save no stored key to supersede and the
server two copies. A composer whose words are already saved writes nothing on the way out.

**Moving a composer is not leaving it.** A composer popped out of the pane into a window takes its
composition with it, so the pane neither saves nor forgets it on the way out; the window does both
when it is left in turn ([`reading-window.md`](reading-window.md)).

**A composer nothing was written in closes without saving.** The test is the one the composer
already makes: a header edited, or a body that differs from what it opened with. So a reply that
still holds only its quoted original leaves nothing in Drafts, and neither does a resumed draft
nobody touched, which is in Drafts already.

**Discard is the one way to throw a draft away**, so it asks "Discard draft?" first whenever
there is something to lose: the composer was written in, or `draft_is_stored` says a copy is in
Drafts or queued for it. With neither, it closes at once. Keep editing leaves the composer exactly
as it was.

**Where Discard sits follows from whether anything else leads out.** On a desktop the composer is
a pane or a window, and a click elsewhere or the window's own close is the way out, so Discard
takes the place of the composer's Cancel. Where the composer takes over the app (the whole screen
on iPhone and Android, a page sheet on iPad that nothing but its close control dismisses) that
control is the only way out, so it stays and means leaving, labelled Close, and Discard joins Save
as draft as a control of its own.

## Discarding

Discarding removes the stored copy through the same outbox. A draft that is already gone settles
as done rather than failing, so a discard retried after a lost response does not park for ever.

Discarding a composition that was never saved reaches no server: there is nothing there to
remove.

**A discard withdraws a save still waiting for a network.** The queued op is a copy of the
message too, and the composer it belonged to is gone: left in the outbox it drains after the
discard and stores the draft the user threw away, under a key nothing holds any more. A
withdrawal can be refused, because an op mid-round-trip cannot be called back; that is logged
and the removal below runs on whatever key the composition had.

**A discarded composition stays discarded.** The core refuses any later save that names it, and
so any composition an accepted send finished. Its composer can outlive the discard by a moment (a
window still closing, an idle timer already running), and a save then would store the message
again as a draft nothing can name. A host closes the composer after the discard, never before it,
and on the Mac only once the "Discard draft?" alert has gone, because a window with that alert
still attached ignores being closed.

## Per-platform

| | Apple | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|
| Autosave while composing | ✅ | ✅ | ✅ | ✅ |
| Autosave measures edits from the seeded editor, so an untouched composer saves nothing | ✅ | ✅ | ✅ | ✅ |
| "Save as draft" | ✅ | ✅ | ✅ | ✅ |
| Discard removes the server copy | ✅ | ✅ | ✅ | ✅ |
| Resume from the Drafts folder | ✅ | ✅ | ✅ | ✅ |
| A conversation's row in Drafts resumes its latest draft | ✅ | ✅ | ✅ | ✅ |
| A draft resumes wherever it is listed, not only in Drafts | ✅ | ✅ | ✅ | ✅ |
| A resumed draft opens formatted, its pictures and quote included | ✅ | ✅ | ✅ | ✅ |
| Every composer opens through `open_composer` and sends through `submit_composition` | ✅ | ✅ | ✅ | ✅ |
| A reply or forward saved as a draft keeps its conversation | ✅ | ✅ | ✅ | ✅ |
| A resumed reply opens as a reply, both attributions known | ✅ | ✅ | ✅ | ✅ |
| A resumed draft keeps the signature it opened with | ✅ | ✅ | ✅ | ✅ |
| Sending takes the draft away | ✅ | ✅ | ✅ | ✅ |
| Leaving the composer keeps the draft, unasked | ✅ | ✅ | ✅ | ✅ |
| Discard asks only when something would be lost | ✅ | ✅ | ✅ | ✅ |

Where each puts the two controls is the platform's own answer, and each is where that platform
already puts an action on the message rather than a field you address it with: in the composer's
action bar on macOS, iOS and Linux (behind More on iPhone and iPad), in the app bar's overflow
menu on Android, and in the action row above the editor on Windows ([`signatures.md`](signatures.md)
settled the same question). Behind a menu is a fair place for both: autosave and leaving already
keep the draft, so saving by hand is the exception, and Discard is the one irreversible control.

No platform keeps a Cancel beside Discard: a second way out that kept the draft would be a
second name for leaving.

## Known gaps

- **Closing the app does not leave its composers.** On Windows and Linux, closing the mailbox
  ends the app, and neither the composer in its pane nor a composer window closed with it is left
  first, so what was typed since the last save is lost, and a composer never saved leaves nothing
  in Drafts. Closing a composer window on its own does leave it. Leaving them there would mean
  holding the exit until each save is recorded, and a save is dispatched as a task the host
  cannot wait on: once the composition is forgotten its status reads `Idle`. Not checked on
  macOS.
- **A composer nobody pauses in is never saved.** The trigger is idleness, so a user typing
  without a break for ten minutes has nothing on the server until they stop. A second trigger on
  elapsed time would close it, at the cost of uploading a draft mid-sentence.
- **Each save carries the whole draft, attachments included.** There is no protocol for amending
  a stored draft in place, so a message with a large file re-uploads it every time it is saved.
  The idle trigger and the unchanged check are what keep that from happening while someone
  types; a user who pauses repeatedly on a draft carrying 20 MB still pays it each time.
- **A queued save is invisible until it drains.** The Drafts folder lists what the server holds,
  and the Outbox shows sends only ([`sending.md`](sending.md)), so a draft saved with no network
  is in neither list until the network returns. It is not lost, and the composer's hint says so,
  but a user who closes the composer has nowhere to look.
- **A draft another client wrote loses what the editor's schema has no place for.** Strikethrough,
  subscript and superscript, a block's background or border, line spacing, a table's borders,
  widths and merged cells, a size given relative to its surroundings (`em`, `%`), and a colour named
  other than CSS 2.1's seventeen. Each is read as the nearest thing the schema has, and the next
  save stores what the composer opened with. A picture linked from the web is not kept, because the
  composer sends pictures only as parts of the message.
- **A draft written from an alias reopens on its account.** This app sends from an account's own
  address only, so a draft another client wrote from an alias goes out from the account if it is
  sent from here.
- **A resumed draft takes no signature.** The picker is not offered, because the body already
  carries whatever signature was on it, and the account's would go under it as a second one.
  Changing it means editing the text.
- **A composer left open through an autosave shows one hint for every save.** The hint does not
  auto-clear, so "Saved to Drafts" stands until the next save changes it. That is the standing
  truth about the draft rather than a notification, and it is why it is drawn quietly.
- **Opening the draft being left can show it as it was before the leaving save.** Leaving reads
  the editor's document before it saves, so a click on that same draft's row in Drafts can resume
  the stored copy ahead of the save, and the composer it opens supersedes a key the save has just
  moved. The window is one read of the editor wide, and only that one row reaches it.
- **A discard racing a save that is mid-round-trip can leave a copy behind.** Withdrawing is
  refused for an op already in flight, and that op then stores the draft under a key minted
  after the removal has run, so the removal cannot have named it. The window is one round trip
  wide and the result is a stray draft rather than a lost one, which is why it is recorded here
  rather than closed by holding the discard until the save lands.
