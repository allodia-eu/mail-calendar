# Labels: cross-platform contract

**Scope.** An account's labels: what one is on each provider, how a person sees it (its name and
colour in a light and a dark theme), where the app keeps what the provider cannot, and what removing
one does. Settings → Labels and the rule action that applies one add their rules below.

**Principle.** The word is **Labels** in every provider's account, whatever the provider calls them.
The engine keeps the list and the facts about each account (`LabelSupport`); the **core** decides how
a label looks and which colours a picker offers (`mailcal_viewmodel::labels`, read through
`App::label_looks`); a client draws what it is given and words it from the catalog. A client never
works out a name, a colour or a contrast.

## What a label is

| | JMAP | IMAP | Gmail | Microsoft 365 |
|---|---|---|---|---|
| On a message | a keyword | a keyword | membership of a label | a category |
| The account lists labels | no: the keywords in use | no: the keywords in use | yes | yes (the mailbox's master list) |
| Name | the keyword text, this device may name it | the keyword text, this device may name it | the account's, renamed in place | the account's; a rename tags every item again |
| Colour | this device's | this device's | the account's pair of background and text colour, from a fixed palette | the account's preset |
| Nests | no | no | by `/` in the name | no |

1. **A label is one thing to the person**, called a label everywhere, though a Gmail label is also a
   folder and an Outlook label is a category. Nothing in the copy says keyword, category or tag.
2. **Removing a label never removes mail.** The label comes off every message that carries it; the
   messages stay. A Gmail message filed under the label and nowhere else is then in the account's
   Archive.
3. **Names and colours of IMAP and JMAP labels are kept on this device only.** The account holds a
   keyword and nothing else, so the name and colour are neither sent nor shared, and another device
   chooses its own. They are kept per account and label id (`Preferences::label_attrs_of`) and
   forgotten with the account.
4. **A keyword's name cannot be read back from the keyword**: it is lower case and encoded, so case,
   spaces and accents are lost (another mail client keeps the name in its own settings). A keyword
   label with no name kept on this device is shown by its keyword text, and renaming it on the device
   names it. A name is never decoded.
5. **Shared mailboxes are like own mailboxes.** A mailbox shared with an account has its own labels
   where the provider keeps them per mailbox (each Exchange mailbox has its own category list), and
   it offers them like an own mailbox does.

## How a label looks

6. **One resolver decides it** (`label_looks`): for each label its id (text), its name, whether it has a
   colour of its own, that colour as a picker selects it, and a swatch (fill, text, edge) for a light
   and for a dark theme. The text on a fill clears 4.5:1, in both themes.
7. **Where this device keeps the colour or the name** (`LabelColours::OnDevice`,
   `LabelRename::OnDevice`: IMAP and JMAP), what this device holds wins. With no entry the name is the
   engine's (rule 4) and the colour is one of the ten palette colours (`color::PALETTE`) chosen from
   the label's id alone, so the same label is the same colour on every device.
8. **Elsewhere the account's colour is drawn as it was given**, not snapped to the palette (Gmail's
   background and text pair, Outlook's twenty-five presets). Its dark variant is derived by the core.
   What this device holds for such a label is ignored.
9. **A label with no colour is neutral**: its look has `coloured` false and the grey swatches. A
   client may draw it as plain text instead of a chip.
10. **Labels are sorted by name**, ignoring case, then by id; the name is the one shown. On an account
    whose labels nest the name is whole (`Parent/Child`) and the account's separator is in
    `LabelSupport::nesting`.
11. **The picker offers** the colours the account takes (`label_colours`): its palette, or the ten
    palette colours where this device keeps the colour. No other colour is offered or accepted.
    A swatch is spoken by its place in the palette (`labels_colour_number`, "Colour 3 of 10"),
    never by its hex value: a palette of up to a hundred server colours has no names a person
    would recognise, and the selected swatch says it is selected.
12. **The look is read from the store and the preferences on each call** and needs no connection. It
    suits a page or a picker; a surface drawing labels on every row builds the looks of its accounts
    once per snapshot.

## Settings → Labels

13. **The page is the core's record** (`labels_page()`, pulled after `Surface::Labels` and
    `Surface::Settings`): every account used for mail with whether it offers labels, and for the
    selected account its labels in rule 10's order with what may be done to each. An account that
    offers none says so; a Gmail account whose connection cannot be made now offers none rather than
    the labels of a keyword account. A client draws the record and words each state from the
    catalog (`labels_*`); it works out nothing about a label.
