# Row actions: cross-platform contract

**Scope.** The menu a mailbox-list row opens (right-click, long press, the row's ⋯ button):
which items it holds, in which order, which of them respond, and which messages each one reaches.
It binds every client's flat rows, conversation rows and the messages listed inside an expanded
conversation, and it decides how a conversation expands and collapses as the selection moves.
The selection itself, and a menu opened over several rows, are
[`list-selection.md`](list-selection.md)'s.

**Principle.** A conversation row is a message too. Its menu offers what a message's does, and
each action reaches the messages Outlook's does: Reply answers the newest message, Flag marks the
newest one received, marking read touches what was received, a move takes the conversation. The
user should never have to expand a conversation to do something to it.

## The rules

1. **The core decides the menu; a client draws it.** A client asks `row_menu(rows)` as the menu
   opens, with the row under the pointer or the selection it belongs to, and draws the answer:
   the sections in order with a separator between them, each item under its action's label and
   icon (on Linux the label alone, as GNOME's menus carry no icons), greyed out where it is not
   enabled. It adds no item, removes none and enables none. Which
   message a conversation's item is about depends on which member is newest, which was received
   and where each is filed, and five clients working that out would give five answers.

   An item with a **`target`** is about that one message: a client opens it, answers it, flags it
   or reports it with the single-message form. An item without one acts on the rows the menu was
   asked about: a client dispatches `Intent::ActOnSelection` over them (or
   `FolderIntent::MoveMessages` for a folder picked under Move), and the core works out the members when the
   write lands, from the store's thread index, with the same table the menu was labelled from.

2. **"Newest" means the newest message on the conversation, whatever its kind.** A received
   message, the owner's reply filed only in Sent, or a draft. It is not the row's **face**: a
   conversation is listed, ordered and summarised by its newest message *in the folder being
   viewed*, so a reply sent from elsewhere never lifts it up the Inbox, while Open and Reply act
   on the conversation as it stands. Outlook draws the same distinction.

3. **Each action reaches one of five sets.**

   | Reach | Actions | Not built yet, and reaching this set when they are |
   |---|---|---|
   | **The newest message** | Open, Open in new window, Reply, Reply all, Forward | Print, View source, Forward as attachment; Recall and Resend; Create appointment, Create meeting |
   | **The newest received message**, else the newest message | Flag | |
   | **The newest received message** | Report as junk, Report as not junk | Block sender |
   | **Every received message** | Mark read, Mark unread | |
   | **The whole conversation** | Move to folder…, Archive, Delete (Delete permanently in Trash), Labels…; Unflag reaches every flagged message | |
   | **The row itself, never a message inside it** | | Pin |

   Marking read reaches only what was received because the owner's own messages carry no read
   state anyone asked about, and marking a Sent copy unread would bold a row for mail nobody has to
   read. A conversation's unread count follows the same line, so a Sent copy another client filed
   unread never bolds a row that nothing on it can clear. Unflag reaches every flagged member, so nothing stays flagged behind a collapsed row and
   the row's label turns back to Flag. A conversation row draws a flag while any message on it is
   flagged (`ThreadRow.flagged`), which is exactly when its menu offers Unflag, and each message
   inside it draws its own.

4. **A conversation's move leaves Sent copies and drafts where they are.** A copy filed in Sent
   stays in Sent, so a conversation reopened from wherever it went still shows both sides. A draft
   stays a draft where its composer will look for it, so deleting a conversation never throws
   away unfinished writing. A draft is told by the engine's draft keyword, which every transport's
   own tell is normalised onto, never by a folder's name.

5. **A message row reaches itself.** A flat row, or a message inside an expanded conversation, is
   one message the user named, and every action reaches that message whatever its kind: a Sent
   copy picked out by itself moves out of Sent, a draft picked out by itself moves, a reply of the
   owner's can be marked unread. Rules 3 and 4 decide only for the members a conversation row
   stands for.

6. **What cannot be done is drawn disabled, not left out.** Reply, Reply all and Forward are
   disabled when the newest message is a draft, which is not yet a message anyone sent; selecting
   another message in the conversation offers them for that one. Report as junk is disabled with
   nothing received to report. A move is disabled when it would take nothing: Archive in Archive or
   on an account with no Archive, and every move on a conversation whose members all stay put. A disabled item keeps its place, so the menu has the same shape
   from one row to the next.

   An item for something the conversation is not is left out rather than disabled: Report as not
   junk replaces Report as junk once the message it is about is in Junk, and a toggle (read,
   flag) shows the one state it would change to, and Delete is Delete permanently once there is
   nowhere left to move it (rule 7). Recall and Resend, when built, appear only when
   the newest message is Sent.

7. **The order is fixed, and the same everywhere.** Open and Open in new window; Reply, Reply all,
   Forward; the read toggle and the flag toggle, then **Labels** where the rows' account offers
   labels ([`labels.md`](labels.md), rule 27: on one row, or on several of one account; left out
   elsewhere; a submenu, rule 11); the report; **Move** (a submenu, rule 11), Archive, Delete. Open
   in new window is a desktop's only ([`reading-window.md`](reading-window.md)). **Create rule**
   closes a single row's menu as a section of its own: it is left out where the message's account
   offers no rules, disabled where the row holds nothing received, and about the newest received
   message on a conversation ([`mail-rules.md`](mail-rules.md), rules 23 and 24). A menu over
   several rows has none. Delete is
   **Delete permanently** in its place where everything it takes is in Trash already, or the
   account has no Trash, and then it asks first on every platform
   ([`command-bar.md`](command-bar.md), rule 6); no menu offers both.

8. **One conversation is expanded: the one holding the selection.** Selecting a collapsed
   conversation expands it and opens its newest message (rule 2), the way
   [`drafts.md`](drafts.md) says that message opens. Selecting any row outside it collapses it, including a conversation
   the user expanded by its chevron, so leaving a conversation always folds it away. Adding a
   conversation to a selection of several rows expands nothing. A phone that reads a conversation
   on a screen of its own rather than expanding it in the list (Android) keeps that screen; its
   conversation row still opens the menu above.

9. **A menu over several rows is the selection's.** Its items are the batch the selection bar
   offers, labelled as the bar labels them and acting on every row
   ([`list-selection.md`](list-selection.md), rules 5 and 12); none has a target. Move is
   offered only when every row is in one account.

10. **A row under the pointer shows two of its menu's items as buttons: the flag toggle, then
    Delete.** They are the menu's own items (`row_hover`), asked of the row they stand on alone,
    whatever else is selected: a button on a row is about that row, and the batch is the bar's
    and the selection's menu's (rule 9). So the half of the toggle on offer, Delete permanently in
    Trash and whether either responds are that menu's answers, and Delete permanently asks first
    exactly as it does from the menu. They stand at the row's trailing edge while the pointer is
    over it, while it holds keyboard focus and while its menu is open, and take no room while
    hidden, so a row's text never ends early for a button nobody sees. Flag and Delete are what
    Outlook on the web shows there, and the two things done to one message at a time most often
    without opening it; everything else is a right click away. A client that draws them draws no
    ⋯ button on the row: a right click, the menu key and a long press all open the menu, so a
    button that only opens it again is clutter. A touch screen has no hover and shows none; a
    long press is its menu.

    Drawing them is a choice, not a duty: the webmail, in a browser, draws them; the desktops
    keep the row's ⋯ button and draw none, and the matrix says so rather than leaving a gap.

11. **An item may open a submenu instead of acting** (`RowMenuItem.submenu`). The core decides its
    items and their sections with the menu, from what it holds in memory, so the menu still answers
    at once; a client draws it under the item's own label, nested as its platform nests a menu,
    with a separator between sections, and adds, removes and reorders nothing. A pick in it acts
    on the rows the menu was asked about. A choice that belongs in a menu stays one: a person sees
    the choices without a dialog in between, as Outlook's Categorise and Move offer them. Labels is
    the first item to carry one ([`labels.md`](labels.md), rule 27); the command bar's item carries
    the same submenu. A client whose menus cannot nest (Android's Material menus) draws the item as
    the dialog it stood for, and the matrix says so.

    **Move** is the second ([`folder-pane.md`](folder-pane.md), rule 24): the folders of the rows'
    account that take mail, in two sections. First the five that account's mail was last moved
    to, newest first, each by its name with its path as its accessible name; the device keeps them
    per account (`recent_move_folders`) and forgets them with the account. Then the account's tree,
    in the pane's order: a folder holding others opens them as a submenu of its own, itself first
    where it takes mail. The folder the list is showing is left out, a folder the move would take
    nothing to is drawn and does not respond, and Move responds where one folder in its tree does.
    It is labelled **Move**, as Outlook's is; the ellipsis of **Move to folder…** is for the dialog
    a client without nesting menus opens instead.
12. **A menu's items are drawn from the start edge**: each item's icon and word flush with the
    leading edge (the left, the right in a right-to-left language), a submenu's arrow at the
    trailing edge, never centred. The folder pane's row menu is drawn the same way
    ([`folder-pane.md`](folder-pane.md), rule 23). A menu is read down its leading edge, as every
    platform's own menus are laid out; centred words make each item start somewhere else.

## Per-platform

| | macOS | iOS/iPadOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|
| Row menus drawn from `row_menu` | ✅ | ✅ | ✅ | ✅ | ✅ |
| A conversation row's menu offers every message action (rule 3) | ✅ | ✅ | ✅ | ✅ | ✅ |
| A message inside a conversation offers its own full menu (rule 5) | ✅ | ✅ | ✅ | n/a: no in-list expansion | ✅ |
| One conversation expanded, folding as the selection leaves it (rule 8) | ✅ | ✅ | ✅ | n/a: a screen of its own | ✅ |
| A conversation row, and each message in it, draws its flag (rule 3) | ✅ | ✅ | ✅ | ✅ | ✅ |
| The batch reaches what rules 3 and 4 say | ✅ | ✅ | ✅ | ✅ | ✅ |
| An item's submenu drawn nested, Labels' first (rule 11) | ✅ | ✅ | ✅ | n/a: Material menus do not nest; Labels… opens the picker | ✅ |
| Move drawn as its submenu: recent folders, then the tree (rule 11) | ✅ | ✅ | ✅ | n/a: Material menus do not nest; Move to folder… opens the dialog | ✅ |
| Items drawn from the start edge (rule 12) | ✅ | ✅ | ✅ | ✅ | ✅ |
| Flag and Delete under the pointer, from `row_hover` (rule 10) | not drawn: the row's ⋯ instead | n/a: no hover | not drawn: the row's ⋯ instead | n/a: no hover | not drawn: the row's ⋯ instead |

The batch row is the core's, and every client already dispatches into it. On Apple the selection
bar reads its toggles and what responds from the same answer (`RowMenuPresentation.swift`),
`RowMenuTests` in the UI suite long-presses the showcase's conversation and leaves it, and
`MoveSubmenuHarnessTests` files the harness's nested message in a sibling folder through Move,
finds that folder heading the submenu, and puts the message back. On Windows
the bar does the same (`RowMenuPresentation.cs`, pinned by `RowMenuPresentationTests`), and
`RowMenuTests` in `Mailcal.UiTests` right-clicks the harness's conversations, flags one and clears
it on the server, folds one away and opens the draft one into its composer from the Inbox;
`LabelsTests` opens a row's Labels submenu, puts a label on and takes it off, and reaches the same
submenu from the bar's More over a selection (`LabelsSubmenu.cs`); `MoveSubmenuTests` opens the
nested folders of the IMAP harness's Move submenu, files a message in the Inbox and back through
it, and finds the Inbox heading the recent folders (`MoveSubmenu.cs`, nested by
`MoveSubmenuRules`, pinned by `MoveSubmenuTests` in `Mailcal.Tests`). On Linux
the bar does the same (`row_menu.rs`), and `test-linux-ui.sh` flags and unflags the harness's
conversation from its menu and resumes its draft from the Inbox; it also opens a message's Labels
submenu, makes a label there with New label… and takes it off again from the submenu
(`labels_submenu.rs`), and files the harness's nested message in a sibling folder through Move's
tree, back through it, then out and back through the recent folders, asking AT-SPI for a folder by
its path (`move_submenu.rs`). On Android the bar does the same
(`RowMenuPresentation.kt`), and a message's flag is drawn on the conversation's own screen, in the
strip of its other messages.

## Enforcement

- The reach table is `conversation_reach` and `flag_target` in
  [`row_reach.rs`](../crates/mailcal-viewmodel/src/row_reach.rs), and `stays_put` in
  [`conversation_move.rs`](../crates/mailcal-viewmodel/src/conversation_move.rs). The menu
  ([`row_menu.rs`](../crates/mailcal-viewmodel/src/row_menu.rs)) and the batch write
  ([`bulk.rs`](../crates/mailcal-app/src/mail_ops/bulk.rs)) both call it; neither restates it.
- The menu is decided over the list's rows (`ListedRows`, in
  [`list_rows.rs`](../crates/mailcal-viewmodel/src/list_rows.rs)), not over the store:
  `row_menu_over` builds without the engine facade, for a host that runs the core in a browser
  (and so does `row_hover`, in [`row_hover.rs`](../crates/mailcal-viewmodel/src/row_hover.rs),
  which reads its buttons off that menu),
  and builds the rows itself, and `row_menu` is it over the native snapshot's rows.
  [`row_menu_listed_tests.rs`](../crates/mailcal-viewmodel/src/row_menu_listed_tests.rs) asks it
  of rows built by hand.
- Which folder a move lands in is `move_target` in
  [`places.rs`](../crates/mailcal-viewmodel/src/places.rs) (the role, else a conventional name,
  else All Mail for Archive), resolved once per account for the menu by `account_places` beside
  it, so an item the menu enables is a write that acts.
- Which of a conversation's messages a move takes (rule 4, and nothing already in the
  destination) is one predicate in
  [`conversation_move.rs`](../crates/mailcal-viewmodel/src/conversation_move.rs), which the menu
  enables a move by and `conversation_moves` applies for the batch write. Both build without the
  engine facade, for a host that runs the core in a browser.
  `conversation_move_to_role` is `move_target`, `sent_ids` and `conversation_moves` in one call:
  what the batch write's `bulk_move` runs for a conversation, which then also drops whatever the
  store already files in the destination (`filed_in`).
  [`row_menu_move_tests.rs`](../crates/mailcal-viewmodel/src/row_menu_move_tests.rs) runs the
  menu and the write over one conversation.
- The view-model's [`row_menu_tests.rs`](../crates/mailcal-viewmodel/src/row_menu_tests.rs)
  holds the three conversations the table was written against (the newest received, sent, or a
  draft); `mailcal-app`'s [`row_menu_tests.rs`](../crates/mailcal-app/src/mail_ops/row_menu_tests.rs)
  asserts what the batch reaches; and
  [`live_row_menu.rs`](../crates/mailcal-bindings/tests/live/live_row_menu.rs) asks the harness's own
  three conversations over JMAP and IMAP, so a fixture that stops threading fails there.
- A submenu is `RowSubmenu` in [`row_submenu.rs`](../crates/mailcal-viewmodel/src/row_submenu.rs),
  built where the menu builds the item it hangs from; its tests are
  [`row_submenu_tests.rs`](../crates/mailcal-viewmodel/src/row_submenu_tests.rs) and the last of
  [`row_menu_labels_tests.rs`](../crates/mailcal-viewmodel/src/row_menu_labels_tests.rs).
- Move's submenu is `move_submenu` in
  [`move_submenu.rs`](../crates/mailcal-viewmodel/src/move_submenu.rs), whose folders respond by
  the predicate the menu enables a move by; its tests are
  [`move_submenu_tests.rs`](../crates/mailcal-viewmodel/src/move_submenu_tests.rs). The recent
  folders are `mailcal-app`'s [`recent_moves.rs`](../crates/mailcal-app/src/recent_moves.rs),
  held in memory so the menu still answers at once, and written with the preferences.
- A new action is a `RowAction` variant, a row in the table above with its reach, and an item on
  every client, or it is none of them. A variant nothing draws is a surface that drifts.
