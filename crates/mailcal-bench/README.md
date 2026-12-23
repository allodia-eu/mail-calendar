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
that pull has returned. A list with fewer rows than a full page, or than there are at the end where
that is less, is not the first list yet. *Settled* is once the work in the last column is over and
every folder it had counted beside the list has been counted.

| Cell | Before the clock starts | Starts | First list | Settled |
|---|---|---|---|---|
| `launch` | nothing | before the store is opened | the first with a full page: the unified inbox | start-up has built the list |
| `open` | launched, Sent opened | before the inbox folder is selected | the first with a full page | the selection is handled |
| `page-1` | the inbox open, 1 page held | before the next page is asked for | the first with that page added | the request is handled |
| `page-4` | the same, 4 pages held: the messages are already in memory | the same | the same | the same |
| `page-5` | the same, 5 pages held: the store is read again, for more messages | the same | the same | the same |
| `land` | the inbox open, 5 pages held | before a refresh that brings 25 messages: 17 new, 8 changed | the first showing the newest of them | the refresh is over, new bodies fetched and the list built again |
| `reach-client` | the inbox open | not timed | | paged while the list says it has more, as a client does |
| `reach-all` | the inbox open | not timed | | paged until ten pages in a row add no rows, whatever the list says |

The first list has to be right as well as full. Once the clock has stopped, the bench digests it and
the same number of rows from the top of the settled list. In `launch`, `open` and the pages the two
must be equal: `run` fails when they are not, and `judge` and `compare` call it a breach. In `land`
they may differ, because the first list is the change put into the list on screen and what the app
reads afterwards may still move rows; a difference there is only printed. `reach-client` and
`reach-all` have no first list. The kept list counts towards the memory of the run, as the one a
client holds would.

A page that adds no rows is an answer too: it has no first list, and the runner says "no more rows".
Where `reach-client` stops short of the conversations the folder holds, which the runner prints
beside it, a person cannot scroll to the rest. `reach-all` is how far the core itself can go. One
page that adds nothing is not taken for the end, so that a core that reads further only once in
several pages can be measured beside one that does so on every page that needs it. The run fails if
the list still grows after 500 pages, and records the pages up to the last that added rows.

`open` comes from another folder because an account's inbox and the unified inbox of one account
are the same rows, already in memory.

Beside the times, a run reports its memory, the requests the server answered while the clock ran,
the rows in the first list, and the rows at the end with a digest of them. A build with the
`count-allocations` feature reports allocations instead; its times mean nothing.

## Memory

| | Linux, Android | Windows | macOS |
|---|---|---|---|
| Peak, `peak_kib` | peak resident set | peak working set | peak resident set |
| Heap and stacks, `anonymous_kib` | resident at the end | peak private commit | not available |
| Mapped files, `file_kib` | resident at the end | not available | not available |

The budget is on `anonymous_kib` and, where `file_kib` is known, on `peak_kib` less `file_kib`, which
also sees memory given back before the end. The whole peak is judged only where `anonymous_kib` is
missing, on macOS, and a verdict of 10% is weak there: the peak also counts mapped pages of the
program file, and how many are mapped depends on how the page cache came to hold it. Two copies of one program were 6% apart on Linux, so the runner reads the programs and the
databases into the cache anew before a campaign.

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
