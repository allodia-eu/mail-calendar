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
12. **The look is read from the store and the preferences on each call** and needs no connection. It
    suits a page or a picker; a surface drawing labels on every row builds the looks of its accounts
    once per snapshot.

## On a message

13. **A row shows the labels its message carries**, as chips drawn from the look of rule 6. A flat
    row and a message inside a conversation show their own; a conversation row shows the union of
    its messages' labels. The reading header shows all of them. The core decides how many a row has
    room for (`ROW_LABELS_SHOWN`, three) and says how many it left out (`RowLabels::more`): the client
    draws "+N" for it and never counts. Labels run in the order of rule 10.
14. **A label the account's list does not know is still shown**, by the text of its id: a keyword in
    use that no list holds, or a label deleted elsewhere while a message still carries it. It is
    coloured by rule 7 where this device keeps the colour, and neutral elsewhere.
15. **The looks are built once per snapshot, per account**, and kept until a sync pass ends or a
    label changes; a list of a thousand rows asks the engine and the preferences once.

## Applying

16. **A label is applied to a message, a selection or a conversation by one intent**
    (`Intent::SetLabels`: rows, ids to add, ids to remove). A conversation row applies to each of its
    messages. Every row is of one account: a label belongs to its account, so a selection across
    accounts has no picker. The write is the engine's own `MailEdit::set_labels`, one edit per
    axis, so a keyword, a membership and a category each go where the account keeps them. The rows
    show the change at once, before the server answers, and a refused one is shown as any refused
    edit is. There is no undo: pressing the label again reverses it.
17. **The picker is the core's** (`label_picker(rows)`): every label of the account with its look and
    whether the selection carries it, **on** (every message), **off** (none) or **mixed**, then any
    label a selected message carries that the list lacks. Pressing a label adds it to the messages
    that lack it, unless every message has it, when it removes it from every one (`adds_on_press`).
    A client draws the three states and never works them out. There is no picker where the rows span
    accounts or the account offers none.
18. **New label…** is the picker's last item. The name is checked by `check_new_label` and nothing
    else: trimmed, not blank, within the account's longest name (`max_name_len`), and not the name of
    a label already there (ignoring case), in which case that label is applied instead. The
    account's own check still runs when the label is made, so a name another surface refuses is
    refused again, and the answer is said. A new label is made by the account (`Intent::NewLabelOn`)
    and put on the rows in the same step; where this device keeps the name (rule 3) it is kept here.
19. **Labels is offered where the account offers labels, and nowhere else**: the row menu's state
    section (after the flag toggle; one row, or several of one account), the command bar's overflow
    on a desktop (disabled while nothing is selected) and its actions on a phone, and the reading
    pane's overflow, gated by `MailcalApp::labels_offered(account)`. It opens the picker. Its word is
    **Labels…**.

## Moves keep labels

20. **A move names the place it takes a message out of**, so a label beside it stays. On Gmail the
    labels are memberships: moving a message with no source leaves it in no other place, and it would
    lose every label it carries. The source is the folder the list shows if the message is filed
    there, else its Inbox, else the first folder it is filed in; a label is never the source
    (`move_source`). A message filed under labels only is moved out of everything, as the engine's
    move without a source does. Archive, Delete, Move to folder…, a drop on a folder and the batch
    all do this.

## Finding

21. **Pressing a label searches for it** within the label's own account (`Intent::SearchLabel`):
    the account's whole mailbox without Trash, whichever folder or account was open, as
    [`search.md`](search.md) rule 15 says. A label has an id in its account only, so another
    account's mail is not searched.

## For assistants

22. **An assistant can read an account's labels and set them on a message** (`list_labels`,
    `set_labels`, [`mcp.md`](mcp.md)), through the same write a person's press makes, so the message
    shows the label in the person's list as it lands.

## Per-platform matrix

Legend: ✅ shipped · 🚧 in progress · ⬜ not shipping, tracked by an issue.

| Capability | Shared core | macOS | iOS/iPadOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| An account's labels with their look, and the colours a picker offers (rules 6 to 12) | ✅ | 🚧 | 🚧 | 🚧 | 🚧 | 🚧 |
| Labels on rows and in the reading header, "+N" decided by the core (rules 13 to 15) | ✅ | 🚧 | 🚧 | 🚧 | 🚧 | 🚧 |
| The picker, New label…, and Labels in the row menu, the command bar and the reading overflow (rules 16 to 19) | ✅ | 🚧 | 🚧 | 🚧 | 🚧 | 🚧 |
| A press on a label searches for it (rule 21) | ✅ | 🚧 | 🚧 | 🚧 | 🚧 | 🚧 |
| Moves keep labels (rule 20) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| `list_labels` and `set_labels` for an assistant (rule 22) | ✅ | n/a | n/a | n/a | n/a | n/a |

## Enforcement

This contract is binding via [`../AGENTS.md`](../AGENTS.md). A change to what a label is, how it
looks or where its name and colour are kept updates this document (the rule and the matrix), every
platform that draws a label, and [`capabilities.md`](capabilities.md) where a capability's reach
moves.
