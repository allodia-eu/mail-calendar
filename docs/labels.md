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

## Per-platform matrix

Legend: ✅ shipped · 🚧 in progress · ⬜ not shipping, tracked by an issue.

| Capability | Shared core | macOS | iOS/iPadOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| An account's labels with their look, and the colours a picker offers (rules 6 to 12) | ✅ | 🚧 | 🚧 | 🚧 | 🚧 | 🚧 |

## Enforcement

This contract is binding via [`../AGENTS.md`](../AGENTS.md). A change to what a label is, how it
looks or where its name and colour are kept updates this document (the rule and the matrix), every
platform that draws a label, and [`capabilities.md`](capabilities.md) where a capability's reach
moves.
