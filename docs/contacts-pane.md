# The contacts pane: cross-platform contract

**Scope.** The pane beside contacts on a desktop (macOS, Windows, Linux): every account's address
books, choosing one to narrow the list to it, and the destinations pinned beneath; and the same
choice offered from the contacts screen's title where there is no pane (rule 11). The list itself,
its search and its writes are [`contacts.md`](contacts.md)'s; the pane beside mail is
[`folder-pane.md`](folder-pane.md)'s, and the one beside the calendar
[`calendar-pane.md`](calendar-pane.md)'s.

**Principle.** The pane is the contacts screen's own furniture, as the folder tree is mail's.
Everything it draws arrives in the contacts snapshot (`ContactsSnapshot::address_books`); the
choice of book is the core's, which narrows the list and marks the row. A client keeps nothing of
its own.

## The rules

| # | Rule | Why |
|---|---|---|
| 1 | **While contacts are showing on a desktop, the pane beside them is the contacts pane**, in the folder pane's column: the same splitter, persisted width, row height, type sizes, hover and selection treatment, in each platform's own controls and icons ([`icons.md`](icons.md)). Top to bottom: **All contacts** (`contacts_pane_all`), the address books under their accounts, the destinations. | A mail folder tree beside contacts offers nothing the list can use. A touch layout's sidebar is a drawer of folders, so a tablet and a phone keep the one list. |
| 2 | **Address books are listed under their account's address, in the core's account order** (`AddressBookGroup`). Only an account's own books are listed (`ContactSourceClass::Personal`): a directory and suggested contacts are places addresses come from, not books a person keeps. A writable book is listed even when empty, so there is somewhere to save into; a read-only book only while it holds somebody the list shows. The default book leads, then the rest by name, folded as the list's A–Z is, the id breaking ties. An account with no listed book has no group. | A server lists books nobody keeps (Google's "Contact groups", an empty shared book); a row that opens onto nothing is noise. One order on every client. |
| 3 | **A group heading is drawn like the folder pane's account row**: heavier, with a disclosure chevron. Expansion lives in the core, is persisted per account id and changes with `PreferenceIntent::SetAddressBookGroupExpanded`; a group nobody has touched is open, and removing the account forgets it. Under the heading, the account's notices mark it as they mark its row in the folder tree ([`notices.md`](notices.md), rule 6). | The folder pane's rules 3 and 4, for the same reasons; and the pane replaces the tree, so without the mark an account's trouble would leave the screen with it. |
| 4 | **A book row is the address book glyph, the name, and a lock** at the trailing edge when the book cannot be written (`can_write`, labelled `contacts_pane_read_only`). A book with no name is called `contacts_address_book`. No count. | A count of cards disagrees with the list beside it, where one person filed twice is one row. |
| 5 | **Choosing a row narrows the list in the core** (`ContactsIntent::SelectAddressBook`; `None` is All contacts). The list holds every person with a card in that book, each shown whole, and its title becomes the book's name. The chosen row is `selected`; All contacts is lit when none is. The choice is session state: a launch opens on every contact. | One rule for who is "in" a book. A narrowed list titled "Contacts" passes for the whole one. |
| 6 | **Search narrows within the chosen book**, and the books listed do not depend on the search. Nobody in the book reads `contacts_book_empty`; a search that finds nobody in it reads `contacts_no_results` and offers `contacts_search_everywhere`, which chooses All contacts and keeps the search. | The person searching one book may be looking in the wrong one; the way out is on the empty screen. |
| 7 | **A chosen book the pane no longer lists** (its account removed, the book gone from the server, a read-only book emptied) is dropped by the core, and the list shows every contact. | The list never stays narrowed to something the person can no longer see or leave. |
| 8 | **A new contact made while a writable book is chosen is filed there unless the person picks another**: `contact_targets` marks that book alone `is_default`. | The person who chose a book and pressed New expects the contact in it. |
| 9 | **Mail, Calendar, Contacts, Settings are pinned under the pane**, as under the folder tree ([`folder-pane.md`](folder-pane.md), rule 21). | The way back to mail must be where the way to contacts was. |
| 10 | **Accessibility.** The pane is named `contacts_pane_address_books`. A book row is a button named `a11y_contacts_pane_book` (book and account address), selected while chosen; All contacts likewise. | The lock and the highlight are otherwise silent. |
| 11 | **Without a pane, the books are offered from the contacts screen's title.** The title is a pull-down (iOS: a pull-down menu on the title, per the HIG's "Pull-down buttons"; Android: the title at the top of the contacts screen, with a drop-down arrow, opens a menu) listing All contacts first, then each account's address over its books as rules 2 and 4 order and mark them, every group open, the chosen row ticked. Choosing narrows as rule 5 says and the title names the book; rules 6 to 8 hold unchanged. The trigger is named `contacts_pane_address_books`, a row as rule 10 names it. No books listed, no pull-down. A client offering neither the pane nor this menu never chooses a book. | A phone otherwise lists every contact with no way to narrow to one book. A narrowed list with nothing on screen saying so is worse than none, hence the title. |