14. **A row offers what the account does.** Rename and Delete on every account that offers labels;
    Colour only where the account has colours to choose from (`LabelsView::colours`, rule 11) or
    this device keeps them; **New label** wherever labels are offered. The longest name the account
    takes (`max_name_len`) is on the page.
15. **Where this device keeps names and colours (IMAP, JMAP), Rename and Colour change what this
    device keeps and send nothing.** New label asks the engine for the keyword, which sends
    nothing either, and keeps the name and colour here; a label made so is listed from this
    device's entry until a message carries it. Delete is made on the account, which takes the
    keyword off every message, and then this device forgets the entry. The page says the names
    and colours are kept on this device only (`LabelsKept::Device`, `labels_kept_on_device`).
16. **A name is decided once.** `label_name_check` and the write that sends it are the same
    function, so the page predicts what the write does. A name is refused as `Blank`, `Padded`
    (space at either end), `TooLong` (past `max_name_len` characters), `Taken` (another label has
    it ignoring case; on a keyword account also another label's keyword), `CaseOnly` (a rename
    that changes only capitals, which Microsoft treats as the same category), `Reserved` (a name
    the app marks mail with, in every catalog language, or on a keyword account the keyword it
    marks a drafted reply with: an account reads such a name back as the marking and the label
    would vanish after a sync) or `Unusable` (a keyword the protocol uses itself, or too long).
    A rename to the label's own name is no change. Each is a reason a client words
    (`labels_name_*`); the engine's own refusals are the same checks, so nothing it would refuse
    reaches it. A name the account itself finds taken (Gmail's system labels, another client's
    change) comes back as `NameTaken`. Gmail nests by `/` in the name: the name is whole
    (`Parent/Child`), a label may be made under a parent that does not exist, and renaming a label
    renames the labels inside it.
17. **Delete removes the one label.** Its confirmation says the label comes off every message and
    the mail stays (`labels_delete_*`), and by `LabelsView::delete_note` also that the labels
    inside it stay (Gmail), that it comes off events and contacts that carry it (Microsoft), or
    that the name and colour this device keeps are forgotten (IMAP, JMAP). The folder pane's
    Delete on a Gmail label removes the label and the labels inside it instead
    ([`folder-pane.md`](folder-pane.md) rule 26); neither sends mail to Trash.
18. **A change is queued before it is sent**, so one the account cannot take now waits in the
    outbox and the page says so: the label's row is `waiting` and, with it, its controls are held
    and the core refuses a second change to it; a queued New label is listed by name in
    `creating`. A change also waits behind an older one the
    account has not taken, and that is no refusal. The account reports no progress, so waiting is the whole of "in progress" (a
    Microsoft rename tags every item again and can take a while). When the change lands the page
    reads the account again. A change the account refuses for good ends the wait and leaves the
    label as the account has it. A rename on Microsoft gives the label a new id. Where this device
    keeps names and colours, a queued New label keeps its name and colour at once, under the
    keyword it will have; a create refused for good forgets them.
19. **Work holds the page** ([`waiting.md`](waiting.md)): while a change is written or the
    selected account is read, every control on the page is held, and while a change is written
    the account picker is too; the core refuses what they would send. Refresh, which is also Try
    again after a failed read, is `refresh`: held while work runs, and running while a read runs.
    The page reads from memory and the store, needs no connection, and is read again when it
    opens and when a sync of the account it shows ends, since a sync stores the account's list.
