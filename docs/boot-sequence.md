# Boot sequence: the foreground app and the background worker

Both mobile and desktop hosts construct the core twice in a device's life, from two different
places, and the two constructions have different jobs:

| | **Foreground app** | **Background worker** |
|---|---|---|
| Entry point | `MailcalApp::new_accounts` | `MailcalApp::new_background_worker` |
| `BootMode.start_live_sync` | `true` | `false` |
| Who calls it | the app process at launch | Android WorkManager · iOS `BGAppRefreshTask`, when the app is **not** running |
| Lifetime | the session | one bounded pass, then the process is suspended or killed |
| First obligation | paint cached mail **now** | fetch new mail inside the OS's window |

They share one function (`boot::build_accounts`), and that is right: the store, the engine, the
credential path and the account registry must behave identically or the app that reads a mailbox and
the worker that fills it will disagree. What they differ in is **when the network is dialed**, and
that difference is where a two-day-fatal bug lived for a year.

This document draws both, records the invariants boot must not break, and ends with an honest
assessment of whether the shape is right.

---

## The invariants

Four properties. Break any of them and the failure is silent for hours and then permanent.

1. **An account is in the registry before anything dials it.** A dial refreshes, a refresh can rotate
   the refresh token, and the token sink can only re-serialize a rotation into a config it can *find*.
   See [`provider-oauth.md`](provider-oauth.md) rule 5.
   → *Enforced by the type:* `AccountDial`'s only constructor is `AccountRegistry::dial`.
2. **Exactly one token source per account, ever.** Two sources over one refresh token are two
   independent refreshers of one credential, which is the replay a ratcheting server revokes a grant
   for.
   → *Enforced by construction:* `prepare_stored_account` builds it, the registry holds it, and the
   dial `Arc`-clones that one rather than building its own.
3. **Nothing writes a config that was parsed before a dial.** A rotation during the dial has already
   advanced the registry's copy; re-inserting the pre-dial config puts the spent token back.
   → *Enforced by omission:* the registry has no `insert`, and committing a registration writes
   nothing back.
4. **The credential store is live before the first refresh can be.** Hence a constructor parameter
   rather than a setter: a production Android launch measured the first refresh **6 ms** after the
   constructor returned, with the host still blocked inside it.
   → *Enforced by the signature:* there is no setter to forget.

---

## Both modes, after the refactor

They now differ in **one** thing (when the dial happens), which is what `BootMode` always claimed.
Everything before that point is the same code:

```mermaid
flowchart TD
    A["device timezone · install host logger · build runtime"] --> B["AccountRegistry::new"]
    B --> C["token sink built over the registry + the host store"]
    C --> D["prepare_accounts: per account, NO NETWORK<br/>parse · derive id · build the ONE token source<br/><b>pre_register</b> → the entry exists"]
    D --> E{"BootMode.start_live_sync"}

    E -->|"true · foreground app"| F["return placeholders<br/><i>cached mail is paintable</i>"]
    F --> G["Engine::open · abandon leases · App::new<br/>prime_snapshot · spawn prime_calendar"]
    G --> H["constructor RETURNS: host paints"]
    H --> I["retry_connections → reconnect_all<br/><b>3 at a time</b> · registry.dial(id) → run()"]
    I --> J["per account as it lands:<br/>add_account_deferred → catch-up sync<br/>start IDLE watches / poll · or badge / prompt"]

    E -->|"false · background worker"| K["dial_registered<br/><b>3 at a time</b> · registry.dial(id) → run()"]
    K --> L["classify: live account, or its placeholder<br/>+ unreachable / calendar-only detail"]
    L --> M["Engine::open · abandon leases · App::new<br/>prime_snapshot ⚠ · spawn prime_calendar ⚠"]
    M --> N["run_background_sync(budget)"]

    style D fill:#1a4d2e,color:#fff
    style I fill:#1a3a5c,color:#fff
    style K fill:#1a3a5c,color:#fff
    style M fill:#5c4a1a,color:#fff
```

The green step is where the invariants are established, for both modes at once. The blue steps are the
same function. ⚠ marks the two steps a background pass cannot read.

### What a dial is now