Not part of the pane, so nobody adds them: per-book counts (rule 4); contact groups as rows
([`contacts.md`](contacts.md), "Contact groups are not shown"); creating, renaming or deleting an
address book (the engine offers none); dragging a contact between books.

## Where each rule lives

| Rule | Core | Test |
|---|---|---|
| 2, 5 (marking) | `groups`, `lists` (`mailcal-viewmodel/src/contacts_pane.rs`) | `contacts_pane_tests.rs` |
| 3 | `App::set_address_book_group_expanded` (`mailcal-app/src/contacts_pane.rs`); `Preferences::contact_group_expanded` | `tests_contacts_pane.rs`, `preferences/contacts_pane.rs` |
| 5, 6, 7 | `App::rebuild_contacts`, `narrowed` (`mailcal-app/src/contacts.rs`); `App::address_book_groups`, `App::select_address_book` (`contacts_pane.rs`); the engine's `Engine::people` | `tests_contacts_pane.rs` |
| 8 | `App::contact_targets` (`mailcal-app/src/contacts_write.rs`) | `tests_contacts_pane.rs` |
| FFI | `ContactsSnapshot::address_books`, `ContactsIntent::SelectAddressBook`, `PreferenceIntent::SetAddressBookGroupExpanded` | `mailcal-bindings` |

## Per-platform

| Platform | Pane | Books under accounts (2, 4) | Choosing narrows; title (5) | Empty states (6) | New contact preselects (8) | Notice mark (3) |
|---|---|---|---|---|---|---|
| macOS | ✅ `sidebarColumn` → `ContactsPane.swift` | ✅ | ✅ `chooseAddressBook`; `ContactsListView.book` | ✅ | ✅ targets re-read on a change of book | ✅ `AccountNoticeLine` |
| Windows | ✅ `MainWindow.DestinationPanes.cs` → `Views/ContactsPane.xaml` | ✅ | ✅ `MailboxModel.ChooseAddressBook`; `ContactsListTitle` | ✅ `ContactSections.ListState` | ✅ targets re-read on a change of book (`ApplyAddressBooks`) | ✅ `AccountMarkLine` |
| Linux | ✅ `Sidebar::show` → `contacts/side_pane.rs` | ✅ | ✅ `BookInput::Choose`; the list's `AdwWindowTitle` | ✅ `ListState::BookEmpty`, `NoResultsInBook` | ✅ targets re-read on a change of book (`contacts_signalled`) | ✅ `wear_mark` |
| iOS and iPadOS | ✅ the title's menu (rule 11): the navigation bar's on iPhone, the list's own heading on iPad → `ContactBooksMenu.swift`. A UIKit menu item is read by its title alone, so a book is read under its account's address, which is a heading; the lock is on the item's leading edge, where iOS draws a menu item's image | ✅ | ✅ `chooseAddressBook`; `chosenAddressBookName` | ✅ `ContactsListView.emptyState` | ✅ targets re-read on a change of book | — the notice banner over the list ([`notices.md`](notices.md)) |
| Android (phone and tablet) | ✅ the title's menu (rule 11): `ContactsTitleBar` → `ContactBooksMenu.kt` | ✅ | ✅ `ContactBooks.title` | ✅ `ContactListState` | ✅ targets re-read on a change of book (`ContactBooks.chosenKey`) | — the notice card above the list ([`notices.md`](notices.md), rule 2) |

## Enforcement

1. Ask the core; never filter, group or order address books in a client.
2. Choose a book only where the pane or the title's menu is on screen (rule 11).
3. Apply a change to every desktop that ships the pane and update the matrix above,
   [`folder-pane.md`](folder-pane.md)'s and [`capabilities.md`](capabilities.md) in the same change.
