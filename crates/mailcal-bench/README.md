# mailcal-bench

Times the mail list of the product core over seeded mailboxes, without a client. The program is the
same on Linux, macOS, Windows and Android, and drives `mailcal-app` through its public surface only,
so one source times any version of the core.

```sh
scripts/dev/list-baseline.py run --machine linux-i7-6700hq   # seed, time, record
scripts/dev/list-baseline.py compare OLD.json NEW.json       # against the budgets
```

Recordings live in [`docs/baselines`](../../docs/baselines/README.md).

## What a cell measures

Every run is a process of its own over a seeded store, in the threaded view, which is the default.
The list is pulled on each signal, as a client pulls it, and a time to the *first list* ends when
that pull has returned.

| Cell | Before the clock starts | Starts | First list | Settled |
|---|---|---|---|---|
| `launch` | nothing | before the store is opened | the first with rows: the unified inbox | start-up has built the list |
| `open` | launched, Sent opened | before the inbox folder is selected | the first with rows | the selection is handled |
| `page-1` | the inbox open, 1 page held | before the next page is asked for | the first with more rows | the request is handled |
| `page-4` | the same, 4 pages held | the same | the same | the same |
| `land` | the inbox open, 5 pages held | before a refresh that brings 25 messages: 17 new, 8 changed | the first showing the newest of them | the refresh is over, new bodies fetched and the list built again |
| `reach` | the inbox open | not timed | | paged until the list stops growing |

`open` comes from another folder because an account's inbox and the unified inbox of one account
are the same rows, already in memory.

Beside the times, a run reports its peak memory, the requests the server answered while the clock
ran, and the rows shown with a digest of them. A build with the `count-allocations` feature reports
allocations instead; its times mean nothing.

Peak memory is the whole process's, the program's own mapped pages included. On Linux the runner
reads each program into the page cache anew before a campaign, because two copies of one program
otherwise differ by several per cent.

## The mailboxes

| Shape | Holds |
|---|---|
| `2013`, `20013`, `100013` | an inbox of that many messages, with archive, Sent and Drafts beside it |
| `many` | an inbox of 30,013, 9 folders of 21,000 and 51 of 1,600 |
| `deep` | 60 conversations of 30 messages above an inbox of 2,013 |

Each exists with a server that reports how many messages a folder holds and with one that does not.
Conversations run over folders, some have a draft or a Sent copy as their newest message, and every
body is already fetched. Dates count back from the seeding day and stay within the three months an
account keeps, so the runner seeds again after a week. A store is what the core's own first sync
writes.

⚠️ A change to the generator is a change of `DATASET` in [`src/store.rs`](src/store.rs): numbers over
different mailboxes are not comparable, and the runner refuses to compare them.

## What these figures leave out

- **The list's debounce.** The bindings hold back a second list signal within 250 ms. A core that
  signals more often costs nothing here and shows on screen late.
- **Copying the rows into the client's language**, and everything the client then does: layout,
  drawing, frames.
- **The network and the server.** Both answer at once, from memory.
- **The rest of a start-up:** settings files, the credential store, connecting.