20. **Each change leaves one outcome** (`LabelsOutcome`, a serial a client acts on once): done (a
    toast), waiting for the account, refused for a name (rule 16), another label has the name,
    changed elsewhere (the label is gone: the page has read the account again), the account's
    own refusal (not answering, sign-in refused, not permitted, other), a change that left and was
    never confirmed (it may have been made, and the page has read the account again) or the account
    gone. A
    client words it from the catalog (`labels_outcome_*`). Opening the page clears an outcome made
    while it was closed (rule 26's), so the page shows only what it did itself.

## On a message

21. **A row shows the labels its message carries**, as chips drawn from the look of rule 6. A flat
    row and a message inside a conversation show their own; a conversation row shows the union of
    its messages' labels. The reading header shows all of them. The core decides how many a row has
    room for (`ROW_LABELS_SHOWN`, three) and says how many it left out (`RowLabels::more`): the client
    draws "+N" for it and never counts. Labels run in the order of rule 10.
22. **A label the account's list does not know is still shown**, by the text of its id: a keyword in
    use that no list holds, or a label deleted elsewhere while a message still carries it. It is
    coloured by rule 7 where this device keeps the colour, and neutral elsewhere.
    **The app's own markers are never labels** (`mailcal_account::is_own_keyword`: the keyword a
    drafted reply carries, which Gmail and Outlook keep as a hidden label or category and the
    engine reads back as that keyword). No row, header, label list, picker or assistant listing
    shows it, and the core refuses to set or clear it.
23. **The looks are built once per snapshot, per account**, and kept until a sync pass ends or a
    label changes; a list of a thousand rows asks the engine and the preferences once.

## Applying

24. **A label is applied to a message, a selection or a conversation by one intent**
    (`Intent::SetLabels`: rows, ids to add, ids to remove). A conversation row applies to each of its
    messages. Only an account's own labels apply: a keyword a person sets as a tag, a mailbox of its
    label list (never Inbox or Trash, which are places) or a category its list holds; any other id
    is left out, and categories that differ only in case are one, a label in both sets being
    removed. Every row is of one account: a label belongs to its account, so a selection across
    accounts has no picker. The write is the engine's own `MailEdit::set_labels`, one edit per
    axis, so a keyword, a membership and a category each go where the account keeps them. The rows
    and an open message's header show the change at once, before the server answers, and keep it
    while the sync that follows streams in; a refused one is shown as any refused edit is. There is no undo: pressing the label again reverses it.
25. **The picker is the core's** (`label_picker(rows)`): every label of the account with its look and
    whether the selection carries it, **on** (every message), **off** (none) or **mixed**, then any
    label a selected message carries that the list lacks. Pressing a label adds it to the messages
    that lack it, unless every message has it, when it removes it from every one (`adds_on_press`).
    A client draws the three states and never works them out. There is no picker where the rows span
    accounts or the account offers none.
26. **New label…** is the picker's last item. The name is checked by the check Settings → Labels
    makes (rule 16, `check_new_label` over `check_label_name`), with one difference: a name an
    existing label has, ignoring case, applies that label instead of being refused. Every other
    refusal is the page's, worded by `labels_name_*`. A new label is made by the page's own write
    (`Intent::NewLabelOn`), so its outcome is the page's `LabelsOutcome` (rule 20), signalled as
    `Surface::Labels` whether or not the page is open: made, waiting for the account, or what
    refused it. That outcome has `from_picker` set, so a picker that waits on its own takes the
    first newer outcome with it set and none from the page; a name that applies an existing label
    leaves no outcome. It is put on the rows when the account has made it. Where the account does not
    answer, a keyword account, which knows its label's id up front, puts it on the rows at once;
    elsewhere the outcome says the change is made when the account answers, and the rows are not
    labelled. Where this device keeps the name (rule 3) it is kept here. `MailcalApp::check_new_label`
    answers from the labels already held, without waiting; `label_picker` reads the store and
    blocks, so a client asks it off its UI thread.
27. **Labels is offered where the account offers labels, and nowhere else**: the row menu's state
    section (after the flag toggle; one row, or several of one account), the command bar's overflow
    on a desktop (disabled while nothing is selected) and its actions on a phone, and the reading
    pane's overflow, gated by `MailcalApp::labels_offered(account)`. In the row menu and the
    command bar it is a **submenu** ([`row-actions.md`](row-actions.md), rule 11), as Outlook's
    Categorise is: every label of the account, checked, unchecked or mixed as the picker marks it
    (rule 25), a pick doing what the picker's row does; then **New label…**, which asks for a name
    and is rule 26's, and **Manage labels…**, which opens Settings → Labels on the rows' account.
    The core builds it with the menu, from the labels held in memory, so a menu answers at once:
    each row keeps every label it carries (`RowLabels.all`), and `offered_labels(account)` keeps
    the account's list beside `labels_offered`. Its word is **Labels**, with no ellipsis, as a
    submenu's title has none. A client whose menus cannot nest draws the item as **Labels…** and
    opens the picker. The reading pane's overflow keeps **Labels…** and the picker everywhere: the
    core builds no submenu for it.