```mermaid
sequenceDiagram
    participant C as caller<br/>(boot · reconnect · add · re-auth)
    participant R as AccountRegistry
    participant D as AccountDial
    participant AS as authorization server
    participant K as OS secure store

    C->>R: pre_register(id, config + its ONE token source)
    R-->>C: Registered
    C->>R: dial(id)
    Note over R,D: the ONLY constructor of an AccountDial.<br/>No entry → no dial → nothing to run.
    R-->>C: AccountDial (a snapshot; no lock held)
    C->>AS: run() to mint an access token
    AS-->>C: access token + ROTATED refresh token
    C->>R: rotate_refresh_token(id, new)
    R->>K: persist the re-serialized config
    C->>R: commit(Registered)
    Note over R: consumes only the rollback token.<br/>The pre-registered entry stays untouched.
```

### Before: the ordering that killed a real account

Kept because the failure is the reason for every shape above. The headless worker dialed under one
unbounded `join_all` *before* any account was registered, so the sink found no entry, and the loop that
registered them afterwards re-inserted the config the dial had parsed, over the rotation the sink had
managed to persist.

```mermaid
sequenceDiagram
    participant B as build_accounts
    participant R as registry (a HashMap)
    participant S as token sink
    participant AS as authorization server
    participant K as OS secure store

    B->>AS: join_all → connect every account (unbounded)
    Note over B,AS: no registry entry exists yet
    AS-->>B: access token + ROTATED refresh token
    B->>S: refresh_token_rotated
    S->>R: look up account
    R-->>S: not found
    S--xK: nothing written, the rotation is LOST
    B->>R: insert(id, the dial's config)
    Note over R: carrying the token the server<br/>has already replaced
    Note over B,AS: next launch presents it → grant revoked
```

Observed: one cold pass at `07:34:31` dropped exactly two rotations; the account was dead by
`08:39:56`. Microsoft survived the same 70 ms because it leaves a superseded token valid, and Google
does not rotate on a refresh grant at all, so the only provider that could expose this was the only
one that lost an account.

---

## What the refactor changed, and what is left

### Done

| | Before | After |
|---|---|---|
| Assemblers of "open an account of family X" | **4**, over 12 call sites | **1** (`AccountDial::run`) |
| Registry | `Arc<Mutex<HashMap<…>>>` alias; `insert` open to every module | a type with `pre_register` / `commit` / reads; **no** `insert`, no `get_mut` |
| "Registered before dialed" | a rule in a doc, held by four copies independently | a type: `AccountDial` has one constructor, and it reads the registry |
| Writing a stale config back | possible, and done, in two paths | no method exists that can |
| Foreground dial concurrency | sequential: the 5th account waited for 4 logins | 3 at a time |
| Headless dial concurrency | unbounded `join_all`: bursts of 10–11 sockets | 3 at a time |
| `HostConnector`'s own 4-variant enum | a 5th hand-rolled copy | uses the dial snapshot |

### Still open

- The headless pass primes a snapshot and a calendar it cannot read.
- **`collect_new_inbound` reports cached mail newer than the mark**, whether or not this pass synced
  anything. Not a bug on its face (mail the user was never notified about should not be swallowed),
  but 74 notifications at once is not a design either.

### What is already right, and should not be "improved" away

- **Cached mail is painted before any socket opens.** The foreground boot returns placeholders
  precisely so first paint does not wait on a login; that was the cure for a multi-second
  "Connecting to your account…" wait. Do not let a refactor put the dial back on the critical path.
- **The calendar primes off the boot path.** The mail list is the primary surface and must not wait for
  one the user has not opened.
- **The credential store is a constructor parameter.** Two clients previously installed it from a
  UI-thread post, so whether a rotation was saved depended on whether the main thread had had a turn.
  There is no setter now, and there should never be one again.
- **A dial failure keeps the account.** It stays listed as its placeholder with an outage badge and
  re-dials later, rather than vanishing: the difference between "my server is down" and "the app lost
  my account".

---

## Hosting the constructor: the launch view

Opening the engine is part of the foreground constructor, and after an update it includes the
store's migrations, so `new_accounts` can take seconds. These rules bind every client:

1. **The constructor runs off the UI thread.** The window is up and responsive while it runs
   ([`architecture.md`](architecture.md): a blocking binding is called off the UI thread). The
   credential store is still handed to the constructor, never set afterwards from a UI-thread
   post (invariant 4).
