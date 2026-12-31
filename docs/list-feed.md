# The list feed: a window, then changes

A second way for a client to have the mail list and the folder pane: the rows once, and after that
only what to do to them. It is off in every core that ships, and there every client draws the
mailbox-list snapshot ([`architecture.md`](architecture.md), "The reactive loop"). Which clients can
draw from it when a development core offers it: "Platforms" below.

The code is [`list_feed`](../crates/mailcal-app/src/list_feed.rs) in the core,
[`list_changes`](../crates/mailcal-viewmodel/src/list_changes.rs) in the view-models and
[`app_list_feed`](../crates/mailcal-bindings/src/app_list_feed.rs) in the bindings.

## What a client does

It asks `MailcalApp::list_feed()` once. `None` means this core offers no feed, and the client draws
the snapshot. Otherwise it gets a `ListFeed` and calls `next(seen)` on it again and again, one call at
a time, on a task of its own, never on the UI thread ([`waiting.md`](waiting.md)). `seen` holds the
revisions of the list and of the pane it has. The call returns once either is no longer the newest.

`next` is asynchronous and holds no thread while it waits. A client may stop waiting at any moment:

- `ListFeed::stop()` ends the wait under way and every later one. `next` then returns `None`, which
  is the end of the loop.
- The end of the core does the same.
- Cancelling the coroutine is enough in Kotlin, as dropping the future is in Rust. In Swift and C#
  cancelling the task leaves `next` waiting, so a client there calls `stop()`.

After a stop, a new `list_feed()` goes on from the same `seen`. Revisions belong to one core: a
client starts every core with a `seen` that holds none.

| In the answer | What the client does |
|---|---|
| `list: Window` | Takes these rows in the place of all it holds. |
| `list: Changes` | Applies `ops` one after another to the window it holds. |
| `list: Elsewhere` | Draws the mailbox-list snapshot: this list is not fed. |
| `list` absent | Keeps its rows. |
| `name` | In every answer: the list that `list`, `more` and `empty_reason` are about, in the snapshot's own fields: `selected_account`, `selected`, `showing_outbox` and `mode`. See rule 11. |
| `more` | In every answer: whether rows follow the last one. The client asks for them with `Intent::ShowMore`. |
| `empty_reason` | In every answer: why the list has no rows, as the snapshot's `empty_reason` says it. Absent while it has rows, while its folder was not looked at yet, and for `Elsewhere`. |
| `pane` | Takes it in the place of the pane it holds. |

Opening a folder, changing the grouping and asking for more rows are the intents they always were.

## The rules

1. **Changes fit one window.** `Changes::base` is the revision they apply to and `revision` the one
   they make. A revision never names two windows.
2. **A client that does not hold `base` asks for everything.** It passes `None` for the list and gets
   a `Window`. The core does the same when `seen` is not the window it handed out last, so an update
   that was lost on the way is never built upon.
3. **Another list is another window**, also the same folder opened again: it starts at its top.
4. **The kind of a row is part of what it is.** A reply that makes a conversation of a single message
   is a removal and an insertion, never a replacement.
5. **Only what a client can see counts as a change.** A row that differs in a field no client is
   sent is the same row.
6. **An op counts in the list as the ops before it left it**: removals from the bottom up, then
   insertions and replacements from the top down.
7. **What stands below the last page is not added while more rows follow.** An old conversation that
   changes arrives with its page. The list never holds more rows than were asked for: new mail pushes
   the last ones off, `more` is then true, and the next page brings them back.
8. **A message that is moved, deleted or reported leaves the list at once**, also offline and across
   a restart. The engine leaves it out of what it reads, and neither the core nor a client hides a
   row of a fed list. It leaves the folders the change takes it out of and stays in the others: a
   Gmail message moved to Trash is still listed under a person's own label. A conversation without
   its newest message stands at the newest one left. The message is back at once when the server
   refuses. When the answer is lost it stays away until a sync has said where it is, and the change
   is not sent again. The folder it goes to shows it once a sync has brought it there.
9. **`Intent::ShowMore` is always answered in a list that is fed.** It makes a new revision, with no
   ops when no row follows, so a client may wait for that answer before it asks again.
10. **A read of the store that fails is tried again** at the next change, and after two seconds at the
    latest. Until one succeeds the client keeps the rows it has.
