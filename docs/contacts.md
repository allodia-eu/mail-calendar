# The contacts contract

Contacts are one product across every client. This file is the **contract** they all keep: what the
core decides, what a client decides, and the handful of rules that are not cosmetic: the ones where
getting it wrong produces a screen that looks perfectly plausible and is quietly lying to the user.

Like [`docs/calendar.md`](calendar.md) and [`docs/search.md`](search.md), this is a
**cross-platform** document. Raise a rule on one platform and you raise it everywhere; any shortfall
goes under "Known gaps" rather than staying silent.

---

## 1. The core decides who is one person. The client discloses it.

An address book is not a list of people, it is a list of **cards**, and the same person is
routinely filed in several of them. So the core derives a **unified person** from the cards, and
every client renders people, never cards.

The join is deliberately narrow:

| Joins on | Never joins on |
|---|---|
| a **shared canonical email address** | a name |
| | a phone number |
| | an organisation |

**Names never join, and this is the load-bearing half of the rule.** Two different people commonly
share a name (every company has two of some name), and a merge is *destructive to the user's
understanding*: they filed two colleagues and now see one, with one set of details silently winning.
A missed merge is a cosmetic annoyance; a wrong merge hides a person. The asymmetry is why the join
is conservative rather than clever, and why no client may add matching of its own on top.

### Nothing is merged without saying so

A merged row **must** disclose that it is a merge, and the client must be able to answer "why?".
This is the counterpart of the calendar's "nothing is hidden without saying so":

- The list row shows **"In N accounts"** whenever the person came from more than one account.
- The detail view names them, under **"Also in"**, and tags each individual value (this address is
  in your work account, that one in both).

**Count accounts, not source cards.** A person filed in two address books of *one* account has two
source cards and one account; a row reading "In 2 accounts" would be false. The core's
`ContactRow::account_count` already collapses to distinct accounts; a client must not recount.

And **never show "In 1 accounts"**: it is noise on every ordinary contact, and ungrammatical noise.

### A retired person id still resolves

Merging retires ids. The core keeps the retired ones pointing at the surviving person, so a row a
client is still holding after a background sync merged it **still opens**. A client therefore need
not refresh its list before opening a row it already has, and `contact_detail` returning `None`
means the person is genuinely gone, never merely renumbered.

---

## 2. What the core owns, and what a client owns

### The core

- **The join** (§1), and the account count behind it.
- **Ordering.** Alphabetical by display name, case-insensitively, with the id as a tiebreak so the
  order is total: two people with the same name never swap places between rebuilds.
- **The whole list.** Every person, however many: one read of the engine's index
  (`Engine::people`), never a page of it.
- **Matching.** The search query runs in the core over name, email, phone, organisation and title,
  and so does the address book a desktop's pane narrows to ([`contacts-pane.md`](contacts-pane.md)).
  A client passes both down rather than filtering its rows, so every client narrows alike.
- **The section letter** each row files under, and the `#` bucket for anything not starting with a
  letter, so digits and symbols collect in one section rather than each minting their own.
  **An accented letter is a letter.** "Émile" files under **E** and sorts between "Emil" and
  "Emma"; "Ärzte" under **A**, "Øystein" under **O**. Treating only ASCII as alphabetic breaks this
  twice over: those names land in `#`, *and* their code points sort after every ASCII name, so the
  list reads `#` … A … Z … `#` with a second bucket past the end of the alphabet holding every
  Dutch, German, French, Scandinavian and Polish contact. The fold covers Latin; other scripts file
  under `#` rather than being folded to a letter they are not. The **monogram keeps the real
  character**: only the section and the sort key fold.
- **The monogram initials.**

### Where an account's contacts come from

- **A standards account** reads CardDAV from its own `[carddav]` section when it has one, and
  otherwise from its `[caldav]` origin and credentials, letting `.well-known/carddav` find the
  address-book home. Nearly every server that speaks CalDAV for an account speaks CardDAV at the
  same origin with the same login, so the section exists for the server that splits them and for an
  account used for its contacts alone ([`accounts.md`](accounts.md)).
- **Colleagues are a choice of their own.** A Microsoft or Google account binds the organisation's
  directory (Graph `/users`, the Workspace directory) only when it is used for `colleagues`, which
  every account stored before the choice existed is. Its own contacts are the `contacts` choice. A
  personal Microsoft or Google account is never used for colleagues ([`accounts.md`](accounts.md)
  rule 3).
