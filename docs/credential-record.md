# The stored credential record

How a credential is written down, what a host's secure store must promise about it, and how Windows keeps that
promise. When a credential is created, replaced or erased is the core's decision
([`provider-oauth.md`](provider-oauth.md) rule 5); this document governs the bytes. Windows reads this record, and
writes one only for an account that already has one; section 5 says what each host stores.

## 1. The record

*This section names no product and no platform, so that it can be used elsewhere unchanged.*

One sign-in is one record, **always replaced whole**: nothing edits it in place, and no part of it is stored twice.
A time is an integer: seconds since 1970-01-01T00:00:00Z, by the device's clock.

| Member | Type | Meaning | Written by |
|---|---|---|---|
| `v` | integer | Format version: `1` | every writer |
| `generation` | integer, 1 or more | Which sign-in this is. Raised when a person signs in again, never lowered while a record exists. A writer that cannot tell a rotation from a new sign-in raises it whenever `refresh_token` changes | every writer |
| `refresh_token` | string, not empty | The only refresh token to present. Absent when the credential is not a grant (a password, an API key) | every writer that has one |
| `host_data` | string | The host's own document about this sign-in, never read by the refresh library and carried unchanged through each of its writes. It never holds a refresh token | every host that has one |
| `access_token` | string, not empty | The access token last issued | refresh library |
| `obtained_at` | time | When it was issued. Present exactly when `access_token` is | refresh library |
| `expires_at` | time | When it expires. Present exactly when `access_token` is; the writer fills in the life it assumes when the issuer named none | refresh library |
| `access_refused` | boolean | A server refused this access token before it expired. Absent means false | refresh library |
| `sending` | object: `tries` (integer, 1 or more), `last` (time) | `refresh_token` was presented `tries` times, most recently at `last`, and no readable answer is known. Written before the first byte of the request | refresh library |
| `refusals` | object: `count` (integer, 1 or more), `first`, `last` (times) | The issuer refused the grant `count` times since the last success. Absent means none | refresh library |
| `recovered_at` | time | A refresh succeeded after an unanswered attempt; no refresh starts for a short while after it | refresh library |
| `not_before` | time | The issuer asked to be left alone until then | refresh library |
| `failing_since` | time | First of an unbroken run of errors that are neither refusals nor a success | refresh library |
| `notice` | boolean | The person is being asked to sign in again. Absent means false | refresh library |

A host that refreshes with its own code writes the first four only. It keeps its count of refusals and the time of
the first in its own settings, never here, so that one count never has two owners. A host that hands its refresh to
the library drops its count; the library starts at none, which can only make it ask later. This app's count in the
preferences is another one, of tokens a mail server refused ([`provider-oauth.md`](provider-oauth.md) rule 12).

### Serialisation

One JSON object (RFC 8259) in UTF-8, with no byte order mark and nothing after it. The names above, exactly, each
once at most, in any order. Integers from 0 to 2^53 - 1, with no fraction or exponent. An absent member is left out;
a reader takes `null` as absent.

A grant whose refresh has just been sent:

```json
{"v":1,"generation":3,"refresh_token":"rt-example-2","access_token":"at-example-7","obtained_at":1798000000,"expires_at":1798003600,"sending":{"tries":1,"last":1798002700},"host_data":"[example]\nemail = \"alice@example.org\"\n"}
```

### Reading

1. **`v` is above the reader's own**: the record is *newer*. The reader presents nothing from it, does not replace
   it, and does not fall back to any older copy: an older copy may hold a token the issuer has already replaced. It
   reports that a newer release stored this sign-in. This comes first: a later version may allow what rule 2 does
   not.
2. **Not JSON, no `v` or `generation`, a member of the wrong type or with a value the table does not allow, one of
   `access_token`, `obtained_at` and `expires_at` without the other two, or a name that occurs twice at any depth**:
   the record is *unreadable*. Nothing is presented. A new sign-in may replace it.
3. **A member the reader does not know** is ignored.

Stored times are compared with a clock that may have been changed, so:

| Stored | Read as |
|---|---|
| `sending.last`, `refusals.last` or `recovered_at` in the future | the wait that starts there is over |
| `not_before` more than an hour ahead | over |
| `obtained_at` in the future | the access token has expired |
| `refusals.first` or `failing_since` in the future | the hour, or the run, starts again at the next refusal or error |
| `refusals.last` more than seven days ago | no refusals: the next one is the first |
| `failing_since` more than seven days ago, without `notice` | the next error becomes the first |

The seven days exist because a writer without refresh state leaves these members as they were, however well the
sign-in works meanwhile, and one new refusal must not complete a count from another month.

### Writing

1. **`refresh_token` changed**: every member but `v`, `generation` and `host_data` described the old one. Drop them,
   and write what is known about the new one.
2. **`refresh_token` unchanged**: keep every member the writer does not itself change, unknown ones included. A
   successful refresh changes the access token's members and clears `sending`, `refusals`, `not_before`,
   `failing_since` and `notice`, also when the issuer returned no new refresh token.
3. **An answer that arrives late is dropped** unless the stored record still has the `generation` and the
   `refresh_token` the request was made with.
4. **`host_data` comes from the record as stored when the write happens**, never from a copy read before a request
   went out. Only the host changes it.
5. **Over no record, or an unreadable one**, `generation` is 1. A late answer still finds a different
   `refresh_token`.

So a release that keeps no refresh state can replace a record that has some. The state it leaves may be out of date,
which costs a refresh, a wait or a repeated notice, never a replaced token. A new optional member needs no new `v`
if a reader that ignores it still presents only the current refresh token. Anything else raises `v`, and a release
that reads the new `v` ships before the one that writes it.

## 2. What a host provides

Three operations on one record, named by an id. The host's store does not interpret the bytes.

| Operation | Success means | Failure means |
|---|---|---|
| `read(id)` | the whole record, or that there is none | the store could not be asked, or what it holds is damaged or newer. **Never reported as "there is none"** |
| `replace(id, change)` | `change` was given the stored record and returned the new one, and every later `read`, in any process, gives that. It may also decline, and nothing is written | `read` gives the whole old or the whole new record. The caller reads again before deciding anything |
| `erase(id)` | every later `read` says there is none. Erasing what is absent is a success | the record is whole, or gone |

**Atomic** means: after the process is killed at any point inside an operation, `read` gives the whole record from
before it or the whole record from after it. Never a mixture, an error, or a third, earlier record. A power failure
is outside this promise.

Apple's hosts rely on the Keychain for this. `KeychainKillTests` checks the Mac's file keychain, and
[`keychain-kill.sh`](../scripts/dev/keychain-kill.sh) the data-protection keychain of iOS and the Mac App Store
build, where another process does the writing: only the app is killed, never that process.

