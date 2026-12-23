# Mail search: cross-platform contract

**Scope.** What a mail search covers, in what order it shows what it found, how a client offers
to narrow or widen it, the recent searches under the field and the search form beside it. Search
runs entirely **in the core** (a full-text query per account against the local store, no
network), so the semantics below are the same on every client by construction; only the controls
are per-platform.

**Principle.** Search answers *"where is that message"*. A person looking for a message knows
roughly **when** it arrived and rarely which folder it ended up in, so search looks through **the
whole mailbox by default** and shows what it finds **newest first**.

## The rules

| # | Rule | Why |
|---|---|---|
| 1 | **Results are ordered newest first**, never by relevance. The tie-break is `(account, provider key)`, so the row sequence is total and identical across rebuilds. | A relevance order interleaves this morning's mail with a three-year-old thread and reads as no order at all. The engine's ranking still decides *which* hits are candidates; it does not decide the display order. |
| 2 | **The default scope is the current mailbox: the open account, every folder except Trash.** The unified view shows every account, so there it is every account, each without its Trash. | Outlook's default, "Current Mailbox". The folder is rarely known, but the account usually is: it is the one the person opened. A message the user threw away is not what they are looking for, and a deleted copy sitting beside the live one is noise. |
| 3 | **Trash stays reachable**: open it and narrow to the current folder (rule 4). The exclusion is a default, not a wall. | A folder you cannot search is a folder you cannot use. |
| 4 | A client offers the core's **scope menu** at the start of the field, or under it on a phone (`MailboxListSnapshot::search_scopes`), whether or not a search runs: **Current folder**, which **mirrors the mailbox list exactly** (the selected folder, the selected account's whole mailbox with Trash, or, in the unified view, every account's Inbox); **Subfolders**, that and every folder inside it; **Current mailbox** (rule 2); and **All mailboxes**, every account without Trash. The unified view offers no Current mailbox, which is All mailboxes there. | Outlook's four. The narrowing has to mean what the user sees: in the unified view "this folder" is the set of inboxes on screen, not any one folder. On screen before a search, the scope can be chosen before the first letter is typed. |
| 5 | **Leaving search restores the view it was opened from**: the same account and folder, unsearched. On a client with a system back gesture, that gesture leaves search rather than the app. | Search is a mode over the list, not a destination. |
| 6 | **Clearing the query resets the scope** to the default, in the core *and* in the client's control, as one action. | A narrowing the user can no longer see is a narrowing they will not think of: the next search would silently be smaller than it looks. |
| 7 | The scope is **session state, never persisted**. | It is a filter on one search, not a preference. |
| 8 | **A search states how far back it looked**, on the results surface, with a route to the sync-depth setting. The horizon is the **narrowest** sync depth among the accounts the scope covered. | Search reads the local store and nothing else, so it finds only what sync depth kept. Unqualified, an empty result claims *"there is no such message"* when it means *"not in the last three months"*; only the second is something the user can fix. One three-month account makes the whole answer three months old at best, so the narrowest wins. |
| 9 | **Results follow the list's grouping.** With conversations on, a match is shown as the conversation it belongs to: the row carries the **whole** thread, is labelled by the newest message that **matched**, and sorts on that message (rule 1, measured against the query). | Search is a mode over the list, not a second kind of list: a row that stands for its whole thread in the mailbox has to stand for its whole thread here, or selecting one and archiving it means two different things on two screens ([`list-selection.md`](list-selection.md)). Labelling and sorting on the match is what keeps the answer legible: a row summarised by an unrelated later reply reads as the wrong result. |
| 10 | **What is on screen answers the query as it now stands.** A search overtaken while it ran is discarded, never published; and the field is quiet for **250 ms** before the core is asked at all. | Searches run concurrently and finish out of order, by wide margins: a two-letter prefix matches half the mailbox and takes a second and a half, the finished query a tenth. Published unconditionally, the screen goes to whichever finished last, which is reliably the broadest and least useful one, and nothing corrects it until an unrelated rebuild lands. |
| 11 | **The empty field offers the recent searches**, newest first, at most eight (`MailcalApp::recent_searches`), when it is focused or pressed; typing puts them away, and picking one runs it. A search becomes recent when it is **submitted** (Enter, a recent one picked, the form's Search: `Intent::SubmitSearch`) or **one of its results is opened**; typing alone records nothing. The same words again, in any case, move to the top. | Outlook's. Typing is not searching (rule 10): recorded per keystroke, the list would fill with the prefixes of one search. A result opened is a search that found what it was for, whether or not anyone pressed Enter. |
| 12 | **Recent searches stay on the device, and each one can be removed** (`Intent::ForgetSearch`). They are kept in the preferences file (`Preferences::recent_searches`) and sent nowhere. | The words someone searched for can say as much as the mail itself ([`privacy-policy.md`](privacy-policy.md)). |
| 13 | **The search form writes ordinary search syntax.** A button at the end of the field opens Search in (rule 4), From, To, Subject, Keywords, Date (any time, today, the last 7 or 30 days, the last 12 months, counted in the display time zone) and Has files. Search writes the fields into the field as a query (`MailcalApp::search_query`) and submits it; opening the form reads the field back into it (`MailcalApp::search_form`), and whatever the fields cannot hold stays in Keywords. Several people in From or To, separated by commas, are alternatives. Each field shows its name, also while it holds text, and From and To say they take several people. | One language for both: a search built in the form can be edited in the field, remembered and picked again like a typed one. The query is parsed and written by the engine (`MailQuery`), so quoting has one owner. |
| 14 | **`from:`, `to:` and `cc:` match part of an address or of a name**: `from:dennis` finds every sender with *dennis* in the address or the name, `from:example.com` a whole domain. A whole address (`local@domain`) matches that address only. | People remember a name or a domain, rarely an address. A whole address is a precise question and gets a precise answer. |
| 15 | **A label pressed on a row or in the reading header searches for it**, within the label's account: `label:<id>` over the account's whole mailbox without Trash (rule 2's default scope), whichever folder or account was open (`MessageLabelsIntent::Search`). The engine writes the query (`MailQuery`), quoting and escaping the id so any id reads back whole. The client opens its search field showing that query, as already run, from `search_in_force()`: the client did not type it, so the core is the only one that knows it. A field follows it on every mailbox snapshot, and a search the person types is in force before `dispatch` returns, so a snapshot landing meanwhile never names the query typed over. Leaving that search restores the view it began from, as rule 5 says. | A label is a chip people press to see what else carries it. The engine reads the value of `label:` as the label's id (`keyword:x`, `category:X`, `mailbox:X`); the id is only known in its own account, so no other is searched. |

The horizon (rule 8) is `MailboxListSnapshot::search_horizon`, `None` for every list nobody
searched, so a client keys the whole line off one field. It is folded over the accounts
[`search::searched`](../crates/mailcal-viewmodel/src/search.rs) returns, the same list
the search itself iterates, so "which accounts does a search cover" has one answer and not two.
The core sends `AllTime` or a month count and never words: the sentence is assembled client-side
like every other string (`AGENTS.md` → Client conventions).

The ordering (rule 1) and the scope semantics (rules 2–4, 6) live in the core:
[`search`](../crates/mailcal-viewmodel/src/search.rs) decides which accounts and folders answer
(`searched`) and the order of what they found (`search_order`, which
[`view_rows::build_search`](../crates/mailcal-viewmodel/src/view_rows.rs) sorts by), and
`Intent::SetSearchScope` carries the choice; `search_scope_menu` decides what the menu offers. A
client that does nothing gets rules 1–3, 5–10, 12 and 14 for free; rules 4, 11 and 13 need UI, and
only to draw what the core decides. The module builds without the `engine` feature, so a host that has
no store and asks a server instead (the webmail, in a browser) decides the same scope and order
with the same code.

Rule 9 needs no client code either, and for one reason worth stating: the threaded projection
already reads `AccountMessage::in_scope` as "belongs to the list being built", so a search hands
it hits marked in scope and their conversations' other members marked out of it. Grouping,
labelling and ordering then fall out of the projection the mailbox list uses, and a client
renders whichever row kind arrives, as it already does.

Rule 10 is split between the two layers, because each half can only be enforced where it is:
the core discards a superseded list (`App::search_generation`, re-checked in `rebuild_snapshot`
before it publishes), and each client debounces its own field, since only the client knows a
keystroke happened. Neither half substitutes for the other. A debounce alone still races (two
searches 250 ms apart overlap whenever one is slow), and the guard alone leaves a word's worth
of searches competing for the same store.

## Candidates vs. results

The engine ranks each account's hits by **relevance** and caps them (`SEARCH_FETCH_LIMIT`, 500 per
account). The core treats that as a **candidate set**: it applies the scope filter, merges every
account's survivors, orders them by date, and shows the newest `SEARCH_LIMIT` (100). Search results
have no "show more": `total` equals the rows returned.

Two consequences worth knowing, both in Known gaps: a very broad query can push a *recent* match
out of an account's top-500 by relevance, and a query matching more than 100 messages shows only
the newest 100.

## Typing does not mean searching

A search is a full-text query per account plus a store read per hit: on a real five-account device
roughly a second. Every client therefore **debounces** the query, 250 ms after typing stops,
rather than dispatching per keystroke; clearing and leaving search stay immediate, being
navigation rather than a query. A debounce that runs out for text the field no longer holds asks
nothing. Dispatching per keystroke stacked seven concurrent searches to
type "monitor", each slowing the others: the same query measured ~2.0–2.5 s per rebuild stacked,
~0.86 s debounced.

The delay buys latency back; it does not decide what is shown. Which of the searches still in
flight may reach the screen is rule 10, and it is settled in the core.

## Where the field lives

Rules 1 to 8 are about what a search *answers*, and none of them moves with the box it is typed
into. What the placement has to respect is rules 2 and 4: the default scope is **a whole mailbox**
and every mailbox is one choice away, so a field that sits over the message list is a control
whose reach is wider than the column it is drawn on.

On a desktop it therefore belongs to the **window**, centred in its top row, which is Outlook's own
placement and the only surface whose centre is not a pane's. On a phone the list is the window, so
the field stays the platform's own list search (`.searchable`, a `SearchBar` on Android).

Three Apple placements depart from the other clients, each for the platform's reason:

- **On iPhone and iPad the scope menu and the form's button share a strip under the field**,
  shown once the field is pressed, rather than the system scope bar (`.searchScopes`) and a button
  in the field. The scope bar is a segmented control, which cuts four scope names short on a
  phone, and `.searchable` has no place for a button of the client's own inside the field.
- **On an iPad the scope menu waits for the first letter**, and before it the form's Search in
  (rows, not a menu) is the way to choose a scope. Opening a menu takes the focus from an empty
  field, an iPad then ends its search, and the strip leaves the screen with the menu's pick.
- **On the Mac the recent searches are a panel in the window under the field**, not a popover
  (Linux) or the field's suggestion list (Windows). A popover takes the key window, so the field
  loses the focus that keeps the recent searches up, and the toolbar's field is the app's own
  rather than `.searchable`, which has no suggestions of its own.

## Per-platform

| Platform | Newest-first order | Current mailbox by default (2) | Scope menu (4) | Back/exit restores the view | Horizon stated (8) | Grouping obeyed (9) | Clear (×) in the field | Debounced (10) | Recent searches (11, 12) | Search form (13) | Part of an address (14) | The field sits | Where |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|---|---|
| Shared core | ✅ | ✅ | ✅ (`search_scopes`, `Intent::SetSearchScope`) | ✅ | ✅ (`search_horizon`) | ✅ | n/a | ✅ (`search_generation`) | ✅ (`recent_searches`, `Intent::SubmitSearch`, `Intent::ForgetSearch`) | ✅ (`search_query`, `search_form`) | ✅ (the engine) | n/a | `crates/mailcal-viewmodel/src/search.rs`, `search_form.rs`, `crates/mailcal-app/src/snapshot_search.rs` |
| Android | ✅ | ✅ | ✅ (a chip under the field) | ✅ (incl. system back) | ✅ | ✅ | ✅ | ✅ | ✅ (over the list) | ✅ (a bottom sheet) | ✅ | over the list | `clients/android/.../SearchBar.kt`, `SearchExtras.kt` |
| macOS | ✅ | ✅ | ✅ (a `Menu` at the start of the field) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ (a panel under the field) | ✅ (a popover at its end) | ✅ | centred in the window toolbar | `clients/apple/…/Mailcal.Toolbar.swift`, `Mailcal.Search.swift`, `SearchControls.swift`, `SearchField.swift`, `SearchHorizonStrip.swift` |
| iOS/iPadOS | ✅ | ✅ | ✅ (a `Menu` on a strip under the field; on an iPad from the first letter) | ✅ | ✅ | ✅ | ✅ (`.searchable`) | ✅ | ✅ (`.searchSuggestions`) | ✅ (a sheet, its button on the same strip; each field named in its row, the hint under From and To) | ✅ | `.searchable` over the list | `clients/apple/…/Mailcal.Layout.swift`, `Mailcal.Search.swift`, `SearchControls.swift`, `SearchField.swift`, `SearchHorizonStrip.swift` |
| Windows | ✅ | ✅ | ✅ (`DropDownButton`) | ✅ | ✅ | ✅ | ✅ (`AutoSuggestBox`) | ✅ | ✅ (the `AutoSuggestBox`'s suggestions) | ✅ (a `Flyout` at its end) | ✅ | centred over the window's caption | `clients/windows/…/MainWindow.Search.cs`, `MainWindow.SearchMenus.cs`, `SearchFormPanel.xaml`, `SearchHorizonLine.cs` |
| Linux | ✅ | ✅ | ✅ (`MenuButton`) | ✅ | ✅ | ✅ | ✅ (`gtk::SearchEntry`) | ✅ | ✅ (a popover under the field) | ✅ (a popover at its end) | ✅ | centred in the window toolbar | `clients/linux/src/ui/mail_toolbar.rs`, `ui/search/` |
| MCP (`search`, `list_messages`) | ✅ | n/a (every account) | ✅ | n/a | ✅ (`sync_depth_months`) | n/a | n/a | n/a | n/a | n/a | ✅ | n/a | `crates/mailcal-mcp/src/tools/read.rs` |

Rule 9 does not apply to MCP, deliberately: that surface answers with **messages**, whatever the
user's list is set to. A caller pages it by offset and asks for one message's body by key, and a
conversation is not addressable that way. `query_search` passes `ViewMode::Flat` explicitly.

## Known gaps

- **The horizon states the sync-depth *policy*, not what has finished downloading.** While an
  account is still backfilling, "Searching the last 3 months" is what the device is *for*, and only
  becomes what it *holds* once the first pass completes. The engine could close the gap (it has the
  scope's cursor state, and `LocalCoverage::unsynced_objects` is the field for it), but its mail
  search reports every scope as complete unconditionally today
  (`store-sqlite/src/search_ops/mod.rs`, `assemble_results`), so there is nothing to read. The
  progress surface says a sync is running in the meantime (`docs/sync-progress.md`).
- **The field is in the window's top row everywhere but Android**, which is right: on a phone the
  list *is* the window, so the platform's own list search is the honest placement there.
- **A broad query can miss a recent match.** Ordering by date over a set the engine truncated by
  *relevance* means a message that ranked below an account's 500th-best can be dropped even though
  it is newer than results that are shown. Raising the cap trades latency for coverage (measured on
  a five-account device: 300 → ~0.6 s, 500 → ~0.86 s). The real fix is a **date-ordered** query in
  the engine (`search_mail` ranks by relevance only, with no sort option), which would make the
  candidate cap irrelevant, tracked as [engine issue #83](https://github.com/allodia-eu/email-calendar-sync-engine/issues/83),
  which also covers searching several accounts (or one mailbox) in a single query instead of the
  per-account loop this core runs today.
- **No pagination.** Results stop at 100 rows with no "show more", so a query matching thousands
  shows only the newest hundred and says nothing about the rest.
- **Junk/Spam is searched by default.** Deliberate (rule 2 names Trash only, matching Outlook), but
  worth revisiting if it proves noisy: Gmail excludes both.
- **Optimistically-removed messages still match.** A message just archived or deleted keeps
  appearing in results until the move lands and the store catches up; the mailbox list hides it
  immediately. Same class of staleness, opposite direction.
