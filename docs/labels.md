# Labels: cross-platform contract

**Scope.** An account's labels: what one is on each provider, how a person sees it (its name and
colour in a light and a dark theme), where the app keeps what the provider cannot, and what removing
one does. Settings → Labels, applying a label to a message and the rule action that applies one add
their rules below.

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
    `creating`. The account reports no progress, so waiting is the whole of "in progress" (a
    Microsoft rename tags every item again and can take a while). When the change lands the page
    reads the account again. A change the account refuses for good ends the wait and leaves the
    label as the account has it. A rename on Microsoft gives the label a new id.
19. **Work holds the page** ([`waiting.md`](waiting.md)): while a change is written or the
    selected account is read, every control on the page is held, and while a change is written
    the account picker is too; the core refuses what they would send. The page reads from memory
    and the store, needs no connection, and is read again when it opens.
20. **Each change leaves one outcome** (`LabelsOutcome`, a serial a client acts on once): done (a
    toast), waiting for the account, refused for a name (rule 16), another label has the name,
    changed elsewhere (the label is gone: the page has read the account again), the account's
    own refusal (not answering, sign-in refused, not permitted, other) or the account gone. A
    client words it from the catalog (`labels_outcome_*`).

21. **A rule can apply a label** ([`mail-rules.md`](mail-rules.md) rules 25 to 27): the action is
    offered where the account's rules apply labels, from this account's list (rule 12), and a
    label a rule names that the account no longer lists is shown by its id's text. Deleting a
    label (rule 17) edits no rule.

## Per-platform matrix

Legend: ✅ shipped · 🚧 in progress · ⬜ not shipping, tracked by an issue.

| Capability | Shared core | macOS | iOS/iPadOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| An account's labels with their look, and the colours a picker offers (rules 6 to 12) | ✅ | 🚧 | 🚧 | 🚧 | 🚧 | 🚧 |
| Settings → Labels: the accounts, each account's labels, New label, Rename, Colour, Delete, the name check and what waits (rules 13 to 20) | ✅ | 🚧 | 🚧 | 🚧 | 🚧 | 🚧 |
| The rule action that applies a label ([`mail-rules.md`](mail-rules.md) rules 25 to 27) | ✅ | 🚧 | 🚧 | 🚧 | 🚧 | 🚧 |
| The folder pane's Delete on a Gmail label removes the label and keeps the mail ([`folder-pane.md`](folder-pane.md) rule 26) | ✅ | 🚧 | 🚧 | 🚧 | 🚧 | 🚧 |

## Enforcement

This contract is binding via [`../AGENTS.md`](../AGENTS.md). A change to what a label is, how it
looks or where its name and colour are kept updates this document (the rule and the matrix), every
platform that draws a label, and [`capabilities.md`](capabilities.md) where a capability's reach
moves.
