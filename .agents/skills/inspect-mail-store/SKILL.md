---
name: inspect-mail-store
description: Read a client's mailcal.sqlite read-only (scripts/dev/store.sh): thread ids, headers, folder membership, sync cursors. Use when the UI and your model disagree, to place a bug in the engine or the client before changing code.
---

# inspect-mail-store: ask the store, not the UI

The clients render a projection of what the engine wrote to `mailcal.sqlite`. When the screen looks
wrong, read the store **before** reading Rust: it says in seconds whether the engine persisted bad
data or the view-model renders good data badly.

## Commands

| Command | What it does |
|---|---|
| `scripts/dev/store.sh path` | Resolve and print the database path. |
| `scripts/dev/store.sh tables` | List the tables. |
| `scripts/dev/store.sh schema <table>` | Columns of one table. |
| `scripts/dev/store.sh sql "<SELECT …>"` | A read-only query; anything but `SELECT`/`WITH`/`PRAGMA`/`EXPLAIN` is refused. |
| `scripts/dev/store.sh threads [subject-substring]` | Per message its `thread_id`, own `Message-ID` and referenced ids, plus a `SPLIT` section. |

Flags: `--platform windows|macos|linux|android|iphone|ipad` (default: the host) and
`--store real|dev|dev-imap` (default: `real`). Each dev account has a store of its own, so
`--store dev` is the harness mailbox, never your own mail.

- **Read-only by construction.** Each command copies the main file **with `-wal` and `-shm`** (a
  running app keeps recent commits in the WAL; the main file alone can be hours stale), opens the
  copy `mode=ro` and deletes it on exit, so it is safe against a live app. ⚠️ Never point `sqlite3`
  at the real file: a stray write, or a WAL checkpoint, corrupts the app's view of its store.
- ⚠️ **Privacy.** `--store real` is the developer's mailbox. `threads` prints headers only; `sql`
  prints whatever you ask for, so read the output before pasting it into an issue, a PR or a
  commit. Prefer `--store dev` on the harness (**mail-harness** skill) when the bug reproduces there.

## Layout

| Table | Holds |
|---|---|
| `object` | One row per synced object; `payload` is the JSON-serialised `Message`/`Event` (envelope, headers, flags). |
| `mail_index` | The projected mail row: `thread_id`, `date_utc`, `has_attachment`, keyed by `(scope_key, provider_key)`. |
| `membership` | Which mailbox or folder each object belongs to. |
| `sync_scope` | Per-scope sync cursors. |
| `pending_op` | The durable outbox (queued sends, flag changes). |
| `pending_op_payload` | What a queued op sends, keyed by `op_id`; only while it can still be sent, so a settled op has none. |

A message's identity is `(scope_key, provider_key)`; `scope_key` embeds the account and folder.

## Example: a conversation split into several rows

```
scripts/dev/store.sh threads "build failed"
```

```
9 message(s) in 3 thread(s):
    7  …/comments/1000001@forge.example
    1  …/comments/1000002@forge.example
    1  …/comments/1000003@forge.example

SPLIT: these referenced ids appear in more than one thread -
the derivation pass never saw those messages together (engine-sync::threading).
  …/discussions/2001@forge.example  ->  3 threads
```

The clients group a row by `(account, thread_id)` (`mailcal-viewmodel::view_rows::build_threaded`),
so different `thread_id`s cannot render as one conversation: the bug is in the engine's thread
derivation, and `SPLIT` names the id that should have united them. The general move: read the field
the UI depends on from the store; if the UI renders it faithfully, stop looking at the client.

## When to reach for it

- One row where a conversation belongs, or the reverse: `threads`.
- A message in the wrong folder, or in none: `membership`.
- Refresh downloads everything again: `sync_scope` cursors.
- A wrong date, attachment flag or subject: `mail_index` against `object.payload`.
- Before adding a `log::info!` to learn what the core stored.

## Gotchas

- **No `sqlite3.exe` on Windows**: the script falls back to Python's `sqlite3` module by itself.
- **Android needs a debuggable build**: the store is read through
  `adb exec-out run-as eu.allodia.mailcal`, which a release build refuses.
- **A dev store exists only once that account has run.** `dev` and `dev-imap` are separate
  databases, created on the first boot of `MAILCAL_DEV_ACCOUNT=stalwart` / `stalwart-imap`.
- **UI-only state is not here**: inline thread expansion, scroll position and selection live in the
  client. Pair this with the **debug-app** skill's log when the core built N rows and the screen
  shows something else.