11. **A client applies a list update only to the list it names.** It keeps the rows it was handed
    together with their `name`, shows them while that name is the list on its screen, and takes a
    wait for a list it opened (scroll to the top, restore a place, open from a notification) as
    answered only by a `Window` of that name. An update that names another list is still taken in
    and its revision passed on: it can be ahead of the snapshot as well as behind it.
12. **A list that becomes empty says why in the same answer**, and one that is empty says so again
    when the reason changes: `Changes` without ops.
13. **Rows of one date have one order**, in the feed as in every other mail list: by account and
    then by key, both descending. The engine's pages follow each other in it
    ([`view_order`](../crates/mailcal-viewmodel/src/view_order.rs)).
14. **The pane is new when the accounts are**, whatever the mail does and also while the list cannot
    be read. It does not come at the same moment as the snapshot that has the account.

There is no total: while `more` is true nobody knows how many rows the list has, and a client shows
no number.

One folder and the unified inbox are fed, as conversations or as messages, newest first. A search, a
filter, another order, an account's all mail and the Outbox are `Elsewhere`.

The engine reports changed messages and queued removals. A photo that arrived, a label's new name,
the folder list and the server's unread counts are not among them: they reach the feed when the
snapshot is drawn again.

## Limits a client has to know

- **One caller for each list.** The core remembers one window handed out. Two callers would each be
  handed whole windows in turn, and a change wakes only one of them.
- **Only Archive on a selection leaves the snapshot as it is** in `drawn`. Archive on one row or on
  the open message, and every other removal, hide their rows in the snapshot as well.
- **A message that is in the Inbox and in the Archive at once**, which JMAP allows, is skipped by
  Archive, in the feed as in the snapshot: it stays in the Inbox.

## Platforms

What each client does when the core offers the feed. Where it is not offered, nothing differs from
the snapshot.

| | Linux | Android | macOS | iOS, iPadOS | Windows |
|---|---|---|---|---|---|
| Mail list drawn from the feed | ✅ | ✅ | ✅ | ✅ | ✅ |
| Folder pane drawn from the feed | ✅ (rule 15) | ✅ (the drawer) | ✅ | ✅ | ✅ |
| The wait ends by | dropping the future | cancelling the coroutine, then `stop()` | `stop()` | `stop()` | `stop()`, when the window closes |
| A swiped row during its undo time | — | hidden (rule 16) | hidden (rule 16) | hidden (rule 16) | hidden (rule 16) |
| The reader's place when rows arrive above | the list keeps it | the list keeps it | the list keeps it | the client holds it (rule 17) | the list keeps it |

15. **Linux draws the feed's pane only while its accounts are the snapshot's.** A link or a share
    that waits for a first account opens when the snapshot has it, which is before the pane does
    (rule 14).
16. **A swiped row is hidden while its undo can still be taken**, and until its change is under way.
    It is the one row a client hides in a fed list (rule 8): nothing was asked of the core yet.

17. **On iOS and iPadOS the client holds the reader's place** when rows arrive above it in a fed
    list: the system's list does not. A list drawn from the snapshot is left as it was.

## The switch

`MAILCAL_LIST_FEED`, read when a development core starts ([`debugging.md`](debugging.md), which also
says how to measure a first sync with it `drawn` and `off`):

- `off`, the default: nothing runs.
- `shadow`: every client draws as always. After a list reaches the screen the feed catches up, its
  rows are compared with that list's, and the counts go to the diagnostic log. This runs on the task
  that counts folders, so no rebuild and no send waits for it. A list that changes before its turn
  comes is counted as not compared.
- `drawn`: `list_feed()` gives a feed, and Archive on a selection in a list that is fed goes through
  [`archive.rs`](../crates/mailcal-app/src/mail_ops/archive.rs), which hides no row itself. The
  snapshot is still built, for the row menus, the command bar and the notices. It does not know of
  that archive's removals until the store does, so a list that is `Elsewhere` can still show them.

### Differences that are no fault

`shadow` counts these apart from the rows that differ:

- **How far a list was read.** The snapshot reads a number of messages and the feed a number of
  conversations, so with long conversations they end at different rows. Rows from the date where the
  shorter list ends are not compared, and neither are totals.
- **A removal under way.** The snapshot hides a message in every folder and forgets it at a restart;
  rule 8 is the feed's. A row of a conversation that holds such a message is counted under this name
  when it differs.