- An account **not used for contacts** binds no contact source at all.
- **A shared store's address books are an account of their own.** A store the server shares with
  the account (a group's, a colleague's), once the user chooses it, lists its books under the
  store's own address with the rights its owner gave, over CardDAV and JMAP
  ([`shared-mailboxes.md`](shared-mailboxes.md)). A book the account may only read is a source
  like a directory: its cards offer no edit and no delete, and it is not offered for a new contact.
- **They are fetched because the app has the account, not because the user opened Contacts**, as
  the calendar is ([`calendar.md`](calendar.md) §5): once every account has connected at launch, in
  a new account's first download, and after an account is signed in again. A sender's face comes
  from a contact card ([`avatars.md`](avatars.md)), so contacts that waited for the tab left the
  mail list without faces.

### A client

- **All localised copy**, as everywhere: the core owns no locale facility. That includes the
  "(no name)" placeholder: a card may legitimately carry an address and no name, and the core emits
  an **empty** `display_name` for it, never a placeholder of its own. A placeholder in the core
  could only ever be English, and a client cannot substitute one it has no way to detect. Empty is
  the signal; the client supplies the string (`contacts_no_name` in the shared catalog).
- **Layout and the section-header treatment**, and an avatar's **shape**: circle, rounded
  square, diameter. What an avatar *contains* is not the client's: the letters, the colour and
  the photo are decided in the core by [`avatars.md`](avatars.md), so the same person cannot be
  `AL` on one screen and `A` on the other, and four clients cannot disagree about whether a
  white letter is legible on a mid-green fill.
- **Whether to offer tap-to-mail / tap-to-dial** on a value.

---

## 3. A write names a card, never a person

Contacts can be **created, edited and deleted**.

Everything else on this screen is about people, and a write is not: the engine joins several
accounts' cards into one person (§1), so saving the values on screen without choosing one of those
cards would file the work account's details in the personal account's address book, and the result
would look perfectly right. So:

- **An edit carries `(person, account, card)`**, from `ContactDetail::editable_cards`. The person
  is there so a row held across a merge still resolves; the account and the card are what the write
  actually goes to.
- **The editor is seeded from that card**, through `contact_card`, never from the merged detail the
  user was just looking at. A merged person's addresses belong to different cards, and offering
  them all for saving into one is the same mistake in another form.
- **The client asks which card when there is more than one**, naming the account. One card opens
  straight into the form.
- **A delete carries the same `(person, account, card)`** and removes that card from its address
  book on the server. A person filed in two accounts keeps the card that was not named; the person
  is gone when its last card is, `contact_detail` then answers `None`, and the client closes the
  detail.

### Both affordances are conditional, and each answers a different question

| Affordance | Shown when | Because |
|---|---|---|
| Create | `contact_targets()` is non-empty | A destination is a **writable** address book. A directory, a suggested-contacts source and a shared book the account may only read are places contacts come *from*; offering one produces a save that fails on the server after the user has typed everything in. |
| Edit | `editable_cards` is non-empty | Same rule, per person, decided by the adapter **connected now**: a card cached from an address book that no longer connects still says its server lets it be edited, and offering that edit produces a save nothing can carry. |
| Delete | `editable_cards` is non-empty | Removing a card needs the same right to write its address book as changing it. |

### A delete asks first, naming the account

A delete cannot be undone and reaches every device that uses the account, so it is never one
press:

1. **Several editable cards: which one** (`contacts_pick_card_delete`), each named by its
   account's address, as an edit asks. One card skips this step.
2. **Always: a confirmation that names the account** (`contacts_delete_confirm_title`,
   `contacts_delete_confirm_message`), whichever way it was reached, because a merged person looks
   like one contact and the user is deleting one account's copy of it. Cancel is the default
   button; the action is `action_delete`.

A person with **no** editable card says so ("This contact can't be edited here"), in as many words,
rather than leaving it to be inferred from an absence or, worse, from a disabled pencil the user
presses twice and then doubts.

### What is editable, and what an edit must not destroy

The editable set is exactly what the detail screen **shows**: given name, surname, organisation,
role, the email addresses and the phone numbers. Nothing is editable that the app will not display
back afterwards.

A card holds far more than that, and an edit must leave all of it alone. Two rules carry that:

- **A patch names only the fields that changed.** Every field a patch names is *replaced*, and a
  replacement built from a form loses whatever the form cannot show: an address's `TYPE=work`, an
  organisation's departments, whether a title was recorded as a `TITLE` or a `ROLE`. A changed field
  is therefore rebuilt **on top of** the property the card already carried, and an unchanged one is
  left out entirely. An edit that changed nothing sends nothing.