## Moves keep labels

28. **A move names the place it takes a message out of**, so a label beside it stays. On Gmail the
    labels are memberships: a move with no source takes the message out of every folder it is
    filed in, and keeps only the labels the engine names (`NamedLabels`, the account's own
    keyword labels), so any other label it carries would be lost. The source is the folder the
    list shows if the message is filed there, else its Inbox, else the first folder it is filed
    in. A label is never the source, nor is a view over mail filed elsewhere (Important,
    Flagged, All): with one open, the Inbox is (`move_source`). A message filed under labels only
    is moved out of everything, as the engine's move without a source does. Archive,
    Move to folder…, a drop on a folder and the batch all do this. **Delete names no source**: a
    message thrown away leaves every folder ([`command-bar.md`](command-bar.md), rule 6), and Gmail
    keeps its labels in Trash whether or not the move names one.

## Finding

29. **Pressing a label searches for it** within the label's own account (`MessageLabelsIntent::Search`):
    the account's whole mailbox without Trash, whichever folder or account was open, as
    [`search.md`](search.md) rule 15 says. A label has an id in its account only, so another
    account's mail is not searched. The search field opens showing the query the core runs
    (`search_in_force()`), never one the client writes. Leaving the search returns to the place
    it began from ([`search.md`](search.md) rule 5), unless the person chose another place
    meanwhile.
    **On a touch screen (Android, iOS, iPadOS) a list row's labels are drawn, not pressed**: a chip
    sized to keep the row compact is far below the 48 dp or 44 pt target, beside the row's own
    press, so a tap meant for the row would search instead. The row offers each label's search as
    an accessibility action (`labels_search_action`), and the reading header's labels are
    pressable at full target size. On a desktop a row's labels are pressed with the pointer and
    are not a tab stop each (a stop per label on every row would bury the list's own keyboard
    path); the keyboard reaches a label's search from the reading header.

## For assistants

30. **An assistant can read an account's labels and set them on a message** (`list_labels`,
    `set_labels`, [`mcp.md`](mcp.md)), through the same write a person's press makes, so the message
    shows the label in the person's list as it lands.

## In rules

31. **A rule can apply a label** ([`mail-rules.md`](mail-rules.md) rules 25 to 27): the action is
    offered where the account's rules apply labels, from this account's list (rule 12), and a
    label a rule names that the account no longer lists is shown by its id's text. Deleting a
    label (rule 17) edits no rule.

## Per-platform matrix

Legend: ✅ shipped · 🚧 in progress · ⬜ not shipping, tracked by an issue.

| Capability | Shared core | macOS | iOS/iPadOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| An account's labels with their look, and the colours a picker offers (rules 6 to 12) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Settings → Labels: the accounts, each account's labels, New label, Rename, Colour, Delete, the name check and what waits (rules 13 to 20) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| The rule action that applies a label (rule 31; [`mail-rules.md`](mail-rules.md) rules 25 to 27) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| The folder pane's Delete on a Gmail label removes the label and keeps the mail ([`folder-pane.md`](folder-pane.md) rule 26) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Labels on rows and in the reading header, "+N" decided by the core (rules 21 to 23) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| The picker, New label…, and Labels in the row menu, the command bar and the reading overflow (rules 24 to 27) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Labels as a submenu of the row menu and the command bar, with New label… and Manage labels… (rule 27) | ✅ | ✅ | ✅ | ✅ | n/a: Material menus do not nest; Labels… opens the picker | ✅ |
| A press on a label searches for it (rule 29) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Moves keep labels (rule 28) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| `list_labels` and `set_labels` for an assistant (rule 30) | ✅ | n/a | n/a | n/a | n/a | n/a |

## Enforcement

This contract is binding via [`../AGENTS.md`](../AGENTS.md). A change to what a label is, how it
looks or where its name and colour are kept updates this document (the rule and the matrix), every
platform that draws a label, and [`capabilities.md`](capabilities.md) where a capability's reach
moves.
