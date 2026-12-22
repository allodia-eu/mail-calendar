# The stored credential record

How a credential is written down, what a host's secure store must promise about it, and how Windows keeps that promise.
When a credential is created, replaced or erased is the core's decision ([`provider-oauth.md`](provider-oauth.md) rule
5); this document governs the bytes. No host writes this record yet; section 5 says what each stores today.

## 1. The record

*This section names no product and no platform, so that it can be used elsewhere unchanged.*

One sign-in is one record, **always replaced whole**: nothing edits it in place, and no part of it is stored twice. A
time is an integer: seconds since 1970-01-01T00:00:00Z, by the device's clock.

| Member | Type | Meaning | Written by |
|---|---|---|---|
| `v` | integer | Format version: `1` | every writer |
| `generation` | integer, 1 or more | Which sign-in this is. Raised when a person signs in again, never lowered while a record exists. A writer that cannot tell a rotation from a new sign-in raises it whenever `refresh_token` changes | every writer |
| `refresh_token` | string, not empty | The only refresh token to present. Absent when the credential is not a grant (a password, an API key) | every writer that has one |
| `host_data` | string | The host's own document about this sign-in, never read by the refresh library and carried through each of its writes. It never holds a refresh token | every host that has one |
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

A host that refreshes with its own code writes the first four only. It keeps its count of refusals and the time of the
first in its own settings, never here, so that one count never has two owners. A host that hands its refresh to the
library drops its count; the library starts at none, which can only make it ask later.

### Serialisation

One JSON object (RFC 8259) in UTF-8, with no byte order mark and nothing after it. The names above, exactly, each at
most once, in any order. Integers from 0 to 2^53 - 1, with no fraction or exponent. An absent member is left out; a
reader takes `null` as absent.

A grant whose refresh has just been sent:

```json
{"v":1,"generation":3,"refresh_token":"rt-example-2","access_token":"at-example-7","obtained_at":1798000000,"expires_at":1798003600,"sending":{"tries":1,"last":1798002700},"host_data":"[example]\nemail = \"alice@example.org\"\n"}
```

### Reading

1. **`v` is above the reader's own**: the record is *newer*. The reader presents nothing from it, does not replace it,
   and does not fall back to any older copy: an older copy may hold a token the issuer has already replaced. It reports
   that a newer release stored this sign-in.
2. **Not JSON, no `v`, or a member of the wrong type**: the record is *unreadable*. Nothing is presented. A new sign-in
   may replace it. Only `v` and `generation` are required, and a member the reader does not know is ignored.

### Writing

1. **`refresh_token` changed**: write only what is known about the new token. Every other member but `v`, `generation`
   and `host_data` described the old one and is dropped.
2. **`refresh_token` unchanged** (only `host_data` changed, say): keep every other member as read, unknown ones
   included.
3. **An answer that arrives late is dropped** unless the stored record still has the `generation` and the
   `refresh_token` the request was made with.

So a release that keeps no refresh state can replace a record that has some. The state it leaves may be out of date,
which costs a refresh, a wait or a repeated notice, never a replaced token. A new optional member needs no new `v` if a
reader that ignores it still presents only the current refresh token. Anything else raises `v`, and a release that reads
the new `v` ships before the one that writes it.

## 2. What a host provides

Three operations on one record, named by an id. The host's store does not interpret the bytes.

| Operation | Success means | Failure means |
|---|---|---|
| `read(id)` | the whole record, or that there is none | the store could not be asked, or what it holds is damaged or newer. **Never reported as "there is none"** |
| `replace(id, bytes)` | every later `read`, in any process, gives `bytes` | `read` gives the whole old or the whole new record. The caller reads again before deciding anything |
| `erase(id)` | every later `read` says there is none. Erasing what is absent is a success | the record is whole, or gone |

**Atomic** means: after the process is killed at any point inside an operation, `read` gives the whole record from
before it or the whole record from after it. Never a mixture, an error, or a third, earlier record. A power failure is
outside this promise.

- The host runs one operation on a record at a time. Whoever reads, changes and replaces holds a guard over all three,
  also for a change to `host_data` alone: without it, the change can put a replaced refresh token back.
- A store shared by several machines also makes `replace` conditional on the `generation` and `refresh_token` it
  replaces. A record's bytes are never logged, and an id only by its handle ([`logging.md`](logging.md)).

## 3. Windows: two self-checking slots