- **A structured name (`N`) is written only when there is a surname.** A card may legitimately carry
  a formatted name and no structured one, and the form seeds such a card by putting the whole name
  in the first-name field. Emitting components from that would file "Ada Lovelace" as a first name
  with no surname, in every other client the user owns, on a save that changed nothing.

The **order** of the addresses is the order on the card, because the first one is the person's
primary address: what the avatar and the list row are keyed on (`avatars.md`).

### A card must be findable again

A create is refused unless it names something to file the card under: a name, an organisation, or
an email address. The formatted name is derived from the first of those that is present, so a
company contact reads as its company rather than as a blank row.

### What the status means

`ContactWriteStatus` has the same shape as the calendar's, plus one value, and a delete's four
values say the same of a delete (`Deleting`, `Deleted`, `NotDeleted` "Couldn't delete this
contact", `DeleteUnconfirmed` "Couldn't confirm this was deleted"). A failure is one of three
sentences, and each is true:

- **`NotSaved`: nothing changed on the server** ("Couldn't save this contact",
  `contacts_save_failed`). Nothing was sent (the card's account or address book is not connected,
  or the card has gone), or the server answered and refused it.
- **`Unconfirmed`: it may have landed** ("Couldn't confirm this was saved",
  `contacts_save_unconfirmed`). The request went out and its answer was lost, which the engine
  marks as needing confirmation, or the write landed and the copy read back to confirm it did not
  arrive. The next sync settles which, and the core never sends the write again.
- **`Invalid` is a different sentence**: the core refused the form *before* sending anything, so
  there is something to correct and retrying unchanged would be refused the same way. The client
  states it under the form the user is still looking at, and nowhere else.

The others belong **beside the list**, never inside the detail pane: a create is made with nobody
open, so a line drawn there is one the user who just created a contact cannot read, and a save
that did not happen is the outcome it costs most to lose.

### A refresh someone asked for shows that it is running

`SyncProgressSnapshot::requested_refresh.contacts` is `running` from the moment the contacts'
refresh control calls `MailcalApp::request_refresh(Contacts)` until its pass has ended, the re-dial
of an unreachable account it started included, and a pass that finds nothing or fails ends it too
([`sync-progress.md`](sync-progress.md)). Entering the surface dispatches `Intent::RefreshContacts`
plainly and shows nothing. A control that asks for a contacts refresh draws it as a
spinner with "Syncing" as its accessible name, held while it runs. Only Linux has such a control,
in the contacts header: the other clients refresh contacts on entering the surface and on the app
coming back to the front, which no control on screen asks for, so they draw nothing.

### An address book that is not connected says so

An address book the account is used for can fail while the account connects, or stop answering
after it connected, which two refreshes in a row that reach nothing say and the next refresh that
reaches it takes away ([`accounts.md`](accounts.md) rule 16). Its cards stay listed, and the contacts screen says what
they are: one notice per account ([`notices.md`](notices.md)), `ContactsOutage`, "The address book for {address} isn't connected." with the
reason the account's page gives and "You're seeing what was last synced" beneath it, and the same
action a calendar's has ([`calendar.md`](calendar.md) §4). Its
cards offer no edit and its books are not offered for a new contact (above), because the core
writes only through a connected adapter (`App::connected_contacts`: bound, and its use without a
problem), so nothing on screen promises a save that cannot be made. Offline, an unreachable address book is left to the offline
notice; an account whose sign-in expired has its own.

Neither write is durable offline yet: a failed save stays failed rather than queueing, which is the
same shortfall the calendar writes have.

---

## 4. Autosuggest is a separate feature that happens to share the index

Composer recipient autosuggest draws on the same people index, but it is **not** gated on contacts:
the engine mines recipient history from each account's **Sent** mailbox during the ordinary mail
sync (plus a one-time backfill of already-stored mail). So:

- Autosuggest works on an account with **no address book at all**, which is most accounts.
- A suggestion that came only from sent mail is as valid as one from a saved card. A client may
  mark the two apart; it must **not** hide the history-only ones, which are usually the most useful.
- A blank query returns nothing. A dropdown of everyone the user has ever emailed, the moment the
  To field takes focus, is noise rather than help.

**The token, not the field.** To/Cc/Bcc hold a *list* in one string. Query the whole field and
nothing matches once a first recipient is entered; replace the whole field on selection and every
recipient already typed is silently destroyed. Both are real, both are silent, and every client
must complete only the text after the last comma.

Addresses are inserted **bare**, not as `Name <address>`: the core parses addresses, a display name
adds nothing it uses, and a name containing a comma would split into two invalid recipients, which
the user would not discover until the send failed.

**Finished recipients are drawn as pills; the one being typed stays text.** This is the same split
as the completion rule above, rendered, so what the user sees as one recipient and what the
completion treats as one recipient cannot disagree. It matters because a bare field shows
`a@x.com, b@y.com` as a wall of text whose only boundary is a comma the reader has to find, and
offers nothing to tap to remove a wrong address. The field's value stays **one comma-separated
string**: pills are a view of it, never a second source of truth, so nothing can be on screen that
would not be sent. Each pill carries a remove control, and the accessible label names the recipient
rather than repeating a bare "Remove".

**A comma, Return or leaving the field finishes the address being typed.** A phone's email keyboard
has no comma on its first page, so a field that waits for one leaves an address the user has
plainly finished as loose text. Return with an address in progress turns it into a pill and keeps
the caret in the field for the next one; in an empty field Return does what the platform does with
it. Leaving the field finishes it as a comma would. Two things this binds:

- **Leaving means focus landing outside the field.** Picking a suggestion is not leaving it: a
  client whose list takes focus when it is clicked finishes nothing on the way there, or `ad`
  becomes a pill beside the `ada@example.org` the user chose. Nor is moving to a pill's remove
  control, by click or by Shift+Tab: finished there, the pills are rebuilt under it. Nor is another
  app taking the focus: the user comes back to the address as they left it.
- **Each is one step of the field's history** ([`undo.md`](undo.md), rule 9), so the chord after a
  Return or a Tab puts the address back as text.

**Suggestions answer the keyboard.** While the list is open, one row may be **highlighted**: the
row Return adds. The core says which row the list starts on (`RecipientSuggestions.highlighted`,
from `starting_highlight`): the top suggestion, since the engine ranks the list and the first row is
usually the person meant, so `ad` and Return adds `ada@example.org`. When the token is already a
whole address, only a row holding that address starts highlighted, and otherwise none does: a new
`jan@example.co` beside a known `jan@example.com` is never swapped for the known one. Seven things
this binds:

- **Down and Up move the highlight; the caret stays in the field.** Down from no highlight goes to
  the first row; Up from the first row clears it, back to the token as typed. The list takes no
  focus (below), so the keys are the field's to forward.
- **The pointer moves the same highlight.** Hovering a row highlights it, so the keyboard and the
  mouse never point at two rows.
- **Return adds the highlighted row**, exactly as a click on it does: a pill, the token gone, the
  caret in the field for the next recipient. With nothing highlighted, Return finishes the token
  as typed (the rule above).
- **Return decides on the list for the text as typed.** A Return pressed while the list on
  screen still answers an earlier token (the lookup for the current one has not come back) waits
  for that answer and then decides; a further keystroke cancels it. Otherwise a fast
  `jan@example.co` and Return adds the stale list's `jan@example.com`.
- **Escape closes the list**, and Return then finishes the token as typed: the way out when the
  highlighted row is not the person meant.
- **Tab and leaving the field ignore the highlight**: they finish the token as typed, as they do
  with no list. Only Return and a click pick a suggestion, so nothing is picked by moving on.
- **A Return that confirms an input method's composition stays the input method's.** A screen
  reader hears the highlighted row as it moves.

An event's invitee field is not a recipient field in this sense: Return adds the invitee there, and
Save takes an address still being typed, refusing it there if it cannot be invited.

**A pre-filled field has nothing in progress.** The rule above (the trailing token is what is being
typed) is an inference about the *user*, and it is wrong for a field the composer was **opened**
with: a reply's derived recipients, an assistant's draft, a `mailto:` link. Every address a caller
supplies is finished, so the field is normalised to that at the moment it is seeded, and each one
renders as its own pill. Left raw, a reply-all's `To` drew one pill beside a loose address and a
single-recipient `Cc` drew no pill at all: the fields looked like they had dropped the people they
were in fact holding, and the composer's first autosuggest query went out against half of someone's
address. Two things this binds: normalise the **seed**, not the field a frame later (a rewrite after
opening reads as an edit, and the "Discard draft?" prompt would then fire on every untouched reply),
and compare against the **normalised** opening value wherever a client asks whether anything was
typed.

**The field asks for the email keyboard.** To, Cc, Bcc and an event's invitee field each tell the
platform they hold an address: on a touch keyboard that is the layout with `@` on its first page,
and none of them capitalises, corrects or spell-checks what is typed, which would turn `ada@` into
`Ada@`. A name typed to search for someone still types on that layout. (SwiftUI:
`keyboardType(.emailAddress)`. Compose: `KeyboardType.Email`. WinUI: `InputScope` set to
`EmailSmtpAddress`. GTK: `InputPurpose::Email`.)

**The caret goes to the end after any programmatic change.** Accepting a suggestion rewrites the
text; a field that keeps its old offset leaves the caret mid-address, and the next keystroke lands
inside the address just inserted. (With pills this is mostly automatic: the accepted address
becomes a pill and the input empties, but the rule is stated because a client that renders the
field differently still owes it.)

**The list floats over what follows; it never displaces it.** A popup, an overlay, a popover:
whatever the toolkit calls the thing that takes **no layout space**. Inline, the list is a sibling
of the input: it appears and disappears on every keystroke and takes a field's worth of height with
it, so Cc, Bcc, Subject, the editor and Send all jump down and back while the user is still typing
the first recipient. On a phone it reaches further than it looks: the composer's header is
*measured* and its height becomes the editor's top inset, so the message body moves too. Six
things this binds:

- The surface is **opaque and shadowed**. It now covers live content, and a translucent fill
  renders two texts on top of each other.
- It **does not take focus**, or the keyboard closes and the keystrokes it is completing stop
  arriving. (WinUI: a non-focusable `Popup`. GTK: `autohide(false)`. Compose:
  `PopupProperties(focusable = false)`. SwiftUI: a plain button takes no responder.)
- Only the **focused** field's list is on screen. Moving from To to Cc must close To's: harmless
  while it sat in the layout, and covering live content the moment it floats.
- It clears the **editor**, which is a web view on every platform. This is the half that does not
  come free: a hosted web view is a real platform view, and a toolkit will happily composite it
  above the toolkit's own drawing however the list is z-ordered. On Apple neither `zIndex` nor an
  overlay on the enclosing scroll view was enough: the list came out sliced off at the editor's
  top edge, over the fields and under the message, and on a Mac the layer had to move to the
  composer's outermost view. On iPhone and iPad the header is hosted inside the editor's scroll
  view, above the page, and the layer is drawn there. A field's list reaches every layer above
  it, past a hosting controller too, so exactly **one** layer may draw it: a second draws the list
  twice. Assert it against a list long enough to reach the editor: one short enough to stop above
  it passes while the bug is still there.
- On a phone or tablet it stays **clear of the on-screen keyboard**, and spans the window's width.
  A popup is a window of its own, which the keyboard does not resize, so nothing keeps it off the
  keyboard but the client: the list takes the room between the field and the keyboard and scrolls
  past it, and where that room holds fewer than about three suggestions and the room above is
  larger, it opens **above** the field. The event editor's invitee field is that case, scrolled to
  rest on the keyboard. Full width, as the platform's own address pickers are: a phone's field is
  narrower than most addresses.
- On a desktop the **whole list is on screen**, never under the window's own bars. WinUI and GTK
  get that from the window system, because their popup is a window of its own. A Mac's list is
  drawn inside the window, and a sheet draws its bar of Cancel and Save over whatever reaches
  under it, so the Mac takes the phone's rule with that bar where the keyboard was, at the input's
  own width. The event editor's invitee field is that case again: it is the sheet's last field, so
  its list opens above it.

**The caret opens where the work starts.** The core decides it, once, from To alone
(`ComposeOpening.opens_in_body`, exposed as `opensInBody` / `OpensInBody`): a composer whose To
holds a recipient (a reply, a reply-all, a mail link, an assistant's draft) opens with the caret in
the **body** and raises the keyboard there; one whose To is empty (a new message, a forward) opens
with it in **To**. The mode does not matter: a reply that came out with no recipient opens in To.
The recipient is required and the note is not, and on a phone reaching To from the body is a tap
back up. A blank entry, or only commas, is not a recipient. Exactly one of the two is focused, and
a client reads the one flag rather than deriving two that can disagree. Four traps, all silent: the
focus must be taken **after** the editor's seed snapshot, or moving the caret reads as the user
having typed and the composer opens dirty; a toolkit that has not finished presenting or mapping
the field **drops** the request without complaining, leaving a field that looks ready and a
keyboard that never came; and a caret placed inside the editor's page takes no keys until the web
view itself holds the toolkit's focus, so typing goes to whatever does; and the editor's seeds only
place the caret, never focus the page (`focusComposerBody` alone does), since WebKit on macOS hands
the web view the window's focus when the page focuses itself, taking it from To.

---

## 5. Privacy

Contacts are the most identifying data the app holds. Two rules, both inherited rather than new:

- **Never log content.** The diagnostic log carries counts, ids and durations, never a name,
  address, phone number or organisation ([`docs/logging.md`](logging.md)). Address-book *ids* are
  not content and may be logged; the cards in them may not.
- **Nothing new is sent anywhere.** Contacts sync to and from the user's own configured accounts and
  nowhere else. Nothing about them enters the analytics payload, which is a closed enum of labels
  and structurally cannot carry them ([`docs/analytics.md`](analytics.md)).

The stored-data categories are declared in [`docs/privacy-policy.md`](privacy-policy.md), which this
change updates in every catalog locale.

---

## 6. Per-platform matrix

| Capability | Shared core | macOS | iOS/iPadOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| Contacts list: unified people, A–Z, section headers | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Cross-account dedup + the "In N accounts" disclosure | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Contact detail: emails / phones / org / title, with per-value provenance | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Contacts search (matched in the core) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Every contact listed, however many | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| The address book pane on a desktop ([`contacts-pane.md`](contacts-pane.md)) | ✅ | ✅ | — | ✅ | — | ✅ |
| The address books from the list's title on a phone ([`contacts-pane.md`](contacts-pane.md), rule 11) | ✅ | — | ✅ | — | ✅ | — |
| Create a contact, into a chosen writable address book | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Edit one **source card** of a person, chosen when there are several | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Both write affordances hidden where no write could land | — | ✅ | ✅ | ✅ | ✅ | ✅ |
| An address book that is not connected says so, and its cards offer no edit | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| An address book that stops answering after it connected says so after two refreshes, and clears on the next that reaches it | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| A save that did not happen says so; one that may have says it is unconfirmed | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| A refresh someone asked for shows that it is running, on the control that asks for it | ✅ | — | — | — | — | ✅ |
| Delete one **source card**, chosen when there are several, after a confirmation naming its account | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| A shared store's address books, under the store's own account and with its rights (CardDAV, JMAP) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Composer recipient autosuggest (contacts **+** sent-mail history) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Composer recipients as **pills**, with per-recipient removal | — | ✅ | ✅ | ✅ | ✅ | ✅ |
| A comma, **Return** or **leaving the field** finishes an address | — | ✅ | ✅ | ✅ | ✅ | ✅ |
| Suggestions answer the **keyboard**: the top one starts highlighted, Up and Down move it, Return adds it, Escape closes the list | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Suggestions **float**: the form below them does not move | — | ✅ | ✅ | ✅ | ✅ | ✅ |
| Suggestions stay **clear of the on-screen keyboard**, full width | — | — | ✅ | — | ✅ | — |
| On a desktop, suggestions stay **on screen**, never under the window's own bars | — | ✅ | — | ✅ | — | ✅ |
| Address fields ask for the **email keyboard**, uncorrected | — | ✅ | ✅ | ✅ | ✅ | ✅ |
| The caret opens in **To**, or in the body when To holds a recipient | — | ✅ | ✅ | ✅ | ✅ | ✅ |
| CardDAV contact sources (one adapter per address book) | ✅ | — | — | — | — | ✅ |
| JMAP contact sources (account-global adapter) | ✅ | — | — | — | — | — |
| Google People contact sources (one adapter per source: connections, Other Contacts, directory) | ✅ | — | — | — | — | — |
| Microsoft Graph contact sources (one adapter per source: each personal contacts folder, directory) | ✅ | — | — | — | — | ✅ |

---

## 7. Known gaps

- **Linux's merge disclosure is proven against the harness, not against real accounts.** The rest
  of its matrix row was driven on the developer's **own accounts on 2026-08-19**, but "In N
  accounts" needs one person filed in two *different* accounts, which that data did not contain.
  The harness does: its `shared-*.vcf` cards file one person in alice's book and bob's, and
  `stalwart-multi` connects both at once, so
  [`test-linux-ui.sh`](../scripts/dev/test-linux-ui.sh) now ends by reading that row and its
  disclosure off the screen. The detail's **"Also in"** stays on its widget test: a contacts row
  exposes no AT-SPI action, so nothing can open a person from the driver.
- **Contact photos are fetched.** The engine's photo cache is wired up and a person's face
  reaches the mail row, the reading header **and** the contacts row, from one resolution shared
  across all three ([`avatars.md`](avatars.md)), so the same person cannot show a photo on one
  screen and a monogram on another. The client matrix lives in `avatars.md`.
- **The floating list and the opening caret are unverified on Linux.** Both rules were driven
  against the harness on **2026-08-23**: macOS, iPhone and iPad (the caret opens in To, a reply
  opens in the body, the list covers the editor's web view without moving anything under it, the
  signature editor still opens focused) and an **Android emulator** (caret in To with the keyboard
  up, the list hanging under the input over the Subject field, accepting a suggestion, and the
  event editor's title). **Windows** followed on **2026-08-24**, held by
  `Mailcal.UiTests/Suites/ComposerFocusTests.cs`: five cases, each watched failing against the rule broken.
  Linux's half is host code this repo cannot build on a Mac: an AT-SPI run is owed, with a list
  long enough to reach the editor, per the rule above.

  **A dataset can be too small to test this, and it fails green.** The Windows suite runs against
  the harness rather than the showcase for one reason: the showcase people index holds two
  addresses, and a two-item list is shorter than the gap below every recipient field: at its
  closest, from the lowest field, it stops 12px above the editor. It clears the web view entirely,
  so a showcase run would have reported the one rule it cannot see as holding. The suite therefore
  asserts the match count before the geometry, so a thinned fixture and a broken rule cannot report
  the same way.

  **Where the list lands needs its own assertion, and on Android it needs a device.** The
  screen-level test ("nothing below the list moved") passes just as well when the list is drawn on
  *top* of the input it is completing, which is what Compose's `Alignment.TopStart` did: a popup
  aligns inside its parent's bounds, not where it is written. Compose's test framework cannot see
  the difference either, because a popup owns its own root and reports its bounds as (0, 0). So the
  Android half asserts the position *decision* (`RecipientPopupPositionTest`) and the rendering was
  confirmed on an emulator.
- **The write paths were driven on Linux, Android and Windows against the harness on 2026-09-02**,
  over JMAP: create and edit, each read back off the server. The **Apple** half is written to the
  same contract and is unverified against a running client. What is gated on every platform is the
  pure layer (which card an edit names, what a form is refused for, which fields a patch carries),
  which is where the silent failures are.

  A delete was driven the same way on Android (a Galaxy Note 20, 2026-12-08): a card created at
  `@test.local`, Cancel leaving it on the server, Delete taking it off and closing the detail. The
  Linux and Windows UI suites repeat that round trip on every run, and remove the card in their
  cleanup when a run stops half-way.

  The Windows run also proved the half a unit test cannot reach: that an edit carries only the
  fields it changed. Editing the seeded Iris Jansen's organisation alone left her photo
  byte-identical, her address's `work` context and her number's `mobile` feature intact, and her
  card's own property keys in place, which is a patch built **on top of** what the card held rather
  than a replacement assembled from the form.

- **The contact write status is not gated on Windows**, and the reason generalises. The line is
  collapsed until a write settles, and a collapsed element is absent from the automation tree, so
  there is nothing for [`ContactEditorTests.cs`](../clients/windows/Mailcal.UiTests/Suites/ContactEditorTests.cs)
  to assert on without performing a write it cannot undo. Its placement (§3) was verified by hand.
  Gating it wants a `MAILCAL_*` hook that stages a `ContactWriteStatus` in the **core**, the way
  `MAILCAL_FAKE_REPLY_DELIVERY` stages a calendar server's verdict.

  **Read a JMAP write back over JMAP.** Stalwart renders the same stored card for both protocols
  and the two disagree after a `ContactCard/set`: over CardDAV the card comes back holding `FN` and
  a `JSPROP` line, with `ORG`, `TITLE` and `EMAIL` gone, while `ContactCard/get` shows it intact.
  Verifying through the wrong door therefore reads as exactly the data loss a contacts edit is
  most likely to cause (`.agents/skills/mail-harness`).
- **`Invalid` is never seen, and is currently unreachable rather than handled.** Every client
  validates the form itself (the same rules `ContactEdit::validate` holds) and closes the editor
  before dispatching, so the core's own refusal has no form left to be stated under. That the two
  agree is an invariant kept in four languages with nothing testing it, and a `ContactId` the core
  cannot parse bypasses the client check entirely. What it wants is the editor staying open until
  the core has accepted the write, which is a change to how all four present the editor.
- **A JMAP account writes into one address book.** The adapter is account-global and its bound book
  decides where a write lands, so the connect binds it to the account's default writable book (else
  the first) and offers that one destination. CardDAV, whose adapters are already one per book,
  offers each of them. A JMAP account with several books can therefore read them all and write to
  one.
- **Postal addresses, notes, anniversaries and photos are not editable**, and are carried through an
  edit untouched (§3). Adding them means a wider form on four platforms and, for addresses, a
  structured one; the field set stops where the detail screen does deliberately.
- **A contact's kind is always `individual` on create.** A company contact is filed as an
  individual carrying an organisation, which is what its `FN` reads as. Offering the kind is a
  picker nobody has asked for yet; the engine models every kind and preserves the one a card
  already has.
- **A Microsoft account's contact folders are listed once, at connect.** One adapter is bound per
  folder, and the folder list is what decides which exist, so a folder created in Outlook after
  the account connected appears in the address-book list on the next sync but has its cards read
  only from the next connect on.
- **A personal Microsoft account's directory costs one refused call per sync pass**, for the
  reason the Google entry below gives: a consumer account has no directory, Graph refuses the
  read, and nothing in the address says in advance which kind of account it is.
- **Organisational contacts are the one Graph source the app does not bind.** `provider-graph`
  can read them, but only through `OrgContact.Read.All`, which sign-in does not request
  ([`provider-oauth.md`](provider-oauth.md) rule 10), so binding them would spend a refused call
  per pass on every account.
- **A Google account's two Workspace-only sources cost one refused call per sync pass.** Other
  Contacts and the directory do not exist for an account with no Workspace domain behind it, and
  People answers `403` for both; the engine turns that into an unavailable source rather than an
  error, so a personal Gmail account reads its own connections and reports the other two empty.
  Deliberately not pre-empted: nothing in an address tells us whether it is a Workspace account,
  so the alternative is guessing, and a wrong guess hides a corporate directory rather than
  costing a request.
- **Contact groups are the one People source the app does not bind.** `provider-google` can read
  them, but the view-model filters group cards out of the people list (below), so binding them
  would spend a sync pass per account producing rows nothing draws. Binding it is one entry in
  `BOUND_SOURCES` once groups are shown.
- **A JMAP account signed in with OAuth now asks for contacts too.** `WANTED_CAPABILITIES` used to
  omit the `contacts` scope, so the token was never granted it and the card sync was refused: a
  logged, tolerated skip, but one that left Fastmail-over-OAuth showing an empty Contacts list
  while the *same* account added with an app password showed a full one. It is now requested,
  which closes that asymmetry. A server advertising no `contacts` scope is unaffected: the
  selection only ever asks for what the metadata offers. Already-connected JMAP accounts keep
  working on their existing grant and pick the scope up on their next reconnect.
- **Contacts opened in the first second of a cold launch shows an empty list, and does not retry.**
  Account connect, and with it the binding of each account's contact sources, completes
  *asynchronously* after the core is built, so a `RefreshContacts` dispatched before it lands logs
  `contacts[aN]: skipped; no contact sources bound` and rebuilds zero rows. Nothing re-runs it, so
  the screen reads "No contacts yet" until the user leaves the surface and returns. This is not
  per-client: every client dispatches the refresh on entering the surface, and the fix belongs in
  the core, which should rebuild when a contacts provider binds rather than only when a host asks.
  Deliberately **not** worked around with a per-client heuristic: a retry invented in one client is
  exactly the divergence this document exists to prevent.
- **Android opens a contact's detail on the UI thread.** `contact_detail` and
  `recipient_suggestions` are network-free but not free: each blocks on the core's runtime and
  lands on the store's connection thread, so a call made while a sync holds that connection waits
  for it. The Apple and Windows clients await both off the UI thread; Android reads the detail
  inline in the tap handler, so opening a person during a large sync can stutter. Autosuggest is
  already off the UI thread everywhere.
- **Contact groups are not shown.** The engine derives a person from every card kind, including
  `KIND:GROUP`; the view-model filters those out, because a group has no address and would render
  as a row with a blank second line that opens onto nothing. Organisations are **not** filtered: a
  company with an address is a contact. Showing groups properly (as expandable lists of members) is
  a feature, not a filter change.
- **Only Latin names get a section letter.** The A–Z fold covers Latin-1 Supplement and Latin
  Extended-A: the diacritics a European address book holds. A Greek, Cyrillic, Hebrew, Arabic or
  CJK name files under `#`, alongside the digits and symbols. Folding those to a Latin letter would
  be worse than saying nothing; giving each script its own sections (and ordering them) is a
  feature, not a wider table.
