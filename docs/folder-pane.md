# The folder pane: cross-platform contract

**Scope.** The accounts-and-folders tree: which folders are on screen, which accounts are open,
what survives a restart, what the unread badge counts, and which icon a folder gets.

**Principle.** The pane is **furniture, not navigation**. It shows the user where their mail lives
and how much of it is waiting; it does not rearrange itself because they looked somewhere else. A
person who opens their Archive and then clicks the unified Inbox has not asked for their folders to
go away.

## The rules

| # | Rule | Why |
|---|---|---|
| 1 | **Every account's folders are on screen at once.** A client renders `MailboxListSnapshot::account_folders`, which the core populates in **every** view: the unified inbox, one account's mailbox, search results, and while the calendar or contacts is showing. A client draws the trees while mail is showing, and while contacts are on a screen without a contacts pane; while the calendar is, the pane beside it is the calendar's own ([`calendar-pane.md`](calendar-pane.md)), and on a desktop the contacts have theirs ([`contacts-pane.md`](contacts-pane.md)). `folders` (the selected account's) is **not** the pane's source. | The pane used to be fed the selected account's folders alone, so choosing All Inboxes, or the account next door, emptied it. That is the bug this contract exists for. |
| 2 | **Expansion is independent of selection.** Any number of trees may stand open. Selecting an account, a folder, the unified Inbox, the calendar or contacts changes **nothing** about which trees are open. | Outlook's model, and the one people expect. Tying the two means every navigation is also a collapse. |
| 3 | **Expansion lives in the core and is persisted**, per account id, across launches. A client renders `AccountRow::expanded` and changes it with `Intent::SetAccountExpanded`; it keeps **no** expansion state of its own. | Client-held state disagrees between platforms and is lost on every restart, which is what the user reported. One owner, one answer, and the answer is still there tomorrow. |
| 4 | **A new account opens expanded**, and so does every account on the first launch after this shipped. The persisted set holds the accounts the user **collapsed**, not the ones they expanded. | The default has to be the useful one, and storing the exception is what makes "never touched it" mean *open* rather than `bool::default()`. |
| 5 | **The count is the server's, not the store's**, and counts **messages** (`Mailbox::unread_count`, engine). | A store holds only the synced window: three months by default. Counting rows would show 12 where the user's other client shows 545. Only JMAP offers the conversation form, so a portable field cannot mean that. |
| 6 | **No badge at zero.** `0` deliberately folds together "nothing unread" and "this provider reports no count", because both mean there is nothing truthful to show. | A `0` badge claims we looked and found nothing. On a provider that reports no count (Gmail today), that is a lie on every folder. |
| 7 | **The unified Inbox row shows every account's Inbox unread, summed** (`MailboxListSnapshot::unified_unread`): Inbox only, never every folder. | It badges the unified list, and that list holds inbox mail. Summing Junk and Archive into it would count mail those rows will never show. |
| 8 | **Account rows carry no count**, and neither does the All Accounts row. | The count belongs to the folders, as in Outlook; a roll-up sits directly above an identical number on the Inbox row beneath it. |
| 9 | **Icons come from the folder's role** (`FolderRow::role`, RFC 6154 SPECIAL-USE / JMAP), never from its name. A role with no distinct icon, and every custom folder, takes the plain folder. | The name is whatever the server calls it. A name test picks the wrong icon in six of the seven shipped languages, and on any server whose folders were renamed. |
| 10 | **Icons are native per platform**; the contract fixes the *meaning*, not the artwork ([`icons.md`](icons.md) says which glyph each platform draws, and from which set). | A Lucide glyph beside Segoe Fluent in a WinUI pane, or beside SF Symbols in a macOS sidebar, reads as a bug. Semantic parity, not pixel parity. |
| 11 | **On a desktop the pane is horizontally resizable**, by dragging its trailing edge, and the width is remembered across launches. It has a floor, a ceiling, and it yields to the window: the mail beside it keeps a minimum width. | An account address is as long as it is. A fixed pane clips `eva.jansen@example.c…` mid-domain, and with several accounts that is precisely the row the user needs to read. Truncation is unavoidable at *some* width, so the row also carries its full address as a tooltip. |
| 12 | **A known folder is called what *we* call it**, from the app's catalog, keyed on `FolderRow::role`. Everything else keeps the server's name. `Other` keeps it too. | The server's name for a special folder is not a name the user chose: `INBOX` shouting in capitals (the one name IMAP mandates), `Deleted Items` from Exchange, `[Gmail]/Sent Mail`, `IMPORTANT` from Gmail's label list. Naming them ourselves is what every mail client does, and it is what makes the folder list follow the **app's** language rather than the server's. `Other` is exempt because it holds flagged and any role a server invents: one word for both would be a lie. |
| 13 | The rename applies **wherever a folder is named**, not only in the pane: the list header, the sync-settings folder list, the account settings dialog. The unified scope is named by its own row, so the header over the unified list reads **Inbox**. | A folder called two things in one app is worse than one called something odd in both. Naming the *group* there instead would put a word on the header that no row the user can select carries. |
| 30 | **An account has one All Mail, and it is the account's own whole mailbox** (`Intent::SelectAccount`). A provider's all-mail mailbox (`\All`: IMAP's, JMAP's) gets **no row**, here or anywhere else a folder is listed: Move to…, the search scope, the sync-settings list, the MCP `list_folders`. | Drawn beside the account's own, it is the same words on a second row. An archive on a server with no Archive folder still files there, because archiving reads the account's mailboxes rather than the pane's rows. Gmail's label list is not this case: the engine presents the home of archived mail as an **Archive** (role `Archive`), which is an ordinary row. |
| 31 | **A label that files nothing is no folder.** Gmail's inbox tabs (`CATEGORY_*`), `CHAT` and its extra stars (`YELLOW_STAR`, `RED_BANG`, …) get **no row**, here or anywhere else a folder is listed, and no message is in them: a message in a tab is in the Inbox, and one archived from a tab is in the account's own All Mail (rule 30). | They mark a message without filing it, so as folders they would hold copies of mail that lives elsewhere, under names the user never chose. `IMPORTANT` is not one of them: it has a role, and rule 12 names it. |
| 35 | **A folder the service keeps for its own records is no folder.** Microsoft 365's Sync Issues and the folders under it (`MailboxRole::ServerRecords`) get **no row**, here or anywhere else a folder is listed, and the account's sync leaves them out, so none of their messages reaches All Mail or search. Conversation History (`MailboxRole::ChatHistory`) is the user's own chats: an ordinary folder under the server's name, among the user's own. | Sync Issues holds the service's logs of failed synchronisations and the copies a conflict left behind: nothing anyone sent or filed, under a name the user never chose. Outlook's mail view leaves it out the same way, and shows Conversation History. |
| 38 | **A folder is its id.** When a provider lists one mailbox id twice for an account, the first listing is the folder and a later one gets **no row**. | An id names one folder, so a second listing cannot be a second folder. Taking the first listing, rather than whichever sorts first, means every host that projects the same list draws the same row with the same counts. |
| 32 | **On a desktop and the iPad, an account's own folders take the account's columns.** Every row leads with its disclosure control, and a row without one keeps the blank, so the chevrons stand in one column and the icons in the next. A top-level folder's disclosure control sits in the column the account's does and its icon under the account's, and only a folder inside a folder steps in, one indent per level (rule 19). The account row, and the All Accounts row, are drawn heavier than the rows beneath them, which is what titles the group. Where the window's own controls stand over the pane's leading edge (macOS), the pane's first column, its heading and the pinned destinations start where those controls do. | Outlook's layout, and the platform guidance to keep a sidebar shallow and title each group: an indent for every account spends a level of width on every folder to say what the account row's weight already says. A chevron at the trailing end leaves a folder's icon exactly where its account's is, and nothing on the leading edge says the folder belongs to the row above it. One leading line from the window controls down is what makes the pane read as one column rather than three. |
| 14 | **A folder is opened by naming it and its account together**, in one intent: `Intent::SelectFolder { account, key }`. There is no folder-only form, and the account is the one whose tree the row sits under, never whichever is selected. An account's whole mailbox is `Intent::SelectAccount`, which is the pane's only other destination. | A folder key is unique only within its account, and every account's tree is on screen (rule 1), so a bare key gets resolved against whichever account happens to be selected. From All Inboxes there is none, and the core's unified scope ignores the folder outright: the click does nothing at all. Two intents cannot express it either: each `dispatch` spawns its own task on a multi-threaded runtime, so an account issued first only *starts* first, and when the folder's handler wins the account's clears the folder it just set. |
| 15 | **Every folder row exposes one named native primary action to assistive technology.** The disclosure control remains separate because expanding an account is not opening it. | Focus and Return are keyboard mechanics, not a semantic action a screen reader can invoke. A row with no action is visible but unreachable. |
| 16 | **The unified list is a group, not a row.** **All Accounts** stands above the accounts as one more tree, with the same rules (2, 3, 4, 8) and its own persisted expansion (`MailboxListSnapshot::unified_expanded`, `Intent::SetUnifiedExpanded`). Its children are the folders the unified scope has, which today is **Inbox** alone; that child is the destination (`Intent::SelectAccount { account: None }`), it carries the badge rule 7 describes, and it is what the message-list header names (rule 13). | The group is the shape the unified scope is *growing into*: a unified Sent and Drafts are folders under one heading, not three more top-level rows. It is also what makes rule 8 cover it: a count on the heading would sit directly above the identical number on the Inbox row beneath. |
| 17 | **The group's own row navigates nowhere; activating it opens or shuts its tree.** The whole row is that control, unlike an account's, which is a destination and so needs a chevron of its own (rule 2). A shut group therefore takes the unified Inbox off screen, exactly as a shut account takes its folders. | Outlook's behaviour, and the honest one: the group heading would otherwise claim an "all mail, every account" scope the core does not have (`Scope` reaches every account's Inbox, not every account's everything). A row that navigates *and* discloses needs two targets in one row, which is what the chevron is for where the row really is a destination. |
| 19 | **A folder inside a folder is drawn inside it**, one indent step per level, with a disclosure control on the folders that hold folders and on no others. A folder's tree follows the account trees' rules (2, 3, 4): shutting one is not navigating, the state is the core's and is persisted per account **and** folder key, and a folder nobody has touched shows what is inside it. Two folders go to the top whatever the server says: a **role-bearing** one, and one whose parent this account does not list. | A mailbox is a tree on three of the four transports, and the fourth (Gmail) spells one in its label names. Drawn flat, the rows are in an order nothing on screen explains: every adapter now names a folder by its own name alone, so `2024` appears twice with nothing saying which Archive each is in. The two exceptions are what stops the tree hiding things: Gmail files Sent, Drafts and Trash inside a `[Gmail]` container over IMAP, and an unsubscribed intermediate would otherwise take its children off screen with it. |
| 18 | **The Outbox is one row above the account trees, and it exists only when something is in it.** It holds every account's unsent messages together, each row naming its own account, and its badge is that count (`MailboxListSnapshot::outbox`). At zero it is not on screen at all. | Unsent mail is the one thing a person goes looking for across *all* their accounts at once: "did that go?" is not a question about a particular mailbox. Hiding it at zero is rule 6's reasoning taken to the row itself, and it is what Outlook does; a permanent Outbox saying nothing trains people to stop reading it, which is the opposite of what an unsent message needs. It sits outside the trees because it is not a folder on anybody's server. |
| 20 | **An empty mail list says why it is empty**, from `MailboxListSnapshot::empty_reason`, and offers the sync-depth setting on `OutsideSyncDepth` and only there (a single folder also offers rule 36's second action). `None` (the list has rows, or it is a search, which states its own horizon) draws nothing. | Rule 5 is what makes this necessary: the badge is the server's count over all time and the list holds only the synced window, so a folder whose mail predates the depth badges its unread above no rows at all. Unqualified, that empty list claims the folder is empty, which contradicts the number beside it and is the one reading the user cannot act on. On `NoMail` there is nothing to offer: the device already holds the whole folder, and a button there would promise mail that widening cannot find. |
| 21 | **The destinations are pinned under the tree.** Mail, Calendar, Contacts and Settings sit below the accounts in that order and do not scroll with them, the current destination highlighted; the tree takes the height that is left over. Which of them a pane carries is the platform's own answer (a phone reaches mail, the calendar and contacts from its tab bar), Settings is on every one. The calendar pane pins the same bar ([`calendar-pane.md`](calendar-pane.md), rule 10). | An account with a few dozen folders fills the pane, and a destination at the end of that list is reached by scrolling past every folder the user has, then scrolling back to where they were. Pinning costs the tree nothing: the bar's height is reserved first and the accounts take the rest, which is the room the scroll was going to need anyway. |
| 34 | **An account appears here only if it is used for mail.** One used for its calendar or contacts alone has no row, no tree and no unread count, and is absent from the account switcher and the From picker too (`Account::uses_mail`, [`accounts.md`](accounts.md)). Its calendars and contacts appear where every account's do. | A row for an account with no mailbox would open onto nothing, and a From address that cannot send is a message that fails after it was written. |
| 33 | **An account's folders are on screen once a sync has read its folder list**, not once every folder's mail is in. The engine reports the list stored before it streams the folders, and the core redraws the pane then if the account's tree is not the one it shows; a tree that has not changed costs nothing extra, and a changed unread count waits for the end of the pass. | A large folder takes minutes to download, and the pane is what tells the person the account is there: a newly opened mailbox drawn as All Mail alone for that long reads as an account with no folders. |
| 36 | **A bounded folder says when the server holds more of it, and offers two ways to get it.** `MailboxListSnapshot::more_on_server` is set on the list of **one folder** held to a bounded window. A list with no rows always carries it (the folder may be empty or hold only older mail, and nothing tells the two apart); a list with rows carries it when either of the folder's server counts is known and higher than the device's own (`Engine::mailbox_counts_of`): the unread count (rule 5, `Mailbox::unread_count`), or the all-time total (`Mailbox::total_count`: IMAP's `STATUS MESSAGES`, JMAP's `totalEmails`, Graph's `totalItemCount`, Gmail's `messagesTotal` from `users.labels.get`) against the messages the device holds of the folder. The total is what catches older **read** mail, which leaves the unread counts equal. The device's own count costs the folder's size, so it is taken after the rows are shown and kept until the folder's mail changes: a folder not counted yet carries no notice beside its rows, and a count that a sync has made out of date stands, against the server's counts of the same moment, until the next one replaces it. A folder whose provider reports no count (Gmail's synthetic Archive, or a label whose count could not be read on that pass) says it on an empty list only, and a count mismatch the window did not cause (a server count that includes mail the device never lists) offers a fetch that finds nothing. A client draws it in the empty state and, when there are rows, as a notice at the end of the list, with **Fetch older messages** (`Intent::FetchOlderMessages`: this folder only) beside **Change sync depth** (the account). One press holds the folder one step further back, along the sync-depth picker's own options (3, 6, 9, 12, 24 months, then all mail), and refreshes it through the folder's own connection, waiting out a sync that holds it. For IMAP and Graph that connection is the folder alone; JMAP and Gmail serve every folder from one account-wide mail scope, so for them it is that one scope, and only this folder is deepened either way. The account's depth is not changed. A refresh that never looked at the server (offline, no connection to the folder, still held after the retries, an error) puts the folder's depth back, so the notice stays true and the press can be made again; one that looked and found nothing new keeps it. While that sync runs the notice stays up, and the button spins and cannot be pressed again (`MoreOnServer::fetching`); the list does not go blank, even though a running sync otherwise holds back what a folder says about itself (rule 20). The unified inbox and an account's all-mail view carry none: no one folder is theirs to hold further back. Gmail's synthetic Archive (`ALL_MAIL`) carries the notice without the fetch action (`MoreOnServer::can_fetch_older`), since Gmail deepens by label and it is none. | A folder is one fetch away from its older mail, and the account's depth is the wrong lever for that: it widens every folder, and an archive of years would pull in the whole mailbox to show one. The engine holds a mailbox further back without clearing a cursor (`MailboxWindows::deepen`) and a later depth reduction keeps what that window admits, so the setting persists per account and folder (`Preferences::deeper_folders`) until the account's depth reaches it, the account or folder goes, or the folder is held in full. A step of one option keeps each press small, and "all mail" ends the ladder. Without it a list emptied by archiving left a badge counting mail no row could show, and the only route to it was a setting that moves every folder at once. |
| 37 | **A count that moves changes the badge, not the row.** Where a client builds the pane's rows by hand (Linux), a snapshot that differs from the last only in unread counts (a folder's, or the unified Inbox's) sets the badges of the rows already on screen, and a badge at zero is hidden, not removed. The pane is drawn again only when what a row *is* changes: an account or folder added, removed, renamed or moved, a tree opened or shut, a notice mark, the Outbox row appearing, going away or counting a different number of queued messages. | A sync reports counts often, and a pane of sixty folders took about 60 ms to build again for each, with the mail list waiting behind it. Rule 5's counts are the field that moves most and changes no row's text, so they are the one a pane must not pay a rebuild for. |
| 39 | **The number of messages or conversations beside a list is shown only once it was counted** (`MailboxListSnapshot::total_is_exact`), and is left out until then: no other wording, no placeholder. The core decides it: it is counted when the whole list has been read, and for a flat list when its folder, or what its filter keeps, has been. A threaded list longer than one load has no number until its end has been read, as the store cannot count conversations. A count that a sync has made out of date is shown until the next one replaces it, as the rows are. | `total` alone answers whether there is more, and before the count it is only one more than what was read: "18 conversations" over a folder of thousands is a number nobody counted. Taking an earlier count away at every sync would have the number come and go. |

## Changing the tree

A folder is made, renamed, moved and deleted from the pane, and mail is filed by dropping it on
one. Every change goes through the engine's outbox (`Engine::edit_mailbox`), so the rules below
hold offline as well as on.

| # | Rule | Why |
|---|---|---|
| 22 | **A row offers what the core says it may, and nothing else.** `FolderRow::editable` offers Rename, Move to… and Delete, and lets the row be dragged; `accepts_folders` offers New folder on it, lists it under Move to… and takes a dropped folder, and is never set where the server says the folder cannot hold one (`Mailbox::accepts_children`: a Gmail system label such as the Inbox, an IMAP `\Noinferiors` folder); `accepts_messages` takes dropped mail, and is never set on a folder that only holds folders (`Mailbox::selectable`: an IMAP `\Noselect` level such as Gmail's `[Gmail]`); `AccountFolderRow::manages_folders` offers New folder on the **account** row and takes a folder dropped there, which moves it to the top of the tree. A client decides no eligibility of its own, and the core ignores a change the row did not offer. | Role folders are the app's to name and place (rules 12 and 19), Junk takes mail through a report and never a move ([`reporting.md`](reporting.md)), and whether an account can change its tree at all is its provider's capability. Offering a place the server refuses only teaches the user to distrust the menu. Four clients each deciding would be four answers. |
| 23 | **The row menu** is the platform's own context menu (right click, long press, the menu key): New folder, Rename…, Move to…, Delete…, each only where rule 22 allows; on an account row, New folder alone. A menu with nothing in it is not offered. Its items are drawn from the start edge ([`row-actions.md`](row-actions.md), rule 12). | Every folder action is on the row it acts on, in the place each platform's users already look for one. |
| 24 | **Moving has two routes: dragging, and Move to….** A folder is dragged onto a folder or onto its account's row; a message, or the selection it belongs to, onto a folder. Neither crosses accounts. Move to… offers the account's folders that `accepts_folders`, with **Top level** first, and leaves out the folder itself, everything inside it and the folder it already sits in; for a folder already at the top, Top level is drawn but does not respond. A **message's** row menu offers **Move to folder…**, for the row or the selection it belongs to ([`list-selection.md`](list-selection.md), rule 12): it offers the folders of that one account that `accepts_messages`, with no Top level, and leaves out the folder the list is showing. It is not offered for a selection that spans accounts, nor when no folder is left to offer, and the core moves nothing into a folder whose row does not take mail. **Both pickers draw the tree as the pane does**: in its order, each folder by its own name beside its role's icon ([`icons.md`](icons.md)), indented by its `depth`, with every folder open whatever the pane has shut. Top level is drawn with the account's icon and the folders one step inside it. A folder that is not a destination is left out unless a folder inside it is one; then it is drawn dimmed and does not respond. Each row's accessible name is its path, each folder in it named as the pane names it. | A drag reaches neither a keyboard nor a screen reader, and on a phone the drawer covers the list the drag would start from. The menu is the route that works everywhere. A picker shaped like the pane is found in the place the user already knows; a list of paths is read rather than recognised, and a dimmed parent keeps a destination where the pane has it. |
| 25 | **A name is checked while it is typed** (`MailcalApp::check_folder_name`), and the dialog's confirm button is enabled only on `Valid`. Every other answer has a line of its own (`folder_name_*`), shown under the field. | A server's refusal after the dialog has closed is the worst place to learn a name was taken, and it arrives after the user has moved on. |
| 26 | **Delete puts the folder in Trash, with its subfolders and their mail; deleting it again, from inside Trash, removes it for good. A label of the account is no folder of mail: Delete removes it, and the labels inside it, from every message, and the mail stays.** A client confirms each and words the question by `FolderRow::delete`: `Trash` is `folder_delete_*`, `Permanent` (the folder is inside Trash) is `folder_delete_permanent_*`, and `Label` is `label_delete_*`, never the folder's "messages go to Trash". A label is a row of an account whose folders are its labels (`LabelSupport::axis` is `Mailbox`: Gmail) and that has no role. A message filed under it and nowhere else is then in the account's Archive ([`labels.md`](labels.md) rule 2). | One mistaken click must not lose a folder of mail, the shape a message delete already has. A label is not a place mail lives: a Gmail message under it is also in All Mail, and sending it to Trash on account of a label that was only a name for it would lose mail the person never meant to delete. One delete reaches the label and the labels inside it (the engine's `MailboxChange::Delete`), as the rest of the pane's delete does for a folder's subfolders; Settings → Labels removes one label alone ([`labels.md`](labels.md) rule 17). |
| 27 | **A change is drawn at once, and marked while it waits.** Until the server has it the row is `pending`: drawn as waiting (dimmed, with `folder_pending` as its tooltip and accessible description), and it offers no change, no drop and no New folder. The same holds for every folder inside it. | A folder the user made should be there when they look, network or not. A key the server has not confirmed may still move (an IMAP rename re-keys the whole branch), so nothing may be built on it yet. |
| 28 | **A queued change is never applied over a change made elsewhere.** The engine reads the folder list before it sends anything and refuses a change whose folder has been renamed, moved or removed since the user saw it. The refusal stands as a notice ([`notices.md`](notices.md); `notice_folder_changed` or `notice_folder_refused`), raised from `MailboxListSnapshot::folder_notice`, until the user closes it (`NoticeIntent::Dismiss`, or `FolderIntent::DismissNotice` where a client does not draw notices yet) or makes another change, and the tree shows what the server has. A change that waits behind an older one is queued, never refused. One whose answer was lost says it may have been made (`notice_folder_unconfirmed`), is not repeated, and the folder list is read again. | Last-writer-wins on a folder silently undoes someone's work. The user asked for the change, so they are told when it did not happen, and why. |
| 29 | **A folder that is open follows its change.** Renamed or moved, the list stays on it under its new key; trashed or deleted, the list opens its account's mailbox. | An open folder the server no longer has is a list of nothing with a header that names nothing. |

## Where each rule lives

Rules 12 and 13 are client-side by construction: the core has no locale (`AGENTS.md` →
"Localisation is client-side"), so it emits the **role** and each client maps it to a word from its
own catalog: `FolderLabel.For` (Windows), `folderLabel(role:name:)` (Apple), `folderLabel`
(Android), `folder_pane::folder_label` (Linux), over `folder_inbox` … `folder_trash` and
`folder_important`. Because a
folder is named in more than one screen, each of those is a single function every site calls,
rather than a `switch` per screen. The header half of rule 13 is the same shape and is tested as
one: `listTitle` (Apple), `folder_pane::header_title` (Linux), `FolderLabel.Unified` behind
`MailboxModel.CurrentFolderName` (Windows).

**A renamed special folder takes the app's word anyway.** Someone whose Archive is called
"Archief 2024" on the server sees "Archive". That is deliberate and matches Outlook, Apple Mail and
Thunderbird (a special folder's identity is its role), but it *is* a trade, and the place it would
bite is a provider that mis-tags an ordinary folder with a role.

Rule 14 is core-side in the strongest sense: `Intent::SelectFolder` carries a `FolderRef`, an
account bound to a folder key, built once at the FFI boundary
([`reference.rs`](../crates/mailcal-app/src/reference.rs)), so a client cannot dispatch a folder
without its account, and [`Scope`](../crates/mailcal-app/src/scope.rs) cannot hold one either. The
rule is unrepresentable to break rather than merely tested against.

Rule 18 is core-side and a client gets it by rendering the snapshot: `outbox` carries the rows
in every view mode and `showing_outbox` says the list is showing them rather than mail. The two
cannot be collapsed into the existing selection fields, because `selected_account` and
`selected` are both `None` on the Outbox *and* on the unified inbox, so a client that guessed
would answer a click on the Outbox with everyone's inbox.

Rule 19 is core-side apart from the drawing. `sorted_folder_rows`
([`folders.rs`](../crates/mailcal-rules/src/folders.rs)) flattens the tree **depth-first**,
each folder immediately ahead of the folders inside it, and stamps `parent`, `depth` and
`has_children` on each row; `FolderPaneState::stamp_folders`
([`folder_pane.rs`](../crates/mailcal-app/src/folder_pane.rs)) then fills in `expanded` and
`visible` at publish time, for the reason the account rows' expansion is stamped there. So a pane
that draws a flat list skips a row where `visible` is false and indents by `depth`; it never walks
the chain of parents itself. The Windows pane is the exception and uses `parent`: its
`NavigationView` nests rows natively, so the framework draws the chevron, the indent and the
hiding, and `visible` is the one field it ignores.

Rule 30 is core-side: `sorted_folder_rows` leaves the `\All` mailbox out, and every list of an
account's folders is built from it. What each pane draws for the account's own whole mailbox is
the matrix's last column: Apple an **All Mail** row under the account (`sidebar_all_mail`), the
other three the account row itself, whose list header reads **All Mail** where the client draws
one.

Rule 31 is engine-side, because which of a provider's labels are places is protocol knowledge
(`AGENTS.md`): the Gmail adapter leaves them out of the label list and out of every message's
folders, so neither the core nor a client ever sees one, and no platform draws anything for it.

Rule 35 is core-side: the engine names the folders by role, `sorted_folder_rows` leaves a
`ServerRecords` folder out of every list of an account's folders, and `pass_syncs` leaves it out
of the account's sync, so no platform draws anything for it.

Rule 38 is core-side too: `sorted_folder_rows` keeps the first listing of an id before it orders
anything, so no platform draws a second row for it.

Rules 1, 5, 6, 7 and 9 are core-side and a client gets them by rendering the snapshot:
[`folders.rs`](../crates/mailcal-rules/src/folders.rs) projects `FolderRow` (with `unread` and
`role`) and sums `inbox_unread`; [`view.rs`](../crates/mailcal-viewmodel/src/view.rs) carries
`unified_unread`. Rules 2–4 are [`folder_pane.rs`](../crates/mailcal-app/src/folder_pane.rs) plus
`Preferences::collapsed_accounts`. Rules 8 and 10 are the client's to keep.

Rule 16's expansion is the same file and the same shape as rules 2–4, over
`Preferences::unified_collapsed`: the **shut** state is what is stored, so a group nobody has
touched stands open. It is stamped onto every snapshot at publish time (`restamp_expansion`)
rather than set by the projection, because `bool::default()` is *shut* and shut is the one value
that would hide the unified Inbox. Rule 17 is the client's: only it knows whether a row it drew
navigates.

The count reaches the core from the engine, which asks the server for it: JMAP `unreadEmails` and
Graph `unreadItemCount` ride along on the folder object; IMAP has no such field, so the folder-list
sync also asks: one round trip via `LIST … RETURN (STATUS (UNSEEN))` (RFC 5819) where the server
advertises LIST-STATUS, else one `STATUS` per mailbox.

**Rule 20 is decided in the core and only worded by the clients.** Which of the two cases a list
is in comes from `App::empty_reason`, over the **narrowest** sync depth of the accounts in view, so
the unified inbox answers the way a search horizon does: one account bounded at six months is
enough for the server to hold mail this device has not. A list whose first download is still to
come, or whose account was just added and has not had its inbox read yet (a first download that
failed or found its folders busy has not), has no rows for another reason, so it answers `None`
until it is read. Each client maps the enum to its own
catalog copy and draws it over the rows rather than in place of the list, so the surfaces around it
do not move as a folder fills: `EmptyMailboxView` (Apple), `MailboxEmpty` (Android),
`MailboxNotice` into a page of the list's stack (Linux), and `EmptyMailboxLine` behind
the `EmptyMailbox` panel (Windows). The two pure mappings that can be reached without a window are
tested as such: `EmptyMailboxLineTests.cs` and `an_empty_folder_under_a_bounded_depth_says_the_server_may_hold_more`
(`mailcal-app`), which is also what holds the depth arithmetic.

**Rule 36 is drawn where rule 20 is, and at the end of a list with rows.** The end is the list's
last local row (`rows` reaches `total`), never a page boundary, and the notice scrolls with the
rows: `MailboxNotice` and the list's footer entry (Linux, `mailbox_empty.rs`); the `EmptyMailbox`
panel and the list's `ListView.Footer`, from `MoreOnServerNotice` (Windows,
`MoreOnServerNoticeTests.cs`); `EmptyMailboxView` and `MoreOnServerFooter` as the list's last row,
untagged so it is never selected, from `MoreOnServerNotice` (Apple, `MoreOnServerNoticeTests`);
`MailboxEmpty` and the `MailboxMoreFooter` item at the end of the list (Android,
`MailboxMoreOnServerTest`).

**A folder's list is read from the folder.** The core loads the newest rows (at least 500, more
after Show more) **filed in the folder on screen**, or in each account's Inbox for the unified
view, through the engine's `mailbox_window`; only an account's all-mail reads the account's newest
rows. A quiet folder therefore lists its mail however much newer mail the rest of the account
holds, which is also what keeps the empty state above honest. The loaded rows are cached for the
view they were read for: the same accounts and the same mailboxes, so another folder reloads and
going back and forth within one view reuses them. Scrolling past them reads the next page alone,
from the last cached row on (`mailbox_page`). A list that is sorted, filtered or an account's
all-mail, or that a running sync has added to, is read from its top again. A threaded list still
completes each conversation from the store's thread index, for the rows a page added.

**A list says there is more until it has shown everything.** `total` is what is known so far, and
is greater than the rows whenever a further page can add one: a load that filled its window says
at least one more than its rows, since the store cannot count conversations and a flat folder's own
count follows the rows. Nothing waits for that count: a change is sent, a folder downloaded and the
next folder opened while it is still being taken, and the count of a folder that was left is not
taken at all. A client asks for the next page (`Intent::ShowMore`) while it has fewer rows
than the total: as the end nears, and also when the rows do not fill the pane or the total passes
them without a row being added, neither of which moves the scroller. Each step adds a row or ends
the list. A few long conversations can fill a load, so the core then reads further, twice as far
each time, until a row is added or the folder ends, and keeps that reach for as long as the list
shows. Every client does this: `mailbox_more.rs` (Linux), `MailListView.xaml.cs` (Windows),
`Mailcal.MessageList.swift` (Apple), `MailboxScreen.kt` (Android).

Rules 22 and 27 to 29 are core-side, and a client gets them by rendering the snapshot:
`stamp_folder_actions` and `with_folder_changes`
([`folder_changes.rs`](../crates/mailcal-viewmodel/src/folder_changes.rs)) stamp each row's
flags and draw the queued changes over the stored tree, which is the engine's outbox read
([`folder_tree.rs`](../crates/mailcal-app/src/mail_ops/folder_tree.rs)). Rules 23 to 26 are the
client's to draw, from one catalog: `folder_action_*`, `folder_*_title`, `folder_name_*`,
`folder_delete_*`; a refused change is the `FolderChangeRefused` notice's words. The end-to-end cases, offline and on, are
`tests_folder_ops.rs` (`mailcal-app`).

Rule 33 is core-side: `App::sync_account_pass`
([`sync_account.rs`](../crates/mailcal-app/src/sync_account.rs)) runs the pass beside a redraw that
waits for the engine's `account_sync_started`, and `App::redraw_if_folders_moved`
([`folder_pane_snapshot.rs`](../crates/mailcal-app/src/folder_pane_snapshot.rs)) compares each row's
key, name and parent with what the pane shows. A sync's mid-pass republishes carry the pane over
from the last full rebuild, which is why the redraw is needed. The cases are
`tests_folder_pane_live.rs` (`mailcal-app`).

## Per-platform

| Platform | Tree source | Expansion control | Badge | Role icons | Resizable | Opens with its account | Semantic primary action | All Accounts group (16, 17) | Folders inside folders (19) | Pinned destinations (21) | The account's All Mail (30) | Account's folders in its columns (32) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Windows | `account_folders` → `SidebarTree.Reconcile` | `NavigationViewItem.IsExpanded`, two-way → `Intent.SetAccountExpanded` | accent `TextBlock`, trailing | Segoe Fluent (`MainWindow.Sidebar.cs`, `RoleGlyph`) | ✅ `SidebarSplitter` → `OpenPaneLength`, persisted (`PaneLayoutStore`) | `MailboxModel.SelectFolder` ← `SidebarItem.OwnerAccountId` | `NavigationViewItem.Invoke` | ✅ `SidebarTree` group row, `SelectsOnInvoked="False"` → `Intent.SetUnifiedExpanded` | ✅ natively nested: `SidebarItem.Children` off `parent`, the framework's own chevron and indent step | ✅ `FooterItems` (Mail, Calendar, Contacts) beside the framework's own Settings gear, in the `NavigationView` pane footer; in mail the open folder's row is lit, a `NavigationView` having one selection | the account row; header `L10n.SidebarAllMail` | ✅ `SidebarAccountColumns.Apply`: a leading disclosure column on every row, the presenter's chevron moved into it, and one level off a folder's indent (`Views/SidebarAccountColumns.cs`); account and All Accounts rows SemiBold |
| macOS | `model.accountFolders` → `sidebarList` | chevron `Button` → `setAccountExpanded` | accent `Text`, trailing | SF Symbols (`Mailcal.Sidebar.swift`, `folderIcon`) | ✅ 220–320 pt: the `HSplitView` pane in `macOSLayout`, autosaved by AppKit (`SplitViewAutosave`) | `selectFolder(in:key:)` | SwiftUI `Button` | ✅ `allAccountsGroup` → `setUnifiedExpanded` | ✅ flat list, `visible` + `depth` × `indentWidth`, `folderDisclosure` | ✅ `sidebarDestinations`, a bottom `safeAreaInset` on the list (`Mailcal.SidebarDestinations.swift`) | an All Mail row under the account, `sidebar_all_mail` | ✅ `paneRowShift`, `chromeLeading` (`Mailcal.PaneAlignment.swift`) |
| iPadOS | `model.accountFolders` → `sidebarList` | chevron `Button` → `setAccountExpanded` | accent `Text`, trailing | SF Symbols | n/a: fixed column, per the platform | `selectFolder(in:key:)` | SwiftUI `Button` | ✅ the same pane | ✅ the same pane | ✅ the same bar | the same pane | ✅ the same pane, no window controls to line up on |
| iOS (iPhone) | `model.accountFolders` → `sidebarList` in a drawer | chevron `Button` → `setAccountExpanded` | accent `Text`, trailing | SF Symbols | n/a: a drawer is not resizable | `selectFolder(in:key:)` | SwiftUI `Button` | ✅ the same pane | ✅ the same pane | ✅ the same bar, carrying Settings alone: Calendar and Contacts are tabs | the same pane | ✅ the same pane |
| Android | `accountFolders` → `FolderDrawerScaffold` | chevron `IconButton` → `Intent.SetAccountExpanded` | `NavigationDrawerItem` badge slot | Material Symbols (`FolderDrawer.kt`, `folderIcon`) | n/a: a modal drawer is not resizable | `FolderDrawer.kt`, off the row's own account | `NavigationDrawerItem` click semantics | ⬜ still one flat "All Inboxes" row | ✅ flat list, `visible` + `depth` × `FOLDER_INDENT`, `FolderDisclosure` in the icon slot | — the drawer carries no destination: Settings is in the app bar, Calendar and Contacts are tabs | the account row; no list header | n/a: a phone's drawer |
| Linux | `account_folders` → `folder_pane::render` | chevron `GtkButton` → `Intent::SetAccountExpanded` | accent `GtkLabel` pill, trailing | symbolic icons (`folder_pane_rows.rs`, `role_icon`): Adwaita's, except the bundled inbox and archive it has none of | ✅ 200–560 px: the `GtkPaned`, persisted (`HostPreferences::folder_pane_width`) | `activate_sidebar` → `SidebarTarget::Folder` | row-named `GtkButton` as the row's leading icon, also the `AdwActionRow` activatable widget | ✅ `SidebarTarget::UnifiedGroup` → `Intent::SetUnifiedExpanded` | ✅ flat list, `visible` + `margin_start` × `TREE_STEP`, `folder_chevron` | ✅ `DestinationBar`, the `AdwToolbarView`'s bottom bar (`shell_sidebar.rs`) | the account row; header `folder_names::header_title` | ✅ a disclosure column leading every row (a chevron or `disclosure_slot`, one `GtkSizeGroup`), `margin_start` × `TREE_STEP` per level inside a folder only, the account and All Accounts rows semibold (`folder_pane_rows.rs`) |

Rules 22 to 28, per platform:

| Platform | Row menu (23) | Name dialog (25) | Move to… (24) | Delete confirm (26) | Pending (27) | Notice (28) | Folder drag (24) | Message drag (24) | Move to folder… (24) |
|---|---|---|---|---|---|---|---|---|---|
| Windows | `MenuFlyout` from the pane's `ContextRequested` (`MainWindow.Folders.cs`) | `ContentDialog`, live `check_folder_name` (`FolderDialogs`) | `ContentDialog` tree in the pane's glyphs (`FolderDialogs.Move.cs`) | `DialogHelper.ConfirmAsync` | opacity 0.5, tooltip and `HelpText` | closable `InfoBar` | ✅ `CanDrag`, the `NavigationView`'s `DragOver`/`Drop` | ✅ `ListView.CanDragItems` (`MailListView.Drag.cs`) | `MenuFlyoutItem` on the flat and conversation row menus, shown on `Opening`, into the same tree (`MailListView.MoveToFolder.cs`) |
| macOS | `.contextMenu` (`Mailcal.FolderActions.swift`) | `FolderNameSheet` | `MoveSheet`, the pane's symbols and indent | `.alert` | opacity 0.5, `.help`, `accessibilityValue` | banner with Close | ✅ `.draggable` / `.dropDestination` | ✅ the selection, or the row | the flat and conversation rows' `.contextMenu` → `MoveSheet` |
| iPadOS | the same | the same | the same | the same | the same | the same | ✅ with a reading pane | ✅ with a reading pane | the same |
| iOS (iPhone) | the same, by long press | the same | the same | the same | the same | the same | — | — | the same, by long press |
| Android | long press, `DropdownMenu` (`FolderRowMenu.kt`); each item also an accessibility action | `AlertDialog`, live `checkFolderName` | `MoveTargetDialog`, the drawer's icons and indent | worded by `FolderRow.delete` (`deleteCopy`) | half opacity, state description | the notice card, with Close | — | — | the flat and conversation rows' ⋮ menu, for the row or the selection it belongs to (`RowMenuButton`, `MessageFiling`, `MoveTargetDialog`) |
| Linux | right click, long press, Menu or Shift+F10 → `GtkPopover` (`folder_menu.rs`) | modal with live `check_folder_name` (`folder_dialogs.rs`) | modal `boxed-list` tree in the pane's icons and indent (`folder_picker.rs`) | worded by `FolderRow::delete`, destructive in Trash and for a label | `dim-label`, tooltip, accessible description | the notice banner, with Close | ✅ `DragSource`/`DropTarget`, a process-local boxed payload (`folder_drag.rs`) | ✅ flat and conversation rows | the row popover on flat and conversation rows, from ⋯, right click, long press or Menu/Shift+F10, into the same tree (`message_move.rs`) |

Rule 26's label confirmation (`FolderRow::delete` is `Label`), per platform:

| Platform | Label delete confirm (26) |
|---|---|
| Windows | ✅ `FolderActions.Delete` by `FolderDelete` |
| macOS | ✅ `folderDeleteCopy`, by `FolderRow.delete` (`FolderManagement.swift`) |
| iPadOS | ✅ the same |
| iOS (iPhone) | ✅ the same |
| Android | ✅ |
| Linux | ✅ |

Until a client words it, its dialog asks the folder question for a Gmail label, which is false: the
label goes and the mail stays.

Rule 39's number, per platform. In the Outbox, which lists no stored mail, Linux and the Mac say how
many messages wait there instead, and Windows says nothing:

| Platform | The list's number (39) |
|---|---|
| Windows | ✅ the status line under the list (`MailboxModel.MailCountText`) |
| macOS | ✅ the status line under the list (`footer`, `Mailcal.Detail.swift`) |
| iOS, iPadOS | n/a: shows no number |
| Android | n/a: shows no number |
| Linux | ✅ the list header's subtitle (`list_count`, `ui/model.rs`) |

The decisions behind each column (which items a row offers, the two Move to lists, which drops
are taken, the line a name check shows, the delete wording) are plain code in every client and
tested without a window: `FolderActionsTests.cs`, `FolderManagementTests.swift`,
`FolderEditingTest.kt`, `folder_actions_tests.rs` and `message_move_tests.rs`. Neither phone
drags: its drawer covers the list, so it moves a folder through Move to… and a message through
Move to folder….

The iPhone draws the same pane as the desktop, in a drawer over the whole screen (opened from the
toolbar or a drag off the leading edge). Calendar and Contacts are **not** on it there: they are
tab-bar destinations on a phone, and listing them in both places would be two routes to one screen
with one of them behind a gesture. Settings stays on the pane on every platform: it has no tab, and
it must not be something a user has to remember a gesture to find. Wherever they are on the pane,
rule 21 pins them under it.

Rule 14 has a test at the layer every client shares:
`a_folder_opens_in_the_account_it_names_whatever_was_selected` (`mailcal-app`) opens the same
`archive` key in two accounts from the unified list and asserts each one's own mail. Every count,
name and icon is unit-tested rather than trusted: `folders_and_accounts.rs`
(`mailcal-viewmodel`), `SidebarTreeTests.cs` (Windows), `FolderDrawerTest.kt` (Android),
`FolderPaneTests.swift` (Apple), `folder_pane_tests.rs` (Linux), and `folder_pane.rs`'s own tests
for the persistence. Name a
role-bearing folder in a fixture and the app renames it: assert the app's word, or use a folder
with no role, or the assertion is one that cannot fail. The Windows pane's rendered shape (that each row
carries a name a screen reader can read, that the badge reads as a sentence, that a shut account
takes its folders off screen, and that clicking a folder opens **that** folder) is
`FolderPaneTests.cs`, because none of it is visible to an assembly that cannot link WinUI. Rule 14
is the reason the last of those is there: a unit test can see that a row knows its account, and only
a running window can see that the mail list then changes.

**The resize drag itself is not automatable on Windows.** Synthetic pointer input (`mouse_event`
*and* `SendInput`) does not reach this client's WinUI content: the list|reading splitter that has
shipped for months is exactly as undrivable, which is what rules out the handler. The clamp is
therefore split into `SidebarWidth` (WinUI-free, and covered by `SidebarWidthTests.cs`) and the
gesture needs a real mouse.

## Known gaps

- **Move to… is offered on a top-level folder that has nowhere to go.** When every other folder of
  the account refuses subfolders, the folder's only place is the one it is in, so the picker opens
  with no row to choose, on every platform. The row menu offers Move to… from `editable` alone and
  does not yet ask the picker, as Move to folder… does.
- **On Windows, a folder two levels below its account does not appear until its parent is shut and
  reopened.** A `NavigationViewItem` realises the rows inside it at the moment it is told it is
  open, and it can only realise the ones it is already holding, so a row opened before its own
  children are attached keeps them hidden under a chevron that already points open. The pane now
  attaches each tree before opening the row and opens it on the layout pass after that, and it
  shuts an account row rather than emptying it when mail is not the destination, which between them
  cover the first two levels and the return from the calendar. A third level, a subfolder's own
  subfolder, is realised by the pass its parent's opening triggers and so is still absent when that
  pass runs. Everything is there and reachable, one click on the parent away; nothing is lost and
  no count is wrong. The other four panes draw a flat list from `visible` and cannot meet this.
  [`docs/client-traps.md`](client-traps.md) carries the mechanism and the oracle, and
  [issue 132](https://github.com/allodia-eu/mail-calendar/issues/132) the two routes not yet taken.

- **A folder that only holds other folders opens like any other.** Neither a pass nor the open
  syncs it, so nothing fails, and its list says it holds no mail (`EmptyReason::NoMail`) rather
  than offering the sync depth. Making its row open and shut its tree instead, as rule 17 does
  for the group, needs `FolderRow` to say which rows are containers and every pane to read it.
- **The count refreshes with the folder-list sync, not instantly.** Reading a message updates the
  badge when the sync that follows the action lands, the same moment the row's own unread dot
  clears, so the two never disagree on screen. There is no optimistic local delta.
- **The selected account and folder are still not persisted.** Every launch opens on the unified
  Inbox, with the trees restored. Only expansion survives a restart; where you *were* does not.
- **Rules 16 and 17 are not on Android.** It still draws the unified list as one flat row named
  from `sidebar_all_inboxes` ("All Inboxes"), and its list header still names it the same way.
  Nothing in the core is missing: `unified_expanded` is in every snapshot,
  `Intent::SetUnifiedExpanded` is in the FFI enum, and `sidebar_all_accounts` is in every catalog
  locale, so it is a drawer change and a header change in its own toolkit.
- **A renamed folder forgets whether it was shut, on IMAP.** Expansion is stored per folder key
  (rule 19), and an IMAP rename or move gives the folder, and every folder inside it, a new key,
  so the branch opens again. JMAP, Graph and Gmail keep their keys and are unaffected.
- **Dragging onto the pane is not automatable on Windows**: synthetic pointer input does not
  reach WinUI content (the resize drag above is the same trap), so the drop rules are pinned in
  `FolderActionsTests.cs` and the gesture itself needs a real mouse.
- **A change the server throttles waits for the next sync.** It stays pending until a sync pass
  drains the outbox (the account's poll, or a pull-to-refresh): nothing retries a queued write
  when the server's stated wait ends. Every queued mail write shares this; it is not the tree's.
- **Nothing is undone from the notice.** A refused change says so and the tree shows the
  server's copy; redoing the change is the user's, from the row menu.
- **The Graph folder writes have not yet run against a real mailbox.** They are built to the
  documented request shapes and pass offline; their live suite exists in the engine and waits for
  a test account (`providers.md` there). Gmail's have run from the iOS client against a real
  account: a folder made, renamed, moved and deleted, and a move under the Inbox refused by Gmail
  and said on the pane. The engine's own Gmail live suite has not.
- **The group has one child.** A unified Sent, Drafts and Archive are what rule 16's shape is for,
  and none of them exists: the core's unified scope reaches every account's **Inbox** only
  ([`scope.rs`](../crates/mailcal-app/src/scope.rs)), so a second child would need a scope to
  select before it needed a row to sit on.

## Enforcement

When you change the folder pane on any client:

1. Render `account_folders`, not `folders`, and take expansion from `AccountRow::expanded`. A
   client that stores its own has broken rules 2 and 3 in a way that looks perfectly fine until it
   is restarted.
2. Hide the badge at zero (rule 6) and keep the account rows bare (rule 8), the All Accounts row
   included: its count belongs on the Inbox row beneath it.
3. Map icons from the role (rule 9) in that platform's own icon set (rule 10), and **look at
   them**. A private-use codepoint that does not exist renders as an invisible glyph or a tofu box,
   and the pane keeps drawing as though nothing happened. A *named* icon fails the same way: GTK
   draws the broken-image icon for a name the theme lacks, and Adwaita (the theme the GNOME
   runtime provides, so the one the Flatpak runs against) has no inbox and no archive glyph,
   while the Ubuntu desktop this would be written on has both. Assert the name resolves.
4. **Identify a row by its account *and* its folder key.** A folder key is unique only within its
   account, every provider calls its inbox `inbox`, so a pane holding every account's tree holds
   several rows with the same key. A framework that keys rows by identity then treats them as one
   row: on macOS the second account's Inbox drew the *first* account's unread count, with the right
   folders under the right accounts and nothing else out of place. Android composes
   `folder-<account>-<key>`, Apple `SidebarFolder.id`, Windows nests children under the account.
   The row must carry its account for **opening** it too (rule 14): that half used to fail
   silently: the pane looked right and the click did nothing.
5. **Make the whole row the target, not the words on it.** The count sits at the trailing edge with
   space between, and on a wide pane most of a row is that space. A layout gap is not automatically
   hit-testable (a SwiftUI `Spacer` is not); clicks landed on nothing until the row got an explicit
   content shape.
6. **Do not give the All Accounts row a destination** (rule 17). It reads as one more account row,
   and an account row navigates; this one would have to claim a scope the core has no `Scope` for,
   and the Inbox child under it is already that click.
7. **Draw the tree from the fields, never from the names.** Skip a row whose `visible` is false,
   indent by `depth`, and draw a disclosure control only where `has_children` is true. Every
   adapter names a folder by its own name alone, so a pane that ignored these would put two rows
   called `2024` in one list with nothing saying which Archive each is in. And **count the same
   rows you drew**: a selection index computed over the whole list and a pane drawn from the
   visible subset are two orderings that have to agree, which is what put the highlight on the
   wrong row the last time this pane held two.
8. **Draw the trees while mail is on screen, and let only the highlight follow it**
   (rules 1 and 2); while the calendar is, draw the calendar pane in their place
   ([`calendar-pane.md`](calendar-pane.md)), and on a desktop while contacts are, the contacts pane
   ([`contacts-pane.md`](contacts-pane.md)); a screen without one keeps the trees. Gating the rows on "mail is showing" looks tidy and
   takes the unified Inbox off the pane the moment the user opens contacts, leaving no way back to
   it but a folder in some account. What the destination *does* decide is which row is lit: a
   folder highlighted beside a lit Contacts claims two surfaces at once.
9. Apply the change to **every** platform that ships a folder pane, update the matrix above, and
   record any shortfall under Known gaps rather than leaving it silent.