Android relies on `SharedPreferences` for this, which keeps the previous file until the new one is written.
A first save has no previous file: one that is cut off can leave a damaged file, which the vault discards and reads
as none. [`vault-kill.sh`](../scripts/dev/vault-kill.sh) checks both on a device, on a vault of the check's own: the
app is killed, never the device's Keystore or its kernel.

Two locks, never confused:

- **The store lock** is the host's. It covers one operation, `change` included, against every thread and process
  that shares the store. Nothing waits for a network while holding it.
- **The refresh guard** is held by whoever refreshes a grant, from before the token request until its answer is
  stored, so that one refresh token has one presenter. Only a refresh takes it. A settings change replaces
  `host_data` under the store lock alone and never waits for a request; writing rules 3 and 4 keep the two from
  undoing each other.

A store shared by several machines gives `replace` a condition in place of the lock: the `generation` and
`refresh_token` it replaces, and an unchanged `host_data`. A record's bytes are never logged, and an id only by its
handle ([`logging.md`](logging.md)).

## 3. Windows: two self-checking slots

A credential blob holds at most `CRED_MAX_CREDENTIAL_BLOB_SIZE`, 5 × 512 = 2,560 bytes
([`CREDENTIALW`](https://learn.microsoft.com/en-us/windows/win32/api/wincred/ns-wincred-credentialw)), so a record
can need several. [`CredWriteW`](https://learn.microsoft.com/en-us/windows/win32/api/wincred/nf-wincred-credwritew)
replaces one and promises nothing about being interrupted. Each value is therefore kept in two slots, `a` and `b`. A
write fills the slot that is not current, and becomes the value when its last chunk lands.

In the names below, `<prefix>` is the application id and `:`, then the dev namespace and `:` in a harness
run.

| Credential | Target name |
|---|---|
| Chunk `n` of an account's slot | `<prefix>record:<a or b>:<n>:<id>` |
| Chunk `n` of the index's slot | `<prefix>record-index:<a or b>:<n>` |
| Old entry of an account | `<prefix>account:<id>`, then `<prefix>account:<id>:1`, `:2`, … |
| Old index | `<prefix>account-index`, then `:1`, `:2`, … |

`n` is decimal. The id comes last because it can itself end in `:` and digits (a JMAP id may carry a port). Type,
persistence and user label stay as they are. Target names, and so ids, are compared without case.

### One chunk

Integers are big-endian. The blob is an 84 byte header, then up to **2,048 bytes** of payload: 2,132 bytes at most,
under the limit. Every chunk but the last carries exactly 2,048.

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | ASCII `CRS1` |
| 4 | 2 | Index of this chunk, from 0 |
| 6 | 2 | Number of chunks, 1 to 64 |
| 8 | 8 | Sequence number, from 1 |
| 16 | 4 | Length of the whole payload |
| 20 | 32 | `superseded`: in a copy made by migration, SHA-256 of the old entry it copies (its chunks joined); otherwise zeros |
| 52 | 32 | `check`: SHA-256 of chunk 0's header with these 32 bytes zero, then the whole payload |

The payload is a record of section 1; for the index, a JSON array of ids in the order the accounts were added; for
an erased value, nothing (length 0, one chunk). A value that needs more than 64 chunks is refused before anything is
written.

⚠️ **Credential Manager gives one user a single allowance for every app together.** On a Windows 11 machine with 84
other credentials, it took 225 more of 2,132 bytes (about 480 kB) and then refused each write with
`ERROR_NOT_ENOUGH_MEMORY` (8). Two slots double what an account takes, so a value stays small, and a test stores
little. A refused write leaves the current slot whole.

Test vectors, with `superseded` all zeros:

| Payload | Sequence | Header bytes 0 to 19 | `check` |
|---|---|---|---|
| `{"v":1,"generation":1,"refresh_token":"rt-2"}` (45 bytes) | 7 | `4352533100000001 0000000000000007 0000002d` | `560b40c40e2562c4f1f6d61d9a25b1222903075c10e6610127d11df1522be173` |
| empty | 8 | `4352533100000001 0000000000000008 00000000` | `3280e6f656bfa01479a0aeb5be28c189d0639176a3f64ef42bc9baa3d6201ff6` |
| 5,000 × `x` (blobs of 2,132, 2,132 and 988 bytes) | 9 | `4352533100000003 0000000000000009 00001388` | `84c009154e2b7072a31ac314fd36559be56dc6f6e95b25ee3bdea9c49650d20a` |

⚠️ **Credential Manager can say that it wrote or deleted a credential when it did not**, where several processes
write at once, other apps included. So every write and delete is read back
([`CheckedCredentialManager.cs`](../clients/windows/Mailcal/Services/Credentials/CheckedCredentialManager.cs)), and
one that was not done counts as refused. A read-back that is itself refused is made once more. Refused again, the
change counts as refused although it may have been made: the operation reports a failure, and the next read gives the
earlier value, the new one or, after an erase, none. A test on the real store writes from one process at a time,
except for processes that the store's own lock keeps apart.

### The lock

The store lock is a named mutex, `Global\<prefix>credentials:<the user's SID>`, held around every operation of this
section, listing included. A lock inside the process is not enough: the Store package and the direct one can be
installed together and share these credentials ([`windows-channels.md`](windows-channels.md)), and both can run,
because the single-instance key in `Program.cs` is scoped to the executable's path. An abandoned mutex counts as
acquired: its owner was killed, and the reading rules cover what that leaves. A wait of more than ten seconds is a
failed operation. It is created with an access rule of its own that gives the user's SID full control
(`MutexAcl.Create`): by default, a mutex created by an elevated run refuses the same user's normal one.

### Reading the slots

1. A slot is **valid** when chunk 0 exists, every chunk it counts exists, all headers agree but for the index, each
   index matches its name, the sizes add up, and `check` matches. Chunks beyond the count are ignored.
2. Chunk 0 of either slot starts with `CRS` and another digit: the layout is *newer*. Nothing is read, written or
   erased.
3. The valid slot with the higher sequence number is **current**; an invalid one beside it is a write that never
   finished. With equal numbers the slots must have the same `check`, and `a` is current; if they differ the value
   is damaged, since no writer of this layout makes them.
4. A current slot of length 0 is an erase that has not finished cleaning up: nothing is stored.
5. With no valid slot, nothing is stored if neither slot has a chunk 0, or if only slot `a` has one and its sequence
   is 1 or its header is cut short: a first write that never finished. Anything else, `a0` alone with a higher
   sequence included, is **damaged**.

`CredReadW`, `CredDeleteW` and `CredEnumerateW` answer `ERROR_NOT_FOUND` for "none". Every other error is a failure
of the operation, never an absence.

### Reading an account

An **old entry** exists when its chunk 0 does. These rules are about accounts; the index has its own, below.

- **No old entry**: the slots' answer.
- **An old entry whose SHA-256 is the current slot's `superseded`**: a migration that has not finished. Both hold
  the same value; the slot's is read.
- **Any other old entry is the value**, even if it cannot be read. Either the account was never migrated, or a
  release that knows no slots wrote it later, and then the slots hold an earlier sign-in.

### Writing the slots

1. The target is the slot that is not current, or `a` when none is. The sequence is the current one plus 1; 1 when
   nothing is stored; and for a damaged value the highest one readable in any header, plus 1.
2. `superseded` is zeros, except in a migration's copy.
3. Write chunks 0 to the last, in that order. **The last one is the commit.** A refused write stops here and reports
   failure; the current slot was not touched.
4. Read the slot back. Not valid: report failure.
5. Delete the target's surplus chunks, from the highest down. A failure here is logged only.

### Migrating an account

A new value is never written while an old entry holds an earlier one: a release without slots would present the
token that value replaced. So the old entry is **first copied as it is**, then deleted, and only then does anything
change.

1. Unless the current slot is already its copy, write the old entry's value to the slots, with its SHA-256 as
   `superseded`.
2. Read the old entry again. If it changed, start over.
3. **Delete its chunk 0.** If that fails, delete no other chunk: what is left would be a shortened entry that
   matches no digest and wins over the slot.
4. Delete its other chunks, from the highest down to 1. A failure here is logged only.

Where step 3 fails, the account **stays in the old format**: it is read as before, and a write goes to the old entry
in place, which then differs from its copy and is the value. The next launch tries again. After five starts the
migration fails like a refused write. An old entry the core cannot read is not copied. It stays until a new sign-in
writes that account, whose value then takes the copy's place in step 1. That write has succeeded once the slot holds
it, also when step 3 fails: the old entry matches the slot's `superseded`, so the slot is read.

### Writing and erasing an account

**Writing.** Finish an interrupted erase first; if that fails, the write goes ahead, over the slot that is not the
empty one. With an old entry, migrate it, then write the slots. Without one, write the slots. A record with a newer
`v` refuses the write. (The reading release differs: section 4.)

**Erasing** commits in one call:

- **An old entry is the value**: delete the slots' chunks, each slot from the highest down, then the old chunk 0,
  **the commit**, then its other chunks.
- **Otherwise**: finish a migration (steps 3 and 4) if an old entry is left, then write a value of length 0 to the
  slots, **the commit**. Delete the other slot, then this one, each from the highest chunk down. **If any chunk of
  the other slot cannot be deleted, stop and keep the empty value**: without it, what is left of the other slot
  could be the only valid value, and the account would return. The next listing finds an unfinished erase and tries
  again. A damaged value is erased the same way: the empty value is the one valid slot. Then delete any chunk of an
  old entry that has lost its chunk 0: it is a piece of a secret, and no listing can tell whose it is once the slots
  are gone.
- **The empty value is refused**, as it is when the user's allowance is used up, since it can take a credential more:
  if only one slot has a chunk 0, delete that chunk, **the commit**, then the rest. No other value can come back. If
  both have one, the erase fails with the value whole.

**A write the store refuses, or cannot start** because the lock is not had within ten seconds, is reported to the
core, on whose thread it ran. For a new account the core drops the account and the setup form says why. For a rotated
token nothing can be undone, since the issuer has replaced the old one: the core logs an error, goes on with the new
token, and **offers the account to the store again by itself** until it is taken (section 4). If the app closes before
that, the next launch presents the old token, is refused, and asks the person to sign in again.

A delete that fails before the commit fails the erase, with the value whole; one after it is logged, and the account
stays erased. A record with a newer `v` can be erased.

### Writing the old format

An old entry has no second copy, so a write overwrites it. What can be kept whole is kept:

1. Write the chunks from the last down to 0. Where there was no value, chunk 0 is **the commit**: no reader starts
   anywhere else. Where there was one, the chunks that are new to it, which take the most room, are written before
   anything is overwritten.
2. Delete the chunk after the last, if there is one, which ends the value; then the others.
3. **If a call is refused**, write back every chunk that was there, delete every one that was not, the lowest first,
   and report the failure. If one of those calls is refused too, the account may be damaged, and that is logged.

A kill between two calls of an add leaves nothing stored; one while a value is replaced can damage that account or
leave a token that is refused: old and new chunks can still be a document, one with a token made of both.

**An add that never finished.** A release without slots writes chunk 0 first and the index last, so an add of its
own that was killed or refused can leave a shortened entry. An old entry is taken for one, and is not listed, when
**all** of this holds: no slot has its id; at least one index is stored, and both can be read or are absent; neither
names it; each chunk that is there is full; and the core cannot read what they hold. It is not deleted, and a
sign-in to that account replaces it. This cannot hide an account that a launch has opened:

- A release without slots opens only what its index names, and clears the mail of every other account itself.
- The reading and writing releases list an account without a line in the index, and write that line at the next
  launch, and before they overwrite its entry.
- With no index, or one that cannot be read, nothing says that the entry was an add, so it is listed as damaged.

### The index holds the order, nothing else

- **The accounts are the ids found by listing** `<prefix>record:a:0:*`, `<prefix>record:b:0:*` and
  `<prefix>account:*` with `CredEnumerateW`, less those with nothing stored. In the last list a name ending in `:1`
  to `:63` is a chunk, unless the old index names it as an id. A chunk without its chunk 0 is deleted if its id has
  a slot, but not while the old index is stored and cannot be read: the name could then be an id.
- The index sorts them: ids in the new index first, then those only the old index names, then the rest by ordinal
  comparison. An indexed id with nothing stored is skipped.
- The new index is read and written by the slot rules alone. Its `superseded` is always zeros, and writing it never
  touches the old one.
- **The old index names every account that has an old entry**, so that a release without slots finds them. It is
  deleted, chunk 0 first, only when the new index is stored and no old entry is left.
- A missing, damaged or short index costs the order and no account. It is written again, from the listing, **at
  every launch** and at each change to the set of accounts, and not written when it is right already. A release
  without slots finds an account nowhere else, and clears the mail of the ones it does not find. At a launch, an
  index that Credential Manager would not give to the listing is left alone, since it may be whole and the listing
  lacks its order. A listing that fails is an error, never "no accounts".
- Adding writes the record, then the index. Removing erases the record, then writes the index. A refused index write,
  or a listing that fails at that point, is logged and the operation succeeds: the account is stored, or gone. A new
  index that was refused keeps the old one from being deleted, not from being written.

### What the core is handed

`CredentialStore.Configs()` gives one document per listed account, in order. An account that is newer, unreadable or
damaged, or whose own read failed, is handed on as an **empty document** and logged by its handle, as the Linux
client does (`SecretStore::load`): the core cannot read it, leaves it out and counts it in the `AccountsSkipped`
notice ([`notices.md`](notices.md)). What is stored is kept, since a later release may read it.

An old entry is held to the same: one whose document the core cannot read (`stored_account_is_readable`) is handed on
empty, not as it is.

A listing that fails, or a lock that is not had, is thrown, never an empty array. When **no mail account** can be handed
on, the entries that may be one, which their ids say (`is_reserved_id`), decide what the launch does:

| What is wrong with them | The launch |
|---|---|
| Credential Manager refused to read at least one | throws: "couldn't be read", with Retry |
| None was refused, and a newer release stored at least one | throws `NewerAccountsException`: "a newer version stored your accounts", with Retry |
| All are damaged or unreadable | opens the core with the empty documents and shows account setup. No Retry can mend them. The core clears no mail while a document was empty, and signing in to the account again replaces what is stored |

No core is opened after a throw: rule 4 of [`boot-sequence.md`](boot-sequence.md), "Hosting the constructor".
`Configs()` can wait ten seconds for the lock, so it runs off the UI thread.

### A kill between every two writes

`a` is current with sequence 7 and `b` holds 6; `O` is an old entry of chunks `O0` and `O1`.

| Operation | Killed | Read gives |
|---|---|---|
| Replace, in chunks `b0`, `b1` | before `b0` | whole old (`a`, 7) |
| | inside or after `b0`, or inside `b1` | whole old: `b` mixes 8 and 6, or has a torn blob, so it is not valid |
| | after `b1`, or between deletes of surplus chunks | whole new (`b`, 8): surplus is beyond the count |
| Erase, no old entry | before the empty value lands in `b` | whole old |
| | during any delete of `a`, then of `b` | nothing stored: `b` is current and empty, then nothing is left |
| | when a chunk of `a` cannot be deleted | nothing stored: `b` is kept, current and empty, until a later listing has deleted `a` |
| Erase, `O` is the value | during any delete of the slots | whole old: `O` matches no `superseded`, or matches the copy of itself |
| | after `O0`, or after `O1` | nothing stored |

Migrating `O` to `a` and then storing a new value in `b`. No state gives a release without slots a token that was
replaced:

| Killed | Read gives | A release without slots would read |
|---|---|---|
| before the last chunk of `a` has landed | `O`: whole old | `O`: whole old |
| after it, before `O0` is deleted | `a`, a copy of `O`: whole old | `O`: whole old |
| after `O0`, or after `O1` | `a`: whole old | nothing: it starts at chunk 0 |
| during the chunks of `b` | `a`: whole old | nothing |
| after the last chunk of `b` | `b`: whole new | nothing |

Between the record and the index, or inside the index write: an added account is listed last, and a removed one is
gone, its id in the index skipped. After a new index is stored and before the old one is deleted, both are read and
the new one sorts first.

## 4. Reading before writing

Two releases, in this order; the second ships only once the first is the released version. A release **without
slots** is 0.24.0 or any before it.

| | A release without slots | The **reading** release | The **writing** release |
|---|---|---|---|
| Reads | old entries | old entries and slots, by section 3 | the same |
| Lists accounts | from the old index | by enumeration, both indexes for the order | the same |
| At launch | nothing | finishes an interrupted migration or erase, then repairs the index | **migrates every account**, then repairs the index |
| Writes an account with an old entry | old entry, in place | **old entry, in place**; if a slot holds its copy, finish that migration, then slot | migrates, then slot |
| Writes an account with a slot and no old entry | does not see it | slot | slot |
| Adds an account | old entry | **old entry** | slot |
| Writes the index | old index | old index for accounts with an old entry; the new one too, if it exists | new index; the old one while an old entry is left |
| Erases | old entry | both | both |

**What each release cures.** The reading release cures the loss of accounts through the index, because it no longer
needs the index to find them, and repairs it for a person who goes back. It still writes old entries in place, so a
kill while one is replaced can damage that one account or leave it a refused token; a refused write puts it
back. **Only the writing release makes a write of an account safe against a kill**, and only for accounts in slots.

The reading release contains the whole slot writer, because a value in a slot is never written back to the old
format: a kill inside that write would leave a damaged old entry that wins over the slot. In the writing release,
migration runs before the core is opened, off the UI thread and before any token is presented. An account that fails
to migrate does not hold up the launch.

**The old format's reader and the migration stay.** Both channels update from any version straight to the newest, so
there is no release after which every installation is known to have migrated.

### The core's part

**One lock per account id around "serialise, then persist".** An account serialised under the registry's lock and
stored after it was released can be overtaken: a token rotation stores its token in between, and the older document
goes over it. With the record that would look like a new sign-in and commit a replaced token. So one type in
`mailcal-bindings`, `CredentialWrites`
([`credential_store/writes.rs`](../crates/mailcal-bindings/src/credential_store/writes.rs)), owns the store, and
nothing else calls the port. The locks and the accounts they guard are the data directory's, not the core's (see
"Several cores in one process" below):

- **Its write takes an account id, never a TOML string.** Under the id's lock it reads the entry in memory,
  serialises it and persists it. Storing comes before the change in memory for a sign-in that takes the place of
  another: the document is that sign-in's own, and what takes it into memory runs under the same lock.
- **Lock order.** The id's lock, then a memory lock (the accounts', the Zoom grants', the `allodia` mutex), and never
  the other way round. Never hold two id locks; await no request, signal nothing to the host and log
  nothing under either kind: a log line calls the host too.
  A change to several accounts (`set_link`, `unlink`, `clear_links_to`) is made in memory first and returns their
  ids, which are then stored in turn. Every write reads memory after its own change, so the last one stores them
  all.
- **Erasing** takes the id's lock, and a write that finds no entry writes nothing, so a late rotation cannot bring a
  removed account back. A mail account leaves the registry before its erase takes the lock. One that was added again
  *and stored* by then is left alone; one still being tried has stored nothing yet, so the erase goes ahead. A Zoom
  or Allodia account leaves memory under the lock, and a disconnect erases only the sign-in there was when it was
  asked for.
- **An answer changes only the sign-in it was asked for.** Every mail and Zoom sign-in gets a number that no other
  in the process has, first registrations included, and its token source hands that number to `TokenSink` with every
  rotation, refusal and set of scopes. An entry is changed only while it has that number. A token would not do: a
  grant can be registered twice, and two holders of one grant can have heard of different tokens. Whether an account
  is a personal one is an answer about the account and not about a sign-in, so that one goes to whatever entry there
  is. The Allodia grant has one source per core; its rotations compare the token presented, and what the service
  says of an *access* token counts only while no other sign-in has replaced the one it was issued to.
- **So does the prompt to sign in again.** A pass can outlive the sign-in it runs on. It notes which sign-ins there
  were before it takes hold of the accounts, and what it learns neither raises nor clears the prompt of an account
  that was signed in again since (`mailcal-app`, `signin_expired.rs`). A dial that ends after such a sign-in installs
  nothing.
- **While a replacement is being tried**, the sign-in before it is the one known to work, and a write by id stores
  that one. A rotation goes to the sign-in with its number, tried or stored; only the stored one's is written. A
  replacement that uses the account's own grant shares its number and its token source, so either way the token last
  issued is the one stored. A setting changed meanwhile is stored at once, in the document there is, and is kept when
  the replacement is: only what the replacement was started to change is taken from it.
- **A replacement that is not kept**, because it did not connect, was refused by the store or panicked, leaves the
  account as it is by then. A first sign-in that is not kept stores nothing. It erases nothing either, also when the
  store refused it: the store may hold an entry under that id that the launch could not read, a newer release's among
  them, and the core was given an empty document in its place, without the id. When its
  server renewed the token meanwhile, the newer one stays in memory beside the one in the config, until an account
  of that id is kept or removed: the same config handed in again goes on with it, because its server takes the one
  in the config no more. No client hands one in twice today; each starts a new sign-in.
- **A document the store refuses is offered again by itself.** The account goes on from it whether or not it was
  stored, and a renewed token is the only one its server still takes, so an app that closes before the next write
  would present a spent one at the next launch. It is offered after one second, then after twice as long each time
  up to five minutes, under the id's lock and always as the last document there is by then
  (`credential_store/refused.rs`). It ends when a write of the account succeeds, the account is erased (also when
  the store refuses that erase) or another sign-in is stored in its place. A Zoom account whose disconnect the store
  refuses stays connected, so its token is still offered. An error the host throws and the port does not declare
  counts as a refusal. The refusal is logged once, once more each time it turns from the store's own into a
  person's or back, and when the store has taken it. A new sign-in that is refused is not offered again: nothing uses it, and the person was told.
- **A refused erase is made again** at the same moments, for an account that is given up either way: a removed mail
  account and an Allodia sign-out. What is left in the store would be an account again at the next launch. It ends when
  the store has erased it, or the account was added again and stored.
- **It is offered once more where a core ends**: when a background pass is over, and when the core is released. The
  passes of Android, iOS and iPadOS reach both. Nobody is asked there what they declined.
- **It is offered once more as the app closes or leaves the screen**, because the process may end there. The host asks
  for it with `store_unsaved_sign_ins()`, right after `finish_saving_settings()`:

  | Host | Where | On which thread |
  |---|---|---|
  | macOS | `NSApplication.willTerminateNotification` | the main thread: nothing started there would run to its end |
  | iOS, iPadOS | the scene enters the background | off the main thread, in a `beginBackgroundTask` that ends with the answer |
  | Android | the activity's `onStop` | off the main thread; nobody waits for it |
  | Linux | the component's `shutdown`, which follows the main window's close, SIGTERM, SIGINT and SIGHUP | the main thread, as on macOS |
  | Windows | the main window's `Closed`, the end of the Windows session (`WM_ENDSESSION`) and the relaunch Settings offers after a change of language: the last two close no window | the UI thread, as on macOS |

  It returns at once, and does not ask the store, while nothing is unsaved. A document the store has not answered yet
  is unsaved too, as is one that waits for its turn: the call waits for those first and then offers what was refused,
  all within two seconds. A renewal under way is waited for first, for a second and a half of them, so that one
  that hangs leaves the store its time. It begins no request to a server, may be called twice, also at the same time, and leaves the core fit to be
  dropped or to go on being used. It answers whether every sign-in is stored and every removed one erased, for the
  host's log alone.
- **A store that does not answer holds up no end of the app.** A call of the host cannot be broken off, so every
  attempt of this kind runs on a thread of its own. The closing call, the attempt after a pass and the release of a core
  each wait for two seconds at most, a renewal under way included, and what is left then goes with the process. The release waits for the runtime's
  threads within the same two seconds, since a renewal that is being stored holds one. It does not wait at all for a
  store that somebody has already given up on and that has still not answered, so closing the app and releasing its
  core after that take two seconds together. A pass that renews a token itself does wait for the store. One write that
  does not return within the two seconds keeps every other account's refused document from its last offer, since the
  call waits for that write first.
- **What a person declined is not offered again soon.** A host whose store can ask a person answers
  `CredentialStoreError::Declined` when they said no or dismissed the question, and `Store` for every other refusal.
  The document stays unsaved. It is offered by itself once more, after five minutes. If it is not taken then and a
  person declines it again, it is offered only with the next write of the account (a changed setting, a renewed token,
  a new sign-in), which is a new document with an offer of its own after five minutes, and by the closing call. Within
  one round, the closing call's included, no other declined document is offered once a person has declined one: the
  others have their offer five minutes later, one round for each that is declined. The closing call waits two seconds,
  too short to answer a question in: it saves the sign-in where the store does not have to ask any more. One that is
  still declined goes with the process. A declined erase is a refused erase, and the same holds for it.
- **A notice says that a sign-in is not saved**, from the first time a person declines it until a write of the account
  succeeds or the account is removed (`SignInNotSaved` and those beside it, [`notices.md`](notices.md)). Its Retry
  offers the document to the store at once, that account's alone, and does not count as the one offer after five
  minutes. The core offers one account once at a time: neither Retry nor the timer asks about one that is being offered
  already, by a write of the account's own included. While any account is being offered, a round leaves every other
  declined one for the next, as after a decline. A Retry, or any other offer, that the store refuses without a person
  declining it starts the waits above again. A declined erase raises no notice: the removal itself reports it.
- **The notice tells a sign-in from the rest of the document.** The core keeps two keyed hashes of the document the
  store has: of all of it, and of the part that signs the account in (`mailcal_account::sign_in_part`), which leaves
  out what the account is used for, its links, its shared stores, and what the provider last answered about its scopes
  and kind. While the second is the same, the notice is `AccountChangesNotSaved`.
- **A declined change that is undone is not offered.** A declined write leaves the store as it was, so when the document
  of the account is the stored one again (a use or a shared mailbox switched back because the change could not be
  stored), nothing is unsaved, and the person is not asked a second time. What the store has is the document a launch
  read or the last one it took; after a write that failed it is not known.

  | Host | Declined is |
  |---|---|
  | macOS | a save that the Keychain reports as cancelled by the person (`errSecUserCanceled`). Only a build on the file keychain asks during a save, and only when that keychain is locked: declining means cancelling the unlock, never Deny in the Allow/Deny dialog, which a save does not raise ([`client-traps.md`](client-traps.md#apple)). A Keychain that is locked and did not ask is `Store` |
  | Linux | a Secret Service prompt that was dismissed (`oo7`'s `Dismissed`). A keyring that is locked and did not ask is `Store`. The keyring file of a sandbox asks nobody once it is open |
  | iOS, iPadOS, Android, Windows | never: nobody is asked |
- **Android stores every account in one sealed vault**, under one key of the Keystore. When that key is lost while the
  app runs, nothing can open the vault any more: the next save lets go of it and stores its own account alone. The
  others work until the process ends and are gone at the next launch. The core is not told, because to it that save
  succeeded.
- **The assistant's key** has no document in memory to go stale: a change to it carries the key, and
  `mailcal-app` runs those changes one at a time. It goes through the same type for the lock alone. A write
  or an erase of it that is refused is reported to the person and not made again: the key there was stays in use.

`replacement_secret_toml` and `account_registry/endpoints.rs` still build a document to connect with, which is never
stored.

**The conversion is the core's, not the client's.** Today the core hands the host one TOML document per account,
with the refresh token inside it: `refresh_token` in `[microsoft]`, `[google]`, `[zoom]`, `[allodia]`, `[oauth]` or
`[jmap.oauth]`. That key becomes the record's `refresh_token`, and the rest of the document is `host_data`. The two
functions live in `mailcal-account`, and `mailcal-bindings` only exports them:

- `credential_record_from_config(config_toml, current: Option<bytes>) -> Result<bytes>` applies the writing rules of
  section 1. `current` is the record in the current slot, if any. It fails, and the store refuses the write, when
  that record is newer. It also fails for a document it could not give back whole: one that is not TOML, has one of
  those tables without a token, or has two of them, since a record holds one refresh token. The error never quotes the
  document.
- `config_from_credential_record(bytes) -> Config(toml) | Newer | Unreadable`. A record without `host_data`, a
  document with one of those tables and no token to put in it, and a token with no table to go in are `Unreadable`.

`AccountCredentialStore` keeps taking the TOML document until a host stores whole records. `persist` of a whole
document must go then: it carries a token that may since have been replaced.

### The state file

A record also holds what is known about renewing a sign-in. Until a host stores whole records, the core keeps the parts
of one in three places (`grant_store.rs` and `refresh_state.rs` in `mailcal-account`):

| Part of the record | Where |
|---|---|
| `refresh_token` | The account's document, in the host's store |
| `access_token`, `obtained_at`, `expires_at`, `access_refused`, `generation` | Memory |
| `sending`, `refusals`, `recovered_at`, `not_before`, `failing_since`, `notice`, `asked` | `sign-in-refresh.json`, in the data directory |

`asked` is this app's own member, which a reader that does not know it keeps: the provider's refusals were enough to ask
the person, and the grant has not been renewed since. `refusals` is forgotten a week after the last one, and `notice` is
also set for errors that ask nobody here.

Every token source for one sign-in shares these parts and one guard over them, in whichever core it is.

**The file holds no secret.** It has account ids, as the preferences do, times and counts, and for each entry the
SHA-256 of the refresh token it describes. Its rules:

1. **One owner per data directory**, shared by every core of the process (`RefreshStates::of`), with one lock around
   read, change and write.
2. **Written beside and renamed over**, so a kill leaves the old file or the new one. An entry with `sending` is flushed
   to the disk before the write is reported done, because the token goes out after that.
3. **An entry describes one refresh token.** When its fingerprint is not that of the account's token, it says nothing,
   and the next write replaces it.
4. **After an answer with a new token, the host is told first and the file is written second.** A kill between the two
   leaves an entry for the old token, which rule 3 drops.
5. **A file that is missing or cannot be read means that nothing is known**, never that somebody is signed out. So an
   update starts without one, and an earlier release ignores it and finds the documents it always did. The next write
   replaces a file that cannot be read, and with it the entries of every other account: nothing is known about those
   either.
6. **Removing an account removes its entry, and so does a new sign-in.** Only the sign-in an account has writes its
   entry: an answer that arrives after either, or for a sign-in that is only being tried, changes memory alone.
7. **The waits outlive a restart and the access token does not.** What that costs is in
   [`provider-oauth.md`](provider-oauth.md) rule 12.

**When the file cannot be written**, the request that was to be noted is not sent, and is tried later. A new token is
the exception: the host has been told by then, and what the file says is about the token before it, so the renewal
goes on.

Two promises of section 2 are weaker here:

- **`replace` succeeds although the host's store refused the new token.** The token is in memory, and the document is
  offered again as above ("A document the store refuses is offered again by itself"). A process that ends before the
  store takes it loses the token.
- **The refresh guard is a lock of the process.** No host has a lock that two processes share for this, and the port to
  its store has no `read`, so a second process would present the token it read at its launch even if it had waited. The
  lock of the state file is the process's too, and two processes write the same `.saving` file beside it, so what is
  renamed over the file can be torn. It then reads as nothing known (rule 5 above). See "Several processes" below.

### Several cores in one process

A process can hold more than one core over the same data directory: the app's, and that of a background pass which
found none to reuse ([`background-sync.md`](background-sync.md)). They share the stored accounts, the Zoom grants,
the id locks and the numbers above (`StoredAccounts`, one per data directory). Each has its own connections. A second
core takes an account from the ones held, not from the document its host read, and the held ones leave memory with the
last core that uses them. Two data directories (the debug namespaces) share nothing.

**A host reads its store before it builds the core**, so a core that is dropped in between can have stored something
the document does not have: a new token, a setting, an erase. The process therefore keeps, per data directory:

- the **text of a document** that was stored since the host last handed that account in, **until** the host hands in
  that same document, or the account is erased. A document the store refused is kept on the same terms, and is
  offered again by whichever core is open, one opened later included. It is not let go when a core adopts it, because
  a second host read may be older than the first adoption;
- **that an account was erased**, until it is stored again, by the core or by a host that removed everything (below);
- a keyed **hash** of each document handed in or stored, for the life of the process. It recognises an older
  document; one that has never been seen here was stored by somebody else and is taken as it is. When a
  core opens the account from it, the text kept here is let go and offered to the store no more: it is the older one.
  Documents are compared by what they say: a store that keeps records gives one back written out anew.
  Beside a core that still has the account, that core's stays the last.

**A host that removes everything it stores tells the core so** (`forget_stored_accounts`). An iPhone or iPad does, for
accounts that stay unreadable ([`boot-sequence.md`](boot-sequence.md), rule 4), and no port can name an entry that
cannot be read. Without it a background pass still open, or a document the store had refused, would store a removed
account again. The host removes, tells, and removes once more: a pass can have stored one between the first two.
A background pass that has read the accounts and has no core yet is not known to the core. The Apple client keeps count
of the removals (`AccountRemovals`): such a pass stores nothing after one that worked, and stops once its core is open.
Android needs no such count: an account is removed there only through the core, one at a time, and the core remembers
that it was erased when the pass hands in what it read before.

Two *interactive* cores over one directory are not supported, and no client builds them: each would hold its own
Allodia grant. Android makes its activity anew in a living process, for a language chosen in Settings among others, so
there the core is the process's and each activity takes the one there is (`InteractiveCore`). A background core drops
the grant when it opens
([`entitlement.md`](../allodia_license/entitlement.md)).

### Several processes

None of the above reaches another process, an erase that is made again included: a process that still has the account
can store it once more. `persist` carries no expected token, so a process that kept an older one
stores it over a newer one, and to the store that looks like a new sign-in. What keeps it from happening:

| | A second process over the same store | What protects the record then |
|---|---|---|
| **Windows** | The same package: no, a second launch is handed to the first (`Program.cs`). The Store package beside the direct one: yes | The lock of section 3 keeps each value whole, except beside a release without slots, which takes no lock. Nothing prevents a stale token |
| **macOS** | Launch Services activates the running app, but `open -n` or a second copy starts another | Each Keychain item is replaced whole. Nothing prevents a stale token |
| **Linux** | The application is unique on the session bus, so a second launch is handed to the first; without a session bus it is not | As its keyring does (section 5). Nothing prevents a stale token |
| **iOS, iPadOS, Android** | No: the app and its background pass are one process, and the share extension opens no core | Not needed |

### What the core leaves to a store

For every host's store:

- **An unchanged document is persisted again.** The core does not compare; a store that wants to save the write does.
  The one exception is a declined change that was undone (above).
- **Different ids are persisted and erased at the same time**, from different threads: the core's lock is per id. The
  index is shared by all of them. On Windows the lock of section 3 covers it, on Linux `index_lock`, and on Android
  the one lock of `SecureStore` the whole vault. Apple's store has none and needs none: its index holds only the
  order, and is completed from the items.
- **Ids are compared exactly, case included**, while Credential Manager's target names ignore case. Two ids that
  differ in case alone are two accounts to the core, under two locks, and one entry on Windows.
- **`persist` does not say what it expects to find.** A document with another refresh token is a rotation or a new
  sign-in, and the store cannot tell which: a record's `generation` is raised either way, by section 1.

### Going back, and two packages

Each row assumes that the later release renewed the sign-in first.

| From | To | Result |
|---|---|---|
| writing | reading | Reads the slot, presents the current token, and writes the next one to the slot. An account it adds gets an old entry and a place in both indexes |
| later, with refresh in the shared crate | writing or reading | Reads `refresh_token` and `host_data` of the same record; the rest may go out of date (section 1) |
| reading | without slots | Reads every account that has an old entry, through the old index, those just added included, and those an earlier loss of the index hid |
| writing | without slots | Sees no migrated account, since their old entries are gone, and so presents no replaced token. With no account at all it opens account setup and clears no mail. The accounts return at the next update. ⚠️ If it does see one, because it was added there or did not migrate, its next launch clears the local mail of the others, unsent messages included: it takes them for removed accounts |
| writing, then without slots, where an account is **added again** | reading or writing | The new old entry is no copy of what the slot holds, so it is the value and is migrated. If it is identical to the entry the slot was copied from, both hold the same value |
| the same, and the account is then **removed** there | reading or writing | **The account returns, with its earlier sign-in, and has to be removed again.** The release without slots deletes only what it knows, and what is left looks the same as an account it never touched. Guessing the other way would lose accounts |

Two packages on one machine update separately, so the release order above holds for each of them and not between
them. What follows:

- Between any two of the reading, writing and later releases, the lock and the rules above keep every record whole.
- **A release without slots beside a later one is not supported while both run.** It takes no lock, so it can
  rewrite an old entry between steps 2 and 3 of a migration, and nothing a later release does can prevent that.
  Started after the migration, it is the "without slots" row above.
- **Two running packages are two presenters of one grant**, whatever their releases, because each keeps its token in
  memory and the refresh guard does not exist before the shared crate. The record cannot change that.
  [`windows-channels.md`](windows-channels.md) tells people to keep one package.

## 5. The hosts

| | Stored today | Is one write atomic today? | Changes to this record |
|---|---|---|---|
| **Windows** (`CredentialStore.cs`, `Credentials/`) | One TOML document per account in 2,048 byte chunks, plus an index (JSON array of ids), in Credential Manager; an account found in slots stays there | **No** for the old format: chunks are overwritten in place, for both. Yes in slots | **Reads it now**, in the slots of section 3; the writing release moves every account |
| **macOS, iOS, iPadOS** (`KeychainHelper.swift`) | One Keychain item per account holding the TOML document, plus an index item | Each item yes: `SecItemUpdate` in place, by Apple's source ([iOS](https://github.com/apple-oss-distributions/Security/blob/main/keychain/securityd/SecItemDb.c), [macOS file keychain](https://github.com/apple-oss-distributions/Security/blob/main/OSX/libsecurity_filedb/lib/AtomicFile.cpp)), not its documentation. Record and index are two writes | With the shared crate |
| **Android** (`AccountVault.kt`, `KeystoreSealer.kt`) | Every account in one JSON array of `{id, config}`, sealed with AES-GCM, in one preference | Yes: one [`commit()`](https://developer.android.com/reference/android/content/SharedPreferences.Editor#commit()), order included | With the shared crate: `config` holds the record |
| **Linux** (`secrets.rs`, `secret_encoding.rs`) | One Secret Service item per account holding the TOML document as a `base64:` line, plus an index item | Each item yes with [GNOME Keyring](https://gitlab.gnome.org/GNOME/gnome-keyring/-/blob/main/pkcs11/gkm/gkm-transaction.c) and `oo7`'s file backend, which write aside and rename; other keyrings are unknown. Record and index are two writes | With the shared crate, inside the same `base64:` line |

- **One format change per host.** Windows changes first because its write is not atomic. It does not change again
  when refresh moves to the shared crate (`engine-oauth`): that adds optional members.
- **The others wait**, since the record gives them nothing until something keeps refresh state. Their change takes
  two releases as in section 4, brings `replace(id, change)` and the store lock with it, and needs no slots. The two
  shapes cannot be confused: a record starts with `{` and no TOML document does.

## 6. Tests

The slot logic is WinUI-free files (`Services/Credentials/`) linked into `Mailcal.Tests`, which loads no native
library. It takes the Credential Manager calls and the mutex as interfaces, section 4's two conversions as
delegates (the tests pass simple ones), and whether it is the reading or the writing release as a parameter. The
store in memory can stop at, tear, or refuse any call.

1. **Vectors** of section 3, encoded and decoded.
2. **Kill at every call**, and again with that call tearing its blob: replacing (growing, shrinking, one chunk and
   several), first write, migration followed by a new value, and each kind of erase. A new store object reads the
   whole old or the whole new value, and the next write and erase work. An interrupted erase never brings a value
   back. For accounts this is the writing release's test; for the index, both releases'.
3. **Every call refused**, writes in the old format included: the operation reports it, or logs it where section 3
   says so, and the same reads hold. The same with an allowance that ends at any point of a write, and an erase with
   none left. A
   case of its own: an erase has committed and `a0` cannot be deleted. The empty value stays, the account is not
   listed, a new one can be stored under its id, and the next listing that can delete finishes the erase.
   A call that is acknowledged and not done, at every write and delete of each operation, is reported or costs
   nothing (`ALostCallIsReportedOrCostsNothing`). A read-back refused once is no refused change
   (`AReadBackRefusedOnceIsNoRefusedChange`).
4. **Chunk 0 of the old entry cannot be deleted**: no other chunk is deleted, the account reads whole, a write goes
   to the old entry and is read back, and a later launch migrates it. An erase then fails with the value whole.
5. **Kill during migration, then the reading code of the release without slots** (copied into the test): at every
   call it reads the old value or nothing, never an earlier token than the one stored.
6. **Index** torn, missing, not JSON, or one id short: every account is listed, and the next add keeps them all;
   also for the old index, which a launch of either release repairs, so that the code without slots lists every
   account again. A failed listing is an error and writes no index. An add that the release without slots did not
   finish is no account, and an entry that is named, whole, or has no index to ask is one.
7. **The old index's life**: with one password account whose old entry stays, adding another account keeps the old
   index, and the code without slots still lists the first. It goes with the last old entry.
8. **Two processes, or threads, on one slot**: the operations run one after the other, both accounts added are
   listed, and an abandoned mutex is taken over.
9. **Slot choice**: the higher sequence wins; a valid slot wins over a torn one with a higher sequence; both torn is
   damaged; `a0` alone is nothing at sequence 1 and damaged above it; equal sequences are one value or damaged; a
   damaged value can be written and erased.
10. **Going back**: every row of section 4's table, the removal in the release without slots and the identical password
    document included. A record with every member of section 1 opens in both releases.
11. **Newer** (`v` of 2, and `CRS2`), **unreadable and damaged**: nothing is presented, each is handed on as an
    empty document, and its bytes are kept. As the only account, each does what the table in section 3 says, an old
    entry included. In Rust: such a list raises `AccountsSkipped` with the right count and
    does not read as a first run.
12. **Names**: ids ending in `:8080`, `:443` and `:1` in slots, and as old entries the old index names.
13. **The conversion** (Rust, `mailcal-account`): for each of the six tables and a password account the document
    comes back equal and `host_data` holds no refresh token; the writing rules of section 1; a name that occurs
    twice is unreadable.
14. **Late writes** (Rust, `mailcal-bindings`), each for a mail account, a Zoom account and the Allodia account: a
    change held between memory and the store while a token rotates leaves the rotated token stored; a rotation after
    a removal or disconnect stores nothing; one of an old sign-in after a new one leaves the new one stored. Two
    link changes over the same accounts in opposite order both finish. A replacement that does not connect leaves
    the earlier sign-in stored, with a rotation that arrived meanwhile. The second step of each race starts to wait
    for the first before that one is let go, so no case passes by timing. The same between two cores of one data
    directory, and for a core opened from a document read before another core stored or erased the account and was
    dropped. A store that refuses a number of times: the token is stored without another change, the newest one is,
    and not after a removal or a new sign-in; also when the core it was refused to is gone. The test ends each wait
    itself. As the app closes, what is unsaved is offered once, nothing is asked while all is stored, and a store
    that does not answer holds up neither that nor the end of a core, a write under way or waiting for its turn
    included. What a person declined is offered once more after five minutes, then only with the next change and as
    the app closes, and one declined account at a time
    (`what_a_person_declined_twice_is_offered_with_the_next_write_and_by_no_timer`,
    `a_person_is_asked_about_one_declined_account_at_a_time`). The notice that says so, and its Retry, are
    `app_unsaved_sign_ins_tests.rs`. A refused erase is made again, unless the account was
    added again (`an_erase_the_store_refused_is_made_again`,
    `an_account_added_again_is_not_erased_for_the_one_before`). Once the host has removed everything it stores,
    neither a core still open nor a refused token brings an account back. A new sign-in the store refuses leaves an
    entry the launch could not read. A Zoom account whose disconnect was refused keeps its token to be stored. A
    document of another process handed in twice stays the one that is used. A config tried again after its token was
    renewed presents the newer one, for an account being added and one being replaced. Every test fails on a log
    line written under a lock.
15. **A settings change during a refresh**: today, the stored document has the new token and the new setting. With
    the shared crate, the change does not wait for the request, and the commit keeps it.
16. **Clock and age rules** of section 1, one case per row, with the shared crate.
17. **A real Credential Manager**, in a dev namespace: a process killed between and during writes of a record of
    three chunks, two processes writing at once, and a payload of exactly 2,048 bytes. Twenty large accounts are a
    case that runs only when asked for (`-explicit only`), because of the allowance in section 3.
18. **A listing that fails at launch** (`Mailcal.UiTests`, first run): the window says so and offers Retry, never the
    welcome screen, account setup or Settings; Retry says it again while the listing fails, then with the way out and
    its link under it, which are absent before and for a newer release's accounts; and it opens the app once it
    does not. An only account of a newer release asks for an update, and a damaged one ends on account setup, in either
    format. An entry of the core's own that cannot be read is a first run.
19. **The real conversions, called from C#** (`MailcalVerify`): a document comes back, and a newer record is refused.
20. **The ways out of the Windows app** (`Mailcal.UiTests`, first run): a renewed sign-in still being stored as the
    window closes, or as the Windows session ends, is stored before the app lets go; one that is refused is logged, as
    the window closes and at the relaunch from Settings.

`Mailcal.UiTests/Driver/StoredAccounts.cs` plants old entries, which both releases read; its `Remove` must also
delete slots. `clear-dev-namespace.ps1` deletes by prefix and needs no change.

## 7. Open questions

| Question | Recommendation, as written above |
|---|---|
| Listing by enumeration can bring back an account that an earlier index loss hid | Accept it: the person can remove it, and the alternative is losing it for good |
| How many credentials may one user hold? | Not stated in the documentation cited here. Measured on one machine: twenty accounts of 4 chunks in each of 2 slots fit (160 credentials, 341 kB), and the user's allowance ends near 480 kB beside 84 other credentials. Measure again before a record grows |
| Should the previous slot be wiped after a commit, since it holds a replaced token? | No. It is as protected as the current one, and is the only copy if the current one is damaged |
| Is seven days the right age for stored refusals? | Yes, to begin with. Shorter, and somebody who opens the app briefly once a week is never asked to sign in; longer, and an old count lasts longer. The tighter alternative: the host records which release ran last, and a reader clears `refusals` when that one kept no refresh state. It changes the reader only, not the format |
| [`provider-oauth.md`](provider-oauth.md) rule 4 says access tokens are never stored. Does that stay? | No. The change that first stores one changes that rule with it |
| Are other Linux keyrings (KWallet) atomic for one item? | Unknown. Test before Linux stores refresh state; fall back to section 3's slots if not |