2. **Until it returns, the window shows the launch view.** For the first
   `launch_status_after_ms()` (2 s, exported by the core) that is a blank page: a normal open
   ends inside it (60 launches of a five-account desktop store took 28 ms to 1.1 s), and a label
   raised and removed within it reads as flicker. A store migration after an update outlasts it.
   After that the view shows a centred progress indicator and `status_opening_mailbox` ("Opening
   your mailbox…").
   Not `status_connecting`: no account has been dialled yet, and what the user waits for is the
   store.
3. **When it returns, the launch view gives way** to whatever the client would otherwise show
   first (the welcome screen, account setup or the mailbox). A constructor that failed shows
   `status_connect_failed`, as before.
4. **A credential store that cannot be read is not an empty one.** Only the store's own "not
   found" means nothing is stored. After any other failure (a locked keychain, a refused prompt)
   the client opens no core, writes nothing derived from the failed read, and never shows the
   welcome screen or account setup, which would read as every account having gone. It says so
   (`status_accounts_unreadable`) with a way to try again, in the same view as a failed
   constructor.
   - **The store's own list of its entries decides which accounts there are.** An index of ids kept
     beside them is their order and nothing more: one that cannot be read, or cannot be written
     after an add, is logged and stops nothing, and one that can be read never stands in for a list
     that failed. The core purges what it holds for an account it is not given
     (`boot_purge.rs`), its queued changes included, so a short list costs more than a launch that
     stopped. Linux asks for the list a second time, so one that fails in passing leaves no account
     out. If that fails too, the accounts the index names are read one by one, and one entry is
     handed on as unreadable whatever they give: beside such an entry the core purges nothing. With
     no mail account among them the read has failed.
   - **One account's entry that cannot be read does not stop the launch.** It is handed on as an
     empty config, which the core leaves out and reports ([`notices.md`](notices.md),
     `AccountsSkipped`), and beside which it purges nothing.
   - **With no mail account left to read, refused and damaged part ways.** An entry is refused when
     the store did not answer for it: it is locked, or its key cannot be used now. It may be whole,
     so one refused entry that may be a mail account makes the read a failed one, with Retry. An
     entry is damaged when the store answered and what it gave cannot be decrypted, decoded or read
     by the core. Asking again gives the same, so the launch goes on: the client hands the entry on
     as an empty config, or as it is, keeps it in the store, and shows account setup, neither Retry
     nor an empty mailbox. Signing in to that account again replaces the value, and until then the
     core purges nothing it holds for it. Only a config a plain-text keyring cut short is removed
     ([`notices.md`](notices.md)). A store that is damaged as a whole names no entry to keep
     or replace, so it counts as refused.
     - **An entry a newer release stored is neither**: it is whole, and an update opens it. With no
       mail account left to read and none refused, the same view says so and asks for an update
       (`status_accounts_newer`), with Retry and without the way out below, which would delete it.
       Beside damaged accounts it comes first. Only Windows can meet one, because only its store
       names the version it is in ([`credential-record.md`](credential-record.md)).
     - **Android's store of an earlier release counts as refused when it is damaged throughout**, that
       is when it holds a damaged mail account and none that can be read. Setup's first save would
       write the vault, a written vault means the move is done, and the next launch would delete the
       store, the only copy.
     - **On Linux a damaged item in a sandbox's keyring file is removed when its account is saved or
       removed**, because `oo7` neither replaces nor deletes one. Only that item goes; another
       damaged one stays and is still reported.
     - **On Android removing the last mail account that can be read removes the damaged ones too.**
       Nothing recoverable goes: the vault holds such an account as an id and an empty config, since
       the key that opened the others did not open it, and its mail is on the server. Changes still
       queued for it are purged at the next launch. On Linux they stay, because there an entry the
       core cannot read may be one a later version can.
   - **An entry of the core's own is not a mail account** (the Allodia sign-in, the own endpoint's
     key, a Zoom account's), so one that stays refused never stops a launch: with no mail account
     beside it the client shows account setup. An entry that was read is told by its content
     (`is_reserved_config`), one that was refused by its id (`is_reserved_id`).
   - **The read runs off the UI thread, behind the launch view,** as the constructor does: a store
     may hold the call while it asks for a password, and a retry must be seen to be working
     ([`waiting.md`](waiting.md)). A second retry pressed meanwhile starts nothing: two cores must
     not open one store.
   - **Settings is not offered until the launch has succeeded,** because its Add account is account
     setup by another way in.
   - An iPhone or iPad also tries again when the app becomes active, because its Keychain answers
     nobody between a restart and the first unlock. The Mac does not: a cancelled password prompt
     makes the app active, which would raise it again.
   - **The one exception is a store that can never be opened again.** Android's vault is sealed
     under a key the device never backs up, so on a restored device the key is missing or does not
     match, and no retry can mend it. The client discards that vault, logs that it did, and shows
     account setup. Only an answer counts, never a failure to answer: the Keystore holds no such key
     (`getKey` returns null), it ran the key over the vault and the two do not match
     (`AEADBadTagException`), or the stored value was read and is not one the app writes. A write
     that was cut off can leave the last: the platform keeps the previous file until it takes the
     new one for written, which on some builds is before that has reached the disk. The same line
     decides whether the store of an earlier release, moved in at the first launch, may be given up
     on. That store is deleted only once the vault's own file has been opened.
   - **Once a Retry has failed too, the view also says what a person can do.** The client cannot
     tell a failure that never passes from one that does, and what is stored may still be whole, so
     it clears nothing unasked. Under the message, from the first
     failed Retry of a launch until one succeeds: `status_accounts_unreadable_kept` (nothing was
     deleted), the platform's own step, and `status_accounts_unreadable_help`, a link to
     `help_page_url(StoredAccountsUnreadable)`. The step is one catalog key per platform, which the
     client does not reword, and it says that the accounts have to be set up again and that changes
     not yet sent to the server may be lost. It goes with
     `status_accounts_unreadable` alone, never with `status_connect_failed`. The ways out:
     - Android (`…_step_android`): restart the device, then clear the app's storage in the system
       settings, which also removes the mail, the settings and the changes not yet sent that are kept
       on the device. It is the only way out
       of a Keystore that refuses the key at every launch, and of a vault that opens but holds no
       list of accounts.
     - Linux, the desktop's keyring (`…_step_linux`): log out and in, which unlocks it, then delete
       this app's items in the desktop's password manager. Changes not yet sent may be lost: once
       one account is set up again, the next launch purges what the core holds for every account not
       set up again by then, its queued changes included.
     - Linux, a sandbox (`…_step_linux_file`): log out and in, then delete the app's own keyring
       file, `keyrings/default.keyring` in its data directory
       (`~/.var/app/<app id>/data` for a Flatpak), which the key the desktop hands out no longer
       opens. The text names the file's full path. Changes not yet sent may be lost in the same way.
     - macOS (`…_step_macos`): restart and log in, which unlocks the login keychain, then delete
       this app's entries in Keychain Access. The text names what to search for, the app's Keychain
       service, under which an entry without a label is listed. Which keychain holds them depends on
       the build: the App Store's is the data protection keychain (*iCloud* or *Local Items*), the
       download's the login keychain. Changes not yet sent may be lost in the same way.
     - iOS · iPadOS (`…_step_ios`): restart the device and unlock it, then remove the stored accounts
       with the button below the hint, the one way out that is inside the app (next rule).
     - Windows (`…_step_windows`): restart the computer, which ends another copy of the app that holds
       the store and restarts Credential Manager, then remove this app's generic credentials there.
       The text names exactly what their names start with, the namespace of a dev build included. What
       else goes with them, the Allodia sign-in, video meeting accounts and an AI key of one's own, is
       for the help page to say. Installing the app again does not help, since
       credentials outlive it. Changes not yet sent may be lost in the same way as on Linux.
   - **On an iPhone or iPad the app removes the stored accounts itself, when asked.** A Keychain item
     survives the app being deleted there, and the system shows it nowhere, so nothing outside the
     app can remove it. No other client offers this: there the person has a way of their own.
     - It is offered with the hint and never before it, below it, destructive and secondary to Retry
       (`action_remove_stored_accounts`).
     - An alert says what goes and what may be lost before anything does
       (`remove_stored_accounts_message`). Cancel changes nothing. Neither button is made the default,
       as Apple's guidelines ask of an alert that destroys something.
     - Everything under the app's Keychain service goes: the accounts, their order, and the core's own
       entries (the Allodia sign-in, Zoom accounts, the own endpoint's key). They are deleted by the
       service alone, so an item that cannot be read or listed goes too. Nothing else is touched.
     - The core is told (`forget_stored_accounts`), and the items are deleted once more: a background
       pass still open, or a renewed sign-in the Keychain had refused, would otherwise store an account
       again ([`credential-record.md`](credential-record.md), "Several cores in one process").
     - The launch then starts again, and with nothing stored it shows account setup. A Keychain that
       refuses the delete leaves the failure on screen with `status_accounts_unreadable_remove_failed`,
       and Retry.
     - The core's own rule decides about the mail and the queued changes of the removed accounts. A
       launch that lists no account purges nothing (`account_gc.rs`), so they stay in the store under
       their account's id, for an account that is set up again as it was. The first launch that lists
       an account purges those of every account not set up again by then. Hence "may be lost".
   - **A client that knows of no stored account does not say that stored accounts could not be
     read.** Linux tells this from the keyring's own answer: no Secret Service on the session bus,
     no keyring made yet, or a locked one that lists none of this app's items. In a sandbox it tells
     it from the keyring file, which the first save makes: without the file nothing is stored,
     whatever the desktop answered, and with it accounts may be, also when the desktop has no Secret
     portal any more. With nothing stored the page shows `status_connect_failed` with the reason.

The demo and showcase constructors open a store of their own and may stay on the UI thread: they
are development and screenshot tools, and no migration runs on a store they just created.

| | Thread | Launch view | Stored accounts that cannot be read (rule 4) |
|---|---|---|---|
| macOS · iOS | a detached task; the result is applied on the main actor | `LaunchView` in the root view while the model is opening, `LaunchFailureView` once it has failed | `KeychainStore.configs()` throws; `LaunchFailureView` with Retry, and the way out once `launchRetried`. An item the Keychain cannot decode (`errSecDecode`) is damaged, any other failure is a refusal. Damaged accounts alone open account setup (`holdsNoMailAccount`). iOS and iPadOS also offer to remove the stored accounts (`offersRemoval`) |
| Windows | `Task.Run`; the result is applied through the dispatcher queue | `LaunchVisibility` in `MainWindow` while the model is opening, `LaunchFailureVisibility` once it has failed | `CredentialStore.Configs()` throws, `NewerAccountsException` for a newer release's ([`credential-record.md`](credential-record.md)); `LaunchFailureVisibility` with the reason and Retry, and the way out once `LaunchState.RetryFailed`. Damaged accounts alone open account setup |
| Android | the `mailcal-connect` thread; the result is posted to the main handler | `LaunchStatus` in `MainScreen` while `app` is null, `LaunchFailureView` once `Launch.failure` is set | `SecureStore.configs()` throws; `LaunchFailureView` with Retry, and the way out once `Launch.retryFailed`. One vault holds every account, so there is no index; an entry the store of an earlier release held damaged is the one kind that is handed on empty, and alone it opens account setup. A vault that can never be opened again is discarded |
| Linux | a worker thread; the result arrives as `AppInput::Booted` | the window's launch page while booting, and once it has failed (`LaunchView::Failed`) | `SecretStore::load()` is an error; the launch page with Retry, and the way out once `Opening::retry_failed`. A list that fails twice is replaced by reading the accounts the index names, with one handed on empty. Damaged accounts alone open account setup |

---

## Enforcement

The invariants above are held by the type system where possible, and by tests where not:

- `crates/mailcal-bindings/src/tests_credential_ordering.rs`: a rotation during the connect is not
  lost on any of the **three paths that open an account**: cold background worker, foreground app,
  `add_account`. Each drives the real FFI constructor over a live loopback token endpoint that
  rotates. They share a dial and are tested apart all the same, since a path that stops sharing it
  loses a grant.
- `crates/mailcal-bindings/src/account_registry/tests.rs`: the registry's own rules: no entry means
  no dial; a rotation advances the entry a later persist reads from; keeping an account cannot put
  a stale config back; a sign-in that is given up leaves the account it would have replaced.
- `crates/mailcal-bindings/src/tests_credentials.rs`: the store is live before the first refresh can
  be; a failed add leaves no entry; a refusing store fails the add and reports the erase.
- `crates/mailcal-account/src/graph/token_source/tests.rs`: one refresh per account however many
  callers queue, on success *and* on failure, plus the dead-grant memo.

One thing deliberately has no test: that a module **outside** the registry cannot construct an
`AccountDial`. `from_entry` is `pub(super)`, so such a module does not compile, and a test that does
not compile is not a test.
