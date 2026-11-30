# Automatic replies: cross-platform contract

**Scope.** Settings → Automatic replies: the reply an account's server sends for the person while
they are away (an out-of-office reply), read and changed from the app, and the standing notice that
says one is being sent. What the page shows, what the form offers and refuses, what a change writes
and comes to, and when the notice stands. The page never says "Out of office": the app is for
personal accounts too.

**Principle.** The reply is the server's, and the page is the core's. The engine reads and writes
each transport's reply (`engine_core::vacation`, the provider's `Vacation`); the core decides the
page, the form, every control on them and the notice from what the engine answers
(`MailcalApp::automatic_replies_page`, `NoticesSnapshot`); a client draws those records, sends the
intents (`Intent::AutomaticReplies`), hosts the message's editor, formats the days and times and
words every kind from the catalog. A
reply is never stored on the device: the page and the notice are drawn from what the server last
answered, kept in memory.

## Which accounts have an automatic reply

1. **Every account used for mail is on the page**, in the account order, each with whether it offers
   an automatic reply (offered, not offered, not connected, not asked yet). The category is present
   whatever the accounts: an account that offers none says so and the page offers nothing for it;
   with no account used for mail, the page says that (`NoAccounts`). An account not dialled yet shows
   **Loading**; one dialled without a mailbox is not connected. A service that turns out not to be
   there (`item_unavailable`) means the account offers none; a read that got no answer says why
   (`Failed`), and the page's **refresh** tries again.
2. **What offers one**: a JMAP account whose session holds a `VacationResponse`, an IMAP account
   whose server answers ManageSieve (the same endpoint Settings → Rules uses,
   [`mail-rules.md`](mail-rules.md) rule 2), and every Gmail and Microsoft account. A Microsoft account's reply needs
   `MailboxSettings.ReadWrite` ([`provider-oauth.md`](provider-oauth.md) rule 10), which a sign-in
   from before it was asked for lacks: its read is refused and rule 4 offers **Sign in again**. A mailbox shared with a Microsoft account offers none either: Graph refuses a delegated `mailboxSettings` read for another person's mailbox, even with Full Access, and Sign in again could not change that.
3. **The core keeps the selection**, as Settings → Rules does: the first account used for mail at
   once, then the first that offers a reply, else the first. Until the person chooses, the page
   follows that as the answers change, never away from a change not saved or being written; the
   account chosen is kept while it is used for mail. An account removed or no longer used for mail
   gives way to another by the same rule, and what was typed for it goes with it.
4. **Every reply is read again** when its account connects (so at launch), when the app returns to
   the foreground (`app_returned_to_foreground`, which a client calls then) and the last read of
   every reply started five minutes ago or more, when the page opens
   (`automatic_replies_page_opened`), on Refresh, and after every write. The foreground decides
   the notice again even where it reads nothing, since a timer does not count the time a device
   sleeps. An account that stops being used for mail takes what waits for it with it, and a form
   holding a change on it says it was not saved (`AccountGone`). What was read before is
   drawn meanwhile. A read that fails once the account's reply was read keeps the page on the reply
   as last read, with the form as it stands (what was typed kept, the editor not reloaded), and
   says so above it (`read_failed`, worded `automatic_replies_read_again_failed` and the failure's
   words) until a read succeeds; Refresh tries again, and the notice follows the reply last read.
   Only a read that fails with nothing read yet shows `Failed` in place of the form. **A permission only
   a sign-in can give**: a read refused for want of one (`NotPermitted`) on an account that signs in
   through its provider offers **Sign in again** (`remedy`), the account page's own sign-in. A sign-in again that still leaves the read refused (a tenant policy that blocks `mailboxSettings`, or a consent screen on which the permission was left out) gets the same offer again: the core cannot tell those apart from a grant that predates the permission.

## The form

5. **The form is held in the core.** A client sends each change as it is made
   (`AutomaticReplyChange`) and draws the record again on `Surface::AutomaticReplies`; it keeps no
   copy of the reply. Its fields, in this order: the switch (**Send automatic replies**), **Start**,
   **End**, **Subject**, **Message**, **Reply to**. While the reply as the server holds
   it is being sent, the form says so (`sending_now`).
6. **It offers what the account holds, and nothing else**, from the account's `VacationVocabulary`:
   the window where the account keeps one (`window`: either end, or both or neither), the subject
   where it keeps one, and the audiences it holds, **Everyone** first (Gmail adds Contacts; a
   Workspace account the organisation ones). A field the account cannot hold is absent from the
   record, so the client draws nothing for it; the audience picker is absent where it offers one
   choice. A subject read from elsewhere is shown even where the account cannot keep one, so it is
   never written over unseen.
