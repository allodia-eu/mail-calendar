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
intents (`Intent::AutomaticReplies`), formats the days and words every kind from the catalog. A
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
   [`mail-rules.md`](mail-rules.md) rule 2), and every Gmail account. A Microsoft account offers none
   yet: its reply needs a permission existing grants lack.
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
   drawn meanwhile; a read that fails keeps the reply last read for the notice. **A permission only
   a sign-in can give**: a read refused for want of one (`NotPermitted`) on an account that signs in
   through its provider offers **Sign in again** (`remedy`), the account page's own sign-in.

## The form

5. **The form is held in the core.** A client sends each change as it is made
   (`AutomaticReplyChange`) and draws the record again on `Surface::AutomaticReplies`; it keeps no
   copy of the reply. Its fields, in this order: the switch (**Send automatic replies**), **First
   day**, **Last day**, **Subject**, **Message**, **Reply to**. While the reply as the server holds
   it is being sent, the form says so (`sending_now`).
6. **It offers what the account holds, and nothing else**, from the account's `VacationVocabulary`:
   the days where the account keeps a window (`dates`: either day, or both or neither), the subject
   where it keeps one, and the audiences it holds, **Everyone** first (Gmail adds Contacts; a
   Workspace account the organisation ones). A field the account cannot hold is absent from the
   record, so the client draws nothing for it; the audience picker is absent where it offers one
   choice. A subject read from elsewhere is shown even where the account cannot keep one, so it is
   never written over unseen.
7. **Whole days in the person's zone.** A first day starts at its local midnight in the display
   zone, and a last day ends at the local midnight after it, whatever length the day has (23 or 25
   hours at a clock change). No first day runs the reply from the moment it is on; no last day runs
   it until it is switched off. Days are `YYYY-MM-DD`; the core converts them, never a client. A
   window set elsewhere with times shows each end's day and its `time` (`HH:MM`), and keeps those
   instants until the person changes that day: the day already shown sent back changes nothing, a
   day changed is a whole day. An end at midnight shows the day before it as the last day.
8. **The message is plain text.** A reply held as HTML only (Gmail's own editor writes one) is shown
   as text, rendered by the engine (`engine_api::html_to_text`). Untouched, its HTML is written back
   as read; changed, the reply is sent as plain text and its HTML dropped. The form says so before
   the person types (`formatting`: `KeptUntilEdited`) and after (`PlainText`). Whether the text
   changed is decided from the text as it stands, line breaks of every kind counted as one, so the
   text shown sent back changes nothing, nor does a paste that empties the field on its way back to
   it. The form keeps the text exactly as the field sent it.
9. **A part not changed is written back exactly as it was read**: opening the page and saving
   changes nothing, and what the app does not model (a second reply for outside senders) is kept.
10. **What is refused is decided once**, by the function the write calls too: a last day before the
    first (`EndsBeforeStart`); one day without the other on an account that keeps both or neither
    (`NeedsBothDays`); a part the account cannot hold, as the engine's `lost_parts` says
    (`NotHeld`); a reply with nothing to say, on or off (`NoMessage`), which a Sieve server refuses
    to keep. The refusal is said once the form was changed. **Save** is offered once something changed and nothing is refused; **Discard**
    puts the form back to the reply as read and is offered once something changed.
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
      before another write, and the form shows it as read.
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
    (rule 4). A first or last day is a whole day in zones whose clocks change at midnight too: the
    day starts where its clock does.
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
| Settings → Automatic replies, after Rules: the accounts, the selected account's reply, Loading, not offered, failed with Try again (rules 1 to 4) | ✅ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| The form: fields by the vocabulary, whole days, plain text, refusals, Save and Discard (rules 5 to 11) | ✅ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| Outcomes worded on the page (rule 13) | ✅ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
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
