# Filtering and sorting a mail list: cross-platform contract

**Scope.** The menu that narrows a mail list to one kind of message and orders it by something
other than its date, and the chip that shows a filter is in force. The **core** decides the menu
([`list_view_menu`](../crates/mailcal-rules/src/list_view.rs)), holds the state
([`mailcal-app`'s `list_view`](../crates/mailcal-app/src/list_view.rs)) and reads the rows; a
client draws the menu and words it.

**Principle.** A filter is a quick look, not a setting: one press sets it and one press clears it,
and it never outlives the list it was set on.

## The rules

| # | Rule | Why |
|---|---|---|
| 1 | **Every mail list offers the menu except a search and the Outbox** (`MailboxListSnapshot::list_menu` is `None` there). | A search has its own order ([`search.md`](search.md)); the Outbox lists sends, not mail. |
| 2 | **The menu has three parts, in this order**: *Filter by* (Unread, Flagged, To me, Has files), *Sort by* (Date, From, Subject, Size, Importance, Flag), then the two directions of the chosen key. The directions are worded for the key: Oldest / Newest on top, A / Z on top, Smallest / Largest, Low / High, Unflagged / Flagged (`ListDirectionLabel`). | One menu, read top to bottom, as Outlook's. "Ascending" means nothing to someone sorting by flag. |
| 3 | **One filter at a time.** Choosing another replaces it; choosing the checked one clears it. Each item carries what choosing it asks for (`choose`), and a client sends exactly that. | Combined filters need an explanation the list cannot give; the rule lives once, in the core. |
| 4 | **A filter in force is shown beside the menu's button as a chip**: the filter's glyph, its name and a ×. One press on the chip shows all the mail again (`Intent::SetListFilter(None)`). | Turning a filter off must never mean finding it in a menu first. |
| 5 | **A filter belongs to the list it was set on**: it is forgotten as soon as another folder, account, the unified inbox or a search shows. **A sort is kept per list for the session.** Neither is saved. | A filter left on in a folder the person comes back to later reads as missing mail. A sort is a preference about one folder, but only for now: none is persisted, as in Outlook. |
| 6 | **Filter and sort reach the whole folder**, not the rows already loaded: the store filters and orders before it cuts the page, and the count is the store's count of what the filter keeps, taken after the rows are shown ([`folder-pane.md`](folder-pane.md), rule 39). | Sorting the newest few hundred rows by sender shows an A that is not the folder's first. |
| 7 | **From and Subject start A on top; every other key starts newest, largest, high or flagged on top.** A message with no value for the key comes last in either direction; ties are newest first, and equal dates run by account and then key, descending, as the engine reads them. Sender and subject compare without case or accents, and a subject without its `Re:`, `Fw:` and `Fwd:`. | What a person choosing the key expects first. A blank sender at the top of an A-to-Z list hides the list's start. |
| 8 | **A conversation is placed by the message its row shows**: its newest message in the list. **Under a filter, that is its newest message the filter kept**; its other messages are shown inside it. | A list sorted by sender has to run by the names on its rows, and a read reply must not lift a conversation to the top of *Unread*. |
| 9 | **A message opened under a filter stays listed until the filter goes**, even once it no longer meets it. | Reading an unread message would otherwise take it from under the reader. |
| 10 | **An empty filtered list says the filter emptied it** (`EmptyReason::Filtered`) and offers to clear it. | "No mail in this folder" would be untrue. |

"To me" keeps mail with one of the person's own addresses among the `To` and `Cc` recipients:
each listed account's address, its aliases and its linked accounts' addresses, the set the reading
view treats as the person's own ([`account_address_set`](../crates/mailcal-app/src/account_links.rs)).
On the unified inbox that is every account's set at once: all of them are the same person's.

The engine does the reading: `Engine::mail_list_ordered` and `Engine::mail_count` filter and order
in the store, and the default view (no filter, newest on top) keeps the newest-first read it always
had. A sorted or filtered list takes no live splice: a delta cannot say where a row falls in the
store's order, so the sync pass's rebuild reads it.

## Per-platform

| Platform | Menu (rules 1–3) | Chip (rule 4) | Empty state (rule 10) | Where |
|---|:---:|:---:|:---:|---|
| Shared core | ✅ (`list_menu`) | ✅ (`list_view.filter`) | ✅ (`EmptyReason::Filtered`) | `crates/mailcal-rules/src/list_view.rs`, `crates/mailcal-app/src/list_view.rs` |
| Linux | ✅ the list header's funnel button | ✅ beside it | ✅ | `clients/linux/src/ui/list_view_menu.rs`, `ui/mailbox_empty.rs` |
| macOS | ✅ the list header's filter button | ✅ beside it | ✅ | `clients/apple/Packages/MailcalKit/Sources/MailcalUI/ListViewControls.swift`, `EmptyMailboxView.swift` |
| iOS/iPadOS | ✅ the list's navigation bar | ✅ under the bar | ✅ | the same files |
| Windows | ✅ the list header's filter button | ✅ beside it | ✅ | `clients/windows/Mailcal/Views/MailListView.ListView.cs`, `Services/ListViewChoices.cs` |
| Android | ✅ the list's top bar | ✅ under the bar | ✅ | `clients/android/app/src/main/java/eu/allodia/mailcal/ListViewMenu.kt`, `MailboxEmpty.kt` |