7. **A day and a time in the person's zone**, as Outlook has. Each end of the window is a day
   (`YYYY-MM-DD`) and a time (`HH:MM`, the 24-hour clock; a client formats it as the person's
   clock) on the display zone's wall clock (`AutomaticReplyMoment`); the core converts them, never
   a client. The start is the moment the reply starts being sent and the end the moment it stops
   (the engine's window: on from the start, off at the end). No start runs the reply from the
   moment it is on; no end runs it until it is switched off. A time not yet set is `00:00`;
   changing a day keeps its time, and changing a time keeps its day (`SetDate`, `SetTime`). A time
   the clock skips that day is the moment after the gap (02:30 on a spring-forward night is
   03:30), and a time it shows twice is the first of the two, as the calendar resolves a wall
   clock; midnight on a day whose clock moves on at midnight is where that day starts. A time is
   shown only beside a day, and one set with no day is not kept. An end read from elsewhere shows its day and time to the minute and
   keeps its instant, seconds included, until that end is changed: the day or time already shown
   sent back changes nothing.
8. **The message is written in the app's composer**, hosted as the Settings signature editor hosts
   it: the same bundle, under the same WebView gates ([`composer-security.md`](composer-security.md)),
   its chrome labelled through `setComposerLabels`, the page's scheme through `setComposerScheme`,
   and `automatic_replies_message_placeholder` as the editor's placeholder. The form's `message`
   says what the editor opens with: `Html` through `setSignatureBody`, or, for a reply read as text
   only, `Text` through an empty `setSignatureBody` and then `setPlainText`; a reply with no words
   comes as an empty `Html`, so the editor opens empty and shows its placeholder. The editor loads
   it when it is created and again whenever `seed` differs from the seed it last loaded; the core changes
   `seed` only when it puts another message in the form than the editor sent (another account,
   Discard, the reply read again with other words), never as the person types. After loading, the
   client notes `composerRevision()`; once it moves, it sends `signatureBody()`'s `body_html` as
   `SetMessage`, with the seed it loaded. The core ignores a message sent on any other seed, so
   words still on their way from an editor that has since been given another message (after
   Discard, another account's, a re-read with other words) never land in the form. A client that
   shows the message in a row and opens the editor from it (Android, macOS and iOS/iPadOS) draws
   `preview`, the text of
   what the editor opens with, which follows every `SetMessage`; no client reads the HTML itself.
   Such an editor sends as the person writes, so the form holds what is written: Android sends once
   the typing pauses, macOS and iOS/iPadOS each time the editor's change count moves. Closing it
   keeps what was written (Android's back arrow or the system's Back; Done in Apple's sheet, which
   waits for the last read), and the form's Discard undoes it. On Android it outlives a form absent
   for a moment and closes when another account is chosen; Apple's sheet covers the account picker.
   Windows draws the editor on the page and sends what was typed before Save, Discard, Refresh,
   another account, leaving the page or closing Settings, so none of them leaves it behind.
   **No pictures**: the app puts none in an automatic reply. The core makes every message inert and takes
   its media out (`engine_api::sanitize_inert_without_media`: pictures, video, sound, image maps
   and every CSS that loads something) on the HTML it gives the editor and on what the editor sends
   back (Gate 10), and the host calls `setComposerPicturesAllowed(false)` after loading the bundle,
   so a pasted picture is dropped and the bundle's picture seams do nothing, and offers no file
   picker for one. **What is written**: a reply not edited is written back exactly as read, its
   HTML or text and both where it held both, pictures it holds from elsewhere included; the HTML
   the editor was given, sent back, is as read. An edited one is the editor's HTML, without media:
   with its text beside it, rendered by the engine (`engine_api::html_to_text`), where the account
   keeps both (`ReplyBodies::TextAndHtml`), and alone where it keeps one body (`ReplyBodies::One`).
9. **A part not changed is written back exactly as it was read**: opening the page and saving
   changes nothing, and what the app does not model (a second reply for outside senders) is kept.
10. **What is refused is decided once**, by the function the write calls too: an end not after the
    start (`EndNotAfterStart`); one end without the other on an account that keeps both or neither
    (`NeedsBothEnds`); a part the account cannot hold, as the engine's `lost_parts` says
    (`NotHeld`); a reply with nothing to say, on or off (`NoMessage`), which a Sieve server refuses
    to keep. Whether a reply says something is judged by the text of its HTML, else its text
    (`says_something`): an editor's empty paragraph is no message. The refusal is said once the form was changed. **Save** is offered once something changed and nothing is refused; **Discard**
    puts the form back to the reply as last read and is offered once something changed. A field
    brought back to what was read (a letter typed and deleted, a day cleared where none was read,
    a day moved away and back) is as read again, so a form that comes to no change holds none and
    follows the next read (rule 3).
11. **One piece of work at a time, and what is held is refused.** The fields are held while a change
    to the shown reply is written or waits; Save, Discard and Refresh also while the shown reply is
    read or waits to be (Refresh runs); the account picker while a change is written and while the
    form holds one not saved. The control that started a change runs (`docs/waiting.md` rule 2), and
    an intent a held control would send does nothing. A held control is drawn held only once the
    work has run longer than `held_look_after_ms()` ([`waiting.md`](waiting.md) rule 8).

## Writing

12. **Every write is guarded by the reply as read** (`VacationPrecondition::IfUnchanged`): Save writes
    the form's reply on the reply the form works on, even where the page has read it again since,
    so a change made elsewhere meanwhile is answered as one rather than written over; Turn off
    writes the reply as last read, switched off. Nothing goes through the outbox.
13. **What a change comes to** is said once, on its own account's page (`account_id`), or on any
    once that account is gone, until the next one is known. An outcome that confirms (written, the account's rules untouched) is `transient`, a toast or snackbar that
    takes no room; every other stays in its place:
    - **Saved**: written and read again; the form shows the reply as read.
    - **Saved, and the account's rules switched off**: where the server runs the reply as a Sieve
      script of its own, turning it on can stop the account's own rules (`SwitchedOff`), they stay
      off when it goes off again (`StillOff`), or the server cannot say (`Unknown`). Said only: the
      app never switches the rules on or off.
    - **Changed elsewhere**: nothing was written; the reply was read again. The form keeps what was
      typed on the reply read since, what was not typed follows it, and the next Save replaces it.
    - **May have been saved**: the request went out and no answer came; the reply is read again
      before another write. Where the read shows the change landed the form shows it as read;
      where it does not, the form keeps what was typed on it, and the next Save writes it.
    - **Refused**, with why: nothing was written, and the form keeps what was typed.
    - **Account gone**: the account was removed or is no longer used for mail.

## The notice

14. **While an account's reply is being sent, a notice says so**: on, and inside its window as the
    engine's `replies_at` answers it. One per account (`AutomaticRepliesOn`), Informational, on
    Mail, with its account (so its sidebar row carries the mark), and **Turn off**
    (`TurnOffAutomaticReplies`), which a client sends as `AutomaticRepliesIntent::TurnOff` naming the
    notice's account. The notice runs from the moment Turn off is asked until it ends, behind a Save
    of the same reply where one waits. A Turn off that leaves the reply being sent is said on the
    notice (`remedy_failed`, [`notices.md`](notices.md) rule 10) until the reply changes or Turn off
    is asked again.
15. **It is decided again at the window's edges**, by a timer the core asks for to the next moment
    a reply that is on starts or stops being sent, never by polling; one timer per moment, asked for
    again only where the device slept past what it counted; and at every read and every foreground
    (rule 4).
16. **It can be closed** ([`notices.md`](notices.md) rule 9 names the exception): the reply is the
    person's own choice, not a fault. Closed, it stays closed until that reply changes (another
    window, other words, another audience) or is seen switched off, across launches: the core keeps,
    in the preferences file, the account's id and a fingerprint of the reply (`dismissed_automatic_replies`,
    a 64-bit hash of its window, audience, subjects and bodies), never its words. A reply that
    changes is a new notice, announced as one.
17. **A reply's subject and text are mail content**: never in a log line, and nor is an account's
    id, which holds its address ([`logging.md`](logging.md)).

## Per-platform matrix

Legend: ✅ shipped · 🚧 in progress · ⬜ not shipping, tracked by an issue.

| Capability | Shared core | macOS | iOS/iPadOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| Settings → Automatic replies, after Rules: the accounts, the selected account's reply, Loading, not offered, failed with Try again (rules 1 to 4) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| The form: fields by the vocabulary, a day and a time per end, the message in the composer, refusals, Save and Discard (rules 5 to 11) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Outcomes worded on the page (rule 13) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| The notice with Turn off, closed until the reply changes (rules 14 to 16) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |

The notice is drawn by every client's notice components ([`notices.md`](notices.md)); each maps
Turn off onto the intent above.

## Enforcement

This contract is binding via [`../AGENTS.md`](../AGENTS.md). A change to what the page shows, what
the form offers or refuses, what a change writes or when the notice stands updates this document
(the rule and the matrix), every platform that draws the page, and
[`capabilities.md`](capabilities.md) where a capability's reach moves. The core's half is held by
`crates/mailcal-app/src/automatic_replies/tests*.rs`, the records by
`crates/mailcal-bindings/src/automatic_replies/tests.rs` and the notice by
`crates/mailcal-bindings/src/notices_replies_tests.rs`; the live half against the harness is
`crates/mailcal-bindings/tests/live/live_automatic_replies.rs`.