A credential blob holds at most `CRED_MAX_CREDENTIAL_BLOB_SIZE`, 5 × 512 = 2,560 bytes
([`CREDENTIALW`](https://learn.microsoft.com/en-us/windows/win32/api/wincred/ns-wincred-credentialw)), so a record can
need several. [`CredWriteW`](https://learn.microsoft.com/en-us/windows/win32/api/wincred/nf-wincred-credwritew) replaces
one and promises nothing about being interrupted. Each value is therefore kept in two slots, `a` and `b`. A write fills
the slot that is not current, and becomes the value when its last chunk lands.

In the names below, `<prefix>` is today's: the application id and `:`, then the dev namespace and `:` in a harness run.

| Credential | Target name |
|---|---|
| Chunk `n` of an account's slot | `<prefix>record:<a or b>:<n>:<id>` |
| Chunk `n` of the index's slot | `<prefix>record-index:<a or b>:<n>` |
| Old account entry (today's) | `<prefix>account:<id>`, then `<prefix>account:<id>:1`, `:2`, … |
| Old index (today's) | `<prefix>account-index`, then `:1`, `:2`, … |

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
| 20 | 32 | `superseded`: SHA-256 of the old entry this value replaced (its chunks joined), or zeros |
| 52 | 32 | `check`: SHA-256 of chunk 0's header with these 32 bytes zero, then the whole payload |

The payload is a record of section 1; for the index, a JSON array of ids in the order the accounts were added; for an
erased value, nothing (length 0, one chunk). A value that needs more than 64 chunks is refused before anything is
written. Test vectors, with `superseded` all zeros:

| Payload | Sequence | Header bytes 0 to 19 | `check` |
|---|---|---|---|
| `{"v":1,"generation":1,"refresh_token":"rt-2"}` (45 bytes) | 7 | `4352533100000001 0000000000000007 0000002d` | `560b40c40e2562c4f1f6d61d9a25b1222903075c10e6610127d11df1522be173` |
| empty | 8 | `4352533100000001 0000000000000008 00000000` | `3280e6f656bfa01479a0aeb5be28c189d0639176a3f64ef42bc9baa3d6201ff6` |
| 5,000 × `x` (blobs of 2,132, 2,132 and 988 bytes) | 9 | `4352533100000003 0000000000000009 00001388` | `84c009154e2b7072a31ac314fd36559be56dc6f6e95b25ee3bdea9c49650d20a` |

### Reading one value

1. A slot is **valid** when chunk 0 exists, every chunk it counts exists, all headers agree but for the index, each
   index matches its name, the sizes add up, and `check` matches. Chunks beyond the count are ignored.
2. The valid slot with the higher sequence number is **current**. A torn or missing slot is passed over: it is a write
   that never finished.
3. Chunk 0 of either slot starts with `CRS` and another digit: the value is *newer* (section 1).
4. An **old entry** exists when its chunk 0 does. With no valid slot, it is the value. With one, it is a leftover to
   delete if its SHA-256 equals the current slot's `superseded`. If it differs, a release that knows no slots wrote it
   later, and it is the value: the slot's token belongs to an earlier sign-in and is not used, even if the old entry
   cannot be read.
5. Current with length 0: there is no record.
6. No valid slot and no old entry: there is no record if no chunk 0 exists, or only slot `a`'s (a first write that never
   finished, logged); otherwise the value is damaged, also logged.
7. `CredReadW`, `CredDeleteW` and `CredEnumerateW` answer `ERROR_NOT_FOUND` for "none". Every other error is a failure
   of the operation, never an absence.

### Writing one value

1. Read as above. Newer: refuse. Otherwise the target is the slot that is not current (`a` when none is), and the
   sequence is the current one plus 1, or 1.
2. `superseded` is the SHA-256 of the old entry if there is one, else the current slot's.
3. Write chunks 0 to the last, in that order. **The last one is the commit.** A refused write stops here and reports
   failure; the current slot was not touched.
4. Read the slot back. Not valid: report failure and delete nothing.
5. Delete the old entry if there is one: chunk 0 first, then the rest from the highest down to 1.
6. Delete the written slot's surplus chunks, from the highest down. A failure in 5 or 6 is logged and does not fail the
   write.

### Erasing one value

1. With no valid slot: delete the old entry as in step 5 above, whose chunk 0 is the commit, then any other chunks, and
   stop.
2. Write a value of length 0, by steps 1 to 4 above. **This is the commit.**
3. Delete the old entry (chunk 0 first), then the other slot, then this slot, each from the highest chunk down. Chunk 0
   goes last, so the next listing finds an interrupted erase and finishes it. A failed delete is logged. A record with a
   newer `v` can be erased; a newer slot layout cannot, and the erase is refused.

### The index holds the order, nothing else

- **The accounts are the ids found by listing** `<prefix>record:a:0:*`, `<prefix>record:b:0:*` and `<prefix>account:*`
  with `CredEnumerateW`, less those that read as erased. In the last list a name ending in `:1` to `:63` is a chunk,
  unless the old index names it as an id.
- The index sorts them: ids in the new index first, then those only the old index names, then the rest by ordinal
  comparison. An indexed id with no credential is skipped, as today.
- A missing or unreadable index costs the order and no account. It is written again, from the listing, at the next
  change to the set of accounts. A listing that fails is an error, never "no accounts".
- Adding writes the record, then the index. Removing erases the record, then writes the index. A refused index write is
  logged and the operation succeeds.
- One process-wide lock covers every operation, listing included, because the core calls from its own threads.

### A kill between every two writes

`a` is current with sequence 7 and `b` holds 6; `O` is an old entry of chunks `O0` and `O1`.

| Operation | Killed | Read gives |
|---|---|---|
| Replace, in chunks `b0`, `b1` | before `b0` | whole old (`a`, 7) |
| | inside or after `b0`, or inside `b1` | whole old: `b` mixes 8 and 6, or has a torn blob, so it is not valid |
| | after `b1`, or between deletes of surplus chunks | whole new (`b`, 8): surplus is beyond the count |
| First write to `a`, over `O` | before the last chunk of `a` has landed | whole old: no valid slot, so `O` |
| | after it, or after deleting `O0` or `O1` | whole new: `O` matches `superseded`, then has no chunk 0 |
| Erase | before the empty value lands in `b` | whole old |
| | during any delete of the old entry or of `a`, then of `b` | no record: `b` is current and empty, then nothing is left |

Between the record and the index, or inside the index write: an added account is listed last, and a removed one is gone,
its id in the index skipped.

## 4. Reading before writing

Two releases, in this order; the second ships only once the first is the released version.

| | Today's release | The **reading** release | The **writing** release |
|---|---|---|---|
| Reads | old entries | old entries and slots, by section 3 | the same |
| Lists accounts | from the old index | by enumeration, both indexes for the order | the same |
| Writes an account that has a slot | does not see it | slot | slot |
| Writes an account that has no slot | old entry | **old entry** | **slot**, then deletes the old entry |
| Writes the index | old index | the new index if it exists, else the old | the new index |
| Erases | old entry | both | both |

The two differ in one constant: whether a value with no slot gets one. The reading release contains the whole slot
writer, because **a value never goes back to the old format**: a rotated token in an old entry beside a slot would leave
two tokens and no safe way to choose. **Migration** happens per account, at its first write. An account that is never
written (a password account) keeps its old entry and stays readable. The old index is deleted once the new one exists
and no old account entry is left.

**The record and the core.** Today the core hands the host one TOML document per account, with the refresh token inside
it. The core, not the client, converts it: `refresh_token` in `[microsoft]`, `[google]`, `[zoom]`, `[allodia]`,
`[oauth]` or `[jmap.oauth]` becomes the record's `refresh_token`, and the rest of the document is `host_data`.
`mailcal-bindings` exports two functions, from the reading release on:

- `credential_record_from_config(config_toml, current: Option<bytes>) -> Result<bytes>` applies the writing rules of
  section 1. `current` is the record in the current slot, if any. It fails when that record is newer, and the store then
  refuses the write.
- `config_from_credential_record(bytes) -> Config(toml) | Newer | Unreadable`. A document with one of those tables and
  no token to put in it is `Unreadable`.

`AccountCredentialStore` and `CredentialStore.Configs()` keep handing over the TOML document. An account that reads as
newer, unreadable or damaged is left out and logged, and its bytes are kept.

**Going back a release**, each time after the later one renewed the sign-in:

| From | To | Result |
|---|---|---|
| writing | reading | Reads the slot, presents the current token, and writes the next one to the slot |
| later, with refresh in the shared crate | writing or reading | Reads `refresh_token` and `host_data` of the same record and ignores the rest |
| writing | today's | Does not see migrated accounts, whose old entries are gone, so it presents no replaced token. The accounts return after the next update. If the person signed in again meanwhile, that old entry differs from `superseded` and wins |

One gap is left: a kill between the commit and the delete of `O0`, followed by going back to today's release without
starting the writing release again, leaves today's release a replaced token.

## 5. The hosts

| | Stored today | Is one write atomic today? | Changes to this record |
|---|---|---|---|
| **Windows** (`CredentialStore.cs`) | One TOML document per account in 2,048 byte chunks, plus an index (JSON array of ids), in Credential Manager | **No**: chunks are overwritten in place, for both | **Now**, in the slots of section 3 |
| **macOS, iOS, iPadOS** (`KeychainHelper.swift`) | One Keychain item per account holding the TOML document, plus an index item | Each item yes: `SecItemUpdate` in place, by Apple's source ([iOS](https://github.com/apple-oss-distributions/Security/blob/main/keychain/securityd/SecItemDb.c), [macOS file keychain](https://github.com/apple-oss-distributions/Security/blob/main/OSX/libsecurity_filedb/lib/AtomicFile.cpp)), not its documentation. Record and index are two writes | With the shared crate |
| **Android** (`AccountVault.kt`, `KeystoreSealer.kt`) | Every account in one JSON array of `{id, config}`, sealed with AES-GCM, in one preference | Yes: one [`commit()`](https://developer.android.com/reference/android/content/SharedPreferences.Editor#commit()), order included | With the shared crate: `config` holds the record |
| **Linux** (`secrets.rs`, `secret_encoding.rs`) | One Secret Service item per account holding the TOML document as a `base64:` line, plus an index item | Each item yes with [GNOME Keyring](https://gitlab.gnome.org/GNOME/gnome-keyring/-/blob/main/pkcs11/gkm/gkm-transaction.c) and `oo7`'s file backend, which write aside and rename; other keyrings are unknown. Record and index are two writes | With the shared crate, inside the same `base64:` line |

- **One format change per host.** Windows changes first because its write is not atomic. It does not change again when
  refresh moves to the shared crate (`engine-oauth`): that adds optional members.
- **The others wait**, since the record gives them nothing until something keeps refresh state. Their change takes two
  releases as in section 4, and no slots. The two shapes cannot be confused: a record starts with `{` and no TOML
  document does.

## 6. Tests

The slot logic is a WinUI-free file linked into `Mailcal.Tests`. It takes the Credential Manager calls as an interface,
so tests run on a store in memory that can stop at, or tear, any call, and section 4's constant as a parameter.

1. **Vectors** of section 3, encoded and decoded.
2. **Kill at every call**, and again with that call tearing its blob: replacing (growing, shrinking, one chunk and
   several), first write, first write over an old entry, erase with and without an old entry. A new store object reads
   the whole old or the whole new value, and the next write and erase work. An interrupted erase never brings a value
   back. The same with every call refused instead: the operation reports it.
3. **Index** torn, missing, not JSON, or one id short: every account is listed, and the next add keeps them all; also for
   an old index. A failed listing is an error and writes no index. Two threads adding accounts: both are indexed.
4. **Slot choice**: the higher sequence wins; a valid slot wins over a torn one with a higher sequence; both torn is
   damaged, not absent. An old entry whose digest matches is deleted; one that differs wins.
5. **Going back**: the writing release migrates and renews; the reading release reads that token and renews it in the
   slot; the writing release reads that one. Today's reading code (copied into the test) finds no entry after migration.
   A record with every member of section 1 opens in both releases.
6. **Newer**: with `v` of 2 and with `CRS2`, nothing is presented and a write is refused; only the first can be erased.
7. **Names**: ids ending in `:8080`, `:443` and `:1` in slots, and as old entries the old index names.
8. **The record** (Rust, beside the two functions): for each of the six tables and a password account the document comes
   back equal and `host_data` holds no refresh token; section 1's writing rules.
9. **A real Credential Manager**, in a dev namespace: a process killed between and during writes of a record of three
   chunks, and a payload of exactly 2,048 bytes.

`Mailcal.UiTests/Driver/StoredAccounts.cs` plants old entries, which both releases read; its `Remove` must also delete
slots. `clear-dev-namespace.ps1` deletes by prefix and needs no change.

## 7. Open questions

| Question | Recommendation, as written above |
|---|---|
| Does the account's own document belong in the record? | Yes, as `host_data`. The client id, token endpoint and refresh token must change together, and two entries could be separated by a kill. The cost is that changing a setting takes the refresh guard |
| Must the reading release write slots at all? | Yes, for an account that already has one. Writing the old format there would leave two tokens with no safe order |
| Listing by enumeration can bring back an account that an earlier index loss hid | Accept it: the person can remove it, and the alternative is losing it for good |
| When may the reader of the old format go? | Not before a release has migrated every account at launch, password accounts included. Decide that separately |
| How many credentials may one user hold? | Not stated in the documentation cited here. A grant with an access token may take 4 chunks in each of 2 slots. Test 20 such accounts on a real machine before the writing release |
| What does the window show when the listing fails? | The setup form with an error of its own, as when the core cannot open today: the stored accounts could not be read. An account added there costs the others nothing, since the index holds only the order |
| Should the previous slot be wiped after a commit, since it holds a replaced token? | No. It is as protected as the current one, and is the only copy if the current one is damaged |
| [`provider-oauth.md`](provider-oauth.md) rule 4 says access tokens are never stored. Does that stay? | No. The change that first stores one changes that rule with it |
| Are other Linux keyrings (KWallet) atomic for one item? | Unknown. Test before Linux stores refresh state; fall back to section 3's slots if not |
