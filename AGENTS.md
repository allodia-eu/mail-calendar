# Agent Instructions: Allodia Mail & Calendar

## What this repo is

The whole application: the Rust **product core** and every native client that sits on it. The core
holds product logic, presentation and view-model state machines, host-service ports and the
UniFFI/C-ABI bindings. It sits **above** the product-neutral PIM sync engine, a separate public
repository ([`email-calendar-sync-engine`](https://github.com/allodia-eu/email-calendar-sync-engine)),
and **below** the clients in [`clients/`](clients): Apple (macOS, iOS, iPadOS), Windows, Android and
Linux. Layering, crate map and the dispatch → snapshot loop:
[`docs/architecture.md`](docs/architecture.md).

[`allodia_license/`](allodia_license) is the source-available half, holding the Allodia account and
the paid-capability surfaces. It is excluded from the default build, and the free application never
asks it anything.

## How we write

Every line of a doc or comment costs the reader attention. Write the fact, not the story around it.

- **Be brief and concrete.** State the rule, then stop.
- **No dash as punctuation**: no em dash (—), en dash (–) or spaced hyphen standing in for one.
  Use a comma, colon, semicolon, parentheses or full stop, chosen per clause (no bulk replace).
  A dash that is not punctuation stays: a range (`A–Z`), a minus sign, a matrix's *not applicable*
  cell, anything quoted. A string a test asserts on moves when its test does.

  ```
  ✗ The gate is a no-op — a build without the registration never reaches it.
  ✓ The gate is a no-op: a build without the registration never reaches it.
  ```
- **Write for a European reader**: understated, no superlatives, pitch or American editorial
  register (one-word paragraphs, rhetorical questions, *incredibly*, *a game changer*).
- **British English** in prose, comments and user-facing copy: *organise*, *behaviour*, *colour*,
  *centre*, *cancelled*. Nouns *licence*, *practice*; verbs *license*, *practise* (so "the Allodia
  Licence", "licensed under the GPL"; *licensing*, *licensor* keep the s). **Identifiers are not
  prose** and keep their spec's spelling: SPDX ids, `LICENSE`, Cargo's `license`, `Authorization`,
  `ORGANIZER`, `serialize`, catalog keys like `invitation_organizer`, upstream quotes. **dialog**,
  **artifact** and **catalog** stay American. ⚠️ A doc reference is an identifier: C#'s
  `<see cref="…"/>` and Kotlin's `[authorizationUrl]` are not backticked, and renaming one compiles
  and resolves to nothing.

  Checkers: `cargo xtask check-dash-hygiene`, `cargo xtask check-british-english` (they hold the
  exempt paths; the tree is clean, so an existing violation is a mistake, not precedent).
  [`docs/privacy-policy.md`](docs/privacy-policy.md) is exempt from both: its text moves only with
  a version bump.
- **The code is the source of truth about the code.** Describe what it does *now*, never what it
  used to do or which bug, PR or issue changed it. History earns a clause only as a present fact a
  reader needs (an external constraint, a trap that will bite again).

  ```rust
  // ✗ `add_account` connected first and registered afterwards, so the first rotation was dropped (#1234).
  // ✓ Every path that connects an account registers its token sink first; a rotation arriving
  //   before registration has no entry to land in and is dropped.
  ```
- **No tool or dependency version in a comment** (Renovate moves the declaration, never the
  comment). Exception: a floor below which the code breaks, beside the pin, saying what breaks.
- **Never name a plan's phases** (`Phase <letter>`, `the <name> wave`, step ids) in code, comments,
  contract docs or PR descriptions. `cargo xtask check-public-hygiene` catches only some shapes. A domain's own word stays (an Xcode
  build phase, a gesture's propagation phase).

  ```rust
  // ✗ Display-only in v1 (editable in a later phase of the plan).
  // ✓ Read-only: no client offers to change a reminder yet.
  ```
- **Comment sparingly**: only what the code cannot say (an invariant, an outside constraint, a
  "looks wrong but isn't").
- **A log line is product surface**: no repo path, doc reference, issue number or jargon
  ([`docs/logging.md`](docs/logging.md); `cargo xtask check-log-hygiene`).
- **Say it once.** A rule lives in one place (this file, a doc under [`docs/`](docs), or the code);
  everything else links to it.
- **Write it in the repo, never only in an agent memory.** Ask which file should have told you, and
  put it there.

## Non-negotiables

- **Sovereignty.** Every external dispatch (AI and model calls, voice, conferencing, connectors)
  must pass an in-process jurisdiction check **before data leaves**: never a perimeter it can route
  around, never air-gapped-exempt. `JurisdictionGate` is the seam: the gate is
  [`crates/mailcal-jurisdiction`](crates/mailcal-jurisdiction), and an AI request leaves only through
  `mailcal-ai`'s `GatedBackend`. ⚠️ **Only the writing assistant calls them** ([`docs/ai.md`](docs/ai.md)),
  and no client draws it yet; for every other dispatch the rule binds design: nothing new may ship a
  dispatch that would have to route around it. Six carve-outs, each under "Sovereignty scope" in
  the doc that owns it with the condition that ends it: connecting a mail account, its
  provider's video meetings and a meeting service signed in to for meetings alone
  ([`docs/provider-oauth.md`](docs/provider-oauth.md)), consented
  analytics ([`docs/analytics.md`](docs/analytics.md)), Allodia sign-in
  ([`allodia_license/entitlement.md`](allodia_license/entitlement.md)), the local MCP server
  ([`docs/mcp.md`](docs/mcp.md)), buying from the distributing store
  ([`allodia_license/purchasing.md`](allodia_license/purchasing.md)) and the Mac download's update
  check ([`docs/macos-channels.md`](docs/macos-channels.md)). Adding a seventh is a decision, not a
  refactor.
- **Voice.** User-facing copy is clear, plain and anti-hype; the product is "Allodia Mail &
  Calendar", never "Allodia" alone.
- **Security.** Encryption at rest, data classification, MFA for privileged access, secrets in the
  platform keystore.

## Product hard rules

- Files stay **under 500 lines**, CI-enforced for every language here (see "Toolchain, lints and CI").
- **Newtypes** for identities; no raw strings where a type prevents mixing ids.
- **Test-first** for behaviour changes. No speculative features, knobs or provider shortcuts.
- **Bug fixes get a regression test** at the lowest shared layer that observes the contract
  (prefer `mailcal-app` or `mailcal-bindings` for client-visible behaviour). If none is practical,
  say why and record the manual verification path.
- **No patchwork.** When a fix would add a second mechanism beside an existing one (another
  retry, another version mark, another list of the same thing), refactor or streamline the existing
  one instead, here or in the engine. A breaking change that leaves one rule in one place is
  preferred to a workaround that leaves two.
- **Behaviour no captured fixture covers is verified against the real thing**: the harness, a
  test account, a device. "Nothing in the request changed" is not a reason to skip it. Plan the live
  run with the change and run it unasked where the harness and test accounts allow it; when it
  needs more (another sign-in, a person's own data, a write that cannot be undone), ask the person,
  saying what the run would do, before calling the work done. The engine's `AGENTS.md` ("Test
  against the real server") says how for a provider.
- **Work leaves no known gaps.** A change is finished when nothing it found is left open (its own
  shortfall, the same fault on another platform, a script or doc it made wrong): close it in the
  same PR or one stacked on it. Not in a PR description, comment or "Known gaps" section. What this
  host cannot build or run goes to an issue with steps to reproduce, fix and verify, and the work
  is not done until it closes. What a platform cannot do at all is a rule in its contract, with the
  reason. Existing "Known gaps" entries are debt; add none.
- **A rule is decided once, in the core.** The check that refuses a change and the screen that
  predicts it call the same function; a client only words the answer.
- **Consume the engine only through its `engine-api` facade.** Never reach into lower engine crates.
  Exceptions with a reason: `mailcal-account` builds the concrete providers the facade has the host
  hand in;
  `mailcal-rules` reads the engine's I/O-free crates directly, so that a rule needs no runtime and
  no facade and builds for `wasm32-unknown-unknown` (`cargo xtask check-rules-crate`; its one
  optional extra is `uniffi`, off by default, for the types native clients draw); and
  `mailcal-bench` is itself the mail server behind the app, so it implements the provider port,
  whose sync and stream types the facade leaves to adapters.
- **A missing or incomplete engine API is fixed in the engine, always**: an engine PR,
  product-neutral and under the engine's own `AGENTS.md`, then this repo moves its pin. No
  workaround here (retry loop, parallel path, "the engine does not offer this yet"); the work waits.
- **Protocol knowledge belongs in the engine: check before you parse.** Before reading or writing
  protocol bytes here (iCalendar, MIME, JMAP or DAV payloads, RFC status codes), search the engine:
  its implementation runs against real servers, a copy here would disagree. The tell is a doc
  comment citing an RFC section. What belongs here is the product decision the protocol enables.
- **Debug a live CalDAV server with the engine's `dav-cli`, not a new script.** Add a profile for
  this repo's harness (separate compose project, different ports).
- **The public engine repo stays product-neutral.** No Allodia branding, strategy or roadmap.
- **The command/use-case layer is the single surface**; UI, the MCP server and AI orchestration are
  adapters over it. Intents and results stay serde-serializable and schema-describable. The schema half is met
  for the MCP surface only (its types derive `JsonSchema`); `Intent` stays deliberately serde-free
  so the FFI enum is not pinned by a wire format no client speaks.
- **Keep [`docs/capabilities.md`](docs/capabilities.md) current** when a capability's reach shifts.

## Cross-platform contracts

**A contract is decided once, in its doc, and binds every client.** Add or change a surface a
contract covers and you MUST, in the same change: (1) update that doc's rule **and** its matrix,
(2) apply it to **every** platform that ships the surface (a new platform may not ship it until it
meets every gate), (3) update [`docs/capabilities.md`](docs/capabilities.md) if a capability's reach
shifted, and (4) write a changelog fragment if a user could notice. Copy may not out-run the
capability matrix, and every privacy claim must match [`docs/privacy-policy.md`](docs/privacy-policy.md).

**Read the doc before touching its surface.** Each contract's summary: [`docs/README.md`](docs/README.md).

| Contract | Surface |
|---|---|
| [`rendering-security.md`](docs/rendering-security.md) · [`composer-security.md`](docs/composer-security.md) | Untrusted content and composer hosting gates; raising one anywhere raises it everywhere |
| [`reading-zoom.md`](docs/reading-zoom.md) | Sizing a message body, viewport, pinch zoom |
| [`reading-dark-mode.md`](docs/reading-dark-mode.md) | Messages, composer and signature editor in a dark app |
| [`calendar.md`](docs/calendar.md) | Calendar grid: unit-free geometry, week pages, zoom levels, `is_materialized` |
| [`calendar-pane.md`](docs/calendar-pane.md) | Desktop calendar side pane: mini month, calendar list |
| [`event-editor.md`](docs/event-editor.md) | Creating and editing an event: flyout, peek, editor window, the core's draft; scope asked at Edit |
| [`scheduling-assistant.md`](docs/scheduling-assistant.md) | Busy times of invitees and rooms while organising a meeting; suggested times |
| [`contacts-pane.md`](docs/contacts-pane.md) | Desktop contacts side pane, and the phone's address-book menu: narrowing the list |
| [`conferencing.md`](docs/conferencing.md) | Video meetings on an event |
| [`sending.md`](docs/sending.md) | Sending and filing the Sent copy; a send is never repeated |
| [`drafts.md`](docs/drafts.md) | Saving, resuming and discarding drafts |
| [`undo.md`](docs/undo.md) | Undo and redo in the composer |
| [`composer-layout.md`](docs/composer-layout.md) | Composer arrangement, scrolling, file tiles, toolbar |
| [`search.md`](docs/search.md) | Search ordering, scope and exit |
| [`list-view.md`](docs/list-view.md) | Filtering and sorting a mail list; the filter chip |
| [`list-selection.md`](docs/list-selection.md) | Multi-select and batch actions |
| [`command-bar.md`](docs/command-bar.md) | Desktop mail command bar; Delete vs Delete permanently |
| [`row-actions.md`](docs/row-actions.md) | A list row's menu, conversation rows |
| [`folder-pane.md`](docs/folder-pane.md) | Folder pane: expansion, unread counts, icons |
| [`app-badge.md`](docs/app-badge.md) | The app icon's badge number |
| [`reading-actions.md`](docs/reading-actions.md) | Action row above an open message, overflow menu, export |
| [`reading-window.md`](docs/reading-window.md) | A message or draft in its own desktop window |
| [`avatars.md`](docs/avatars.md) | Avatar circles |
| [`icons.md`](docs/icons.md) | Which icon set and glyph per platform |
| [`importance.md`](docs/importance.md) | Message importance, read and composed |
| [`reporting.md`](docs/reporting.md) | Reporting spam or phishing to the provider |
| [`accounts.md`](docs/accounts.md) | Accounts and their uses (mail, calendar, contacts), Settings account list |
| [`shared-mailboxes.md`](docs/shared-mailboxes.md) | Shared mailboxes, calendars and address books |
| [`contacts.md`](docs/contacts.md) | Contacts: merging people, editing source cards |
| [`signatures.md`](docs/signatures.md) | Signature library and per-account slots |
| [`mail-rules.md`](docs/mail-rules.md) | Settings → Rules: an account's server-side filters, the editor, what each provider can express |
| [`automatic-replies.md`](docs/automatic-replies.md) | Settings → Automatic replies (the out-of-office reply), whole days, its notice and Turn off |
| [`labels.md`](docs/labels.md) | Labels: an account's labels, applying them to messages, their look |
| [`ai.md`](docs/ai.md) | Writing style and drafted replies |
| [`boot-sequence.md`](docs/boot-sequence.md) | Opening the core at launch |
| [`timestamps.md`](docs/timestamps.md) | Date and time labels |
| [`notices.md`](docs/notices.md) | Standing "needs your attention" notices |
| [`logging.md`](docs/logging.md) | The diagnostic log |
| [`analytics.md`](docs/analytics.md) | Consented analytics |
| [`settings.md`](docs/settings.md) | Settings categories and their contents |
| [`background-sync.md`](docs/background-sync.md) | Background sync and new-mail notifications |
| [`waiting.md`](docs/waiting.md) | Showing work in progress; nothing that waits runs on a UI thread |
| [`sync-progress.md`](docs/sync-progress.md) | Sync bar, hint and "Sync paused"; the reading spinner |
| [`onboarding.md`](docs/onboarding.md) | The first add-an-account screen |
| [`account-autodetect.md`](docs/account-autodetect.md) | Account autodetection; untrusted results, no address in a URL |
| [`certificate-exceptions.md`](docs/certificate-exceptions.md) | Accepting a server certificate that does not verify |
| [`credential-record.md`](docs/credential-record.md) | How a credential is stored: the record, the host's read, replace and erase, Windows' two slots |
| [`mail-oauth.md`](docs/mail-oauth.md) | OAuth at an unknown provider |
| [`nextcloud-sign-in.md`](docs/nextcloud-sign-in.md) | Nextcloud Login Flow v2 |
| [`mcp.md`](docs/mcp.md) | The MCP server |
| [`os-integration.md`](docs/os-integration.md) | `mailto:`, sharing into a message, default mail app |
| [`updates.md`](docs/updates.md) | Settings → About: update mechanism and checks |
| [`windows-channels.md`](docs/windows-channels.md) | Windows Store and direct-download packages |
| [`macos-channels.md`](docs/macos-channels.md) | Mac App Store and direct-download builds; Sparkle only in the download |
| [`branding.md`](docs/branding.md) | Injected app name and id, `branding/*.env` |
| [`entitlement.md`](allodia_license/entitlement.md) | Paid capabilities (`allodia_license/` only) |
| [`purchasing.md`](allodia_license/purchasing.md) | Buying a subscription |
| [`versioning.md`](docs/versioning.md) | The app version and build numbers |
| [`changelog.md`](docs/changelog.md) | Release-note fragments |
| [`store-listing.md`](docs/store-listing.md) | Store copy and its limits |

Obligations that reach outside this repo or the doc:

- **The privacy policy is a published contract.** [`docs/privacy-policy.md`](docs/privacy-policy.md)
  is authoritative; `allodia.eu/privacy/mail-calendar` renders a vendored mirror in the website's
  repository, never edited there first. Any change to what the app stores, sends or shares bumps
  the version and date line and moves **every catalog locale in the same change**. ⚠️ Such a PR
  MUST say *"⚠️ publish: allodia.eu/privacy needs the matching update"* and is not done until the
  copy matches.
- **[`VERSION`](VERSION) holds the last released version; only a release PR moves it**
  (`scripts/dev/release.py`). A feature PR never touches `VERSION`, `Cargo.toml`,
  `clients/apple/project.yml` or `clients/android/version-code`.
- **A user-facing change writes its changelog fragment in the same change**:
  `docs/changelog/unreleased/<slug>.md`, every catalog locale, `Platforms:` and `Bump: minor` or
  `patch`, one sentence. `store-copy` checks its shape; **nothing detects a missing fragment.**
  Internal-only work writes none.
- **Help pages, their tooling and the screenshots are not in this tree**: they belong to the
  publisher, and publishing precedes shipping.

## Building & verifying

**Chained work goes in a stack**: `gh pr create --base <the-branch-below>`, then
`gh stack link <bottom> … <top>` in the same step ([`.agents/skills/gh-stack`](.agents/skills/gh-stack)).
⚠️ A correct `--base` is not a stack: unlinked, the first squash or rebase merge makes every PR
above it conflict. The tell: a "files changed" list holding another review's work.

**Google and Microsoft sign-in are build-time injected** from the environment or a gitignored
`.env` ([`BUILDING.md`](BUILDING.md)); without them the wizard drops those routes. A missing `.env`
looks like a regression: check `oauth_routes()` first.

**Every checkout builds in its own `target/`.** ⚠️ Never point two checkouts at one build directory
(`build-dir`, `CARGO_TARGET_DIR`): Cargo hands one the other's binaries. Sharing compile work is
kache's job ([`docs/debugging.md`](docs/debugging.md), "Share the compile work with kache").

**Make a worktree with Claude Code's own worktree**, never `git worktree add`: it copies what
[`.worktreeinclude`](.worktreeinclude) lists (`.env`, signing, brand files). A file copied by hand
keeps its old mtime, so touch it. Machine-specific notes go in [`AGENTS.local.md`](AGENTS.local.md),
untracked.

**Run `cargo xtask gate` before the first push of a branch**; `--clients` adds every client this
host can build. A PR confirms a green build; it is not where you discover one.

- **The gate and every contract check are one binary**, [`xtask/`](xtask) (`cargo xtask --list`;
  `cargo xtask checks` runs all checks and reports every failure). Two checkers stay Python
  (`check_store_copy_length.py`, `check_user_docs.py`).
- **Run the script, never a list from memory.** `cargo xtask gate --list` prints the steps,
  `--keep-going` runs everything; each step's output is in `target/gate/`.
- **The gate needs no device, simulator, emulator or Docker**, so those suites stay out
  (`Mailcal.UiTests`, `test-ui.sh`, `test-linux-ui.sh`, `test-android-native-fault.sh`, anything
  behind `boot.sh`). `--clients` says what it skipped and why. A tool that is **not installed**
  (`reuse`, `bun`) is reported as **NEED** with its install command and turns the gate red.
- **Every shell script is bash 5** and checks `$BASH_VERSION` first, so write bash-5 idioms
  (`mapfile`, `${x^^}`, empty `"${a[@]}"` under `set -u`). macOS needs `brew install bash coreutils`
  (`timeout`); the first script that calls `timeout` adds `coreutils` to the macOS CI job.
- **On Windows the shell is Git Bash** (`MAILCAL_BASH` if unusual), CI's `shell: bash` too.
  ⚠️ Python there writes CRLF in text mode: open with `newline="\n"`
  (`cargo xtask check-line-endings` / `fix-line-endings`). ⚠️ A bare tool name hits `System32`
  first: `bash.exe` is WSL's, and `convert.exe` (the FAT-to-NTFS converter) exits 0 on `-version`.
  Resolve paths through [`scripts/dev/bashtools.py`](scripts/dev/bashtools.py) and
  [`imagemagick_bin`](scripts/dev/lib.sh). **Identify a tool by what it says, not by its name**:
  `command -v` is not evidence.

On **Windows**, also run the client's own gates (the workspace gate compiles no C#):

```powershell
clients/windows/build-and-run.ps1 -NoRun        # cdylib -> bindings -> headless gate -> Mailcal.Tests -> app
clients/windows/uitests/run-ui-tests.ps1        # UI suites against the RUNNING app
```

CI runs only `-Dataset showcase,first-run`; the **harness** suites (mail actions surviving a round
trip) run only on a developer's machine. Run them before pushing a mail or calendar write change.

On **Linux**: GTK 4.22+, libadwaita 1.9+ and WebKitGTK 2.52+ dev packages (Ubuntu 26.04's); other
hosts exclude the crate. Commands: [`clients/linux/README.md`](clients/linux/README.md). A host
build compiles against the distribution's GTK; `test-linux-ui.sh` and `build-and-run.sh` run against
the shipped GNOME runtime ([`scripts/dev/sdk.sh`](scripts/dev/sdk.sh); `--host` for the faster
loop). `clients/linux/package*.sh` are the packaging gates, run by CI at a tag.

**A client this host cannot build is CI's to verify**, and a container is not a way around that. Run
`cargo xtask gate --clients` and **say which platforms went unexercised**; to use another machine
that owns the platform, hand it the pushed branch with the `platform-builders` skill.

- ⚠️ **An FFI signature change breaks Linux first.** Swift, Kotlin and C# bindings get default
  arguments, but `mailcal-linux` calls the Rust directly: check every call site's argument list.
- ⚠️ **C# does not absorb a new enum-variant field**: `uniffi-bindgen-cs` drops
  `#[uniffi(default = …)]`, so `new EventIntent.Create(…)` in the WinUI app needs it, and only the
  Windows job compiles that. Grep `clients/windows/Mailcal` for the variant.

### Gates that stay green over a broken build

Ask of each gate: *if this were broken right now, would this tell me?*

- **`cargo doc` is its own gate**: `test` and `clippy` never run rustdoc, and a doc link to a
  private item fails only there (`cargo doc --no-deps`, seconds when warm).
- **The composer bundle is the one committed generated file**: sources in
  [`clients/composer/src`](clients/composer/src), `bun run build` → `dist/editor.html`.
  `bun run check` fails when it is stale; never skip it, never edit `dist/editor.html` by hand.
- **Generated bindings are built, never committed**, so a stale local copy after a Rust enum or FFI
  record change (a merge included) fails in ways unlike the cause. Android regenerates via Gradle
  (`generateUniffiBindings` / `generateL10n`); others via their build scripts. By hand: `cargo run -p mailcal-bindgen-uniffi -- generate
  target/debug/libmailcal_bindings.dylib --language <swift|kotlin> --out-dir <…>`, then the
  `mailcal-l10n` generator; C#: `cargo run -p mailcal-bindgen-cs -- --library <cdylib> --out-dir <…>`.
  Both are crates of their own outside `default-members`, so `-p` is required; a generator inside
  `mailcal-bindings` would drag the engine into its build.
- **Android tests run on JDK 21** (`jvmToolchain(21)`, CI alike); locale data differs by JDK, so assert copy
  is *Dutch*, not *which* Dutch.
- **`swift build` is not the app build**: it hides a missing `import` that xcodebuild's batch mode
  fails on (`cannot find 'X' in scope`). Verify with
  `clients/apple/Scripts/build-and-run.sh --macos --no-run` (add `--iphone`).
- **A build is not the screen.** `clients/apple/Scripts/test-ui.sh` (XCUITest, simulator only) is
  the only Apple gate that drives a gesture. CI runs the classes named in
  [`ios-simulator.yml`](.github/workflows/ios-simulator.yml): on `main`, at a tag, and on a PR only
  when asked, by the `ios-simulator` label or a manual run. It is outside `CI OK` except at the tag,
  so read its result yourself. Run it before changing what an Apple screen presents, **on an iPhone and an iPad simulator**
  (`--simulator "iPad Pro 11-inch (M5)"`).
- **A `#![cfg(unix)]` test file reports `running 0 tests ... ok` on Windows.** Each `cfg` branch
  needs its own test; read the per-file `running N tests` lines.
- **`Mailcal.Tests` cannot link WinUI types**: bindings, properties and initial control state are
  invisible to it. State a rule there when it can be stated without WinUI, and in `Mailcal.UiTests`
  when the thing under test is what the user sees. Read
  [`run-ui-tests.ps1`](clients/windows/uitests/run-ui-tests.ps1)'s header first: the dataset decides
  what a test proves.
- **A Windows Debug build is not the app that ships**: Release is compiled to native code, which
  refuses some calls and trims some code, and says so only when they run. After a change to
  marshalling, JSON, a `{Binding}` or a package, run the UI suites on
  `build-and-run.ps1 -Native -NoRun` too, or start CI by hand on the branch
  (`gh workflow run ci.yml --ref <branch> -f areas=windows`): a push and a PR do not build it.
- **Build on the host's own architecture.** Passing a non-host `-Arch` silently drops the gates that must execute;
  both arches are needed only for the release `.msixupload`.
- **A store upload is a remote gate**: [`package.sh`](clients/apple/Scripts/package.sh) and
  [`check-nested-bundles.sh`](clients/apple/Scripts/check-nested-bundles.sh) assert its invariants
  locally.

### Toolchain, lints and CI

- **Warnings are hard errors in every language.** Rust: `[workspace.lints]` in
  [`Cargo.toml`](Cargo.toml) (`unsafe_code = forbid`, rustc, rustdoc and clippy `pedantic` denied);
  write `` [`X`] `` doc links only to **public** items. Swift: project-level in
  [`project.yml`](clients/apple/project.yml), and per target in
  [`Package.swift`](clients/apple/Packages/MailcalKit/Package.swift). Kotlin: `allWarningsAsErrors`
  plus `org.gradle.warning.mode=fail`; ⚠️ the console lists only fifteen problems, the rest are in
  `clients/android/build/reports/problems/problems-report.html`. C#: `TreatWarningsAsErrors` and the
  WinUI analyzer, which reaches XAML: **every `x:Bind` states its `Mode`**, since a binding that
  should follow a change without `OneWay` draws its first value forever. Opt-outs, because UniFFI emits
  unsafe, undocumented code: `mailcal-bindings`, `MailcalBindings` and the generated Kotlin files. Suppress a misfiring rule beside
  the code with its reason, never project-wide.
- **The Rust toolchain is pinned** in [`rust-toolchain.toml`](rust-toolchain.toml); bumping it is a
  standalone PR.
- **Format on the pinned nightly** ([`rust-nightly.toml`](rust-nightly.toml)), which the gate
  selects: stable silently ignores [`rustfmt.toml`](rustfmt.toml)'s options. Bump the pin and re-run
  fmt together. ⚠️ `cargo +<pin>` can install a toolchain without rustfmt (`'cargo-fmt' is not
  installed`); the gate installs it.
- **The 500-line limit** ([`cargo xtask check-file-length`](xtask/src/file_length.rs)) covers `*.rs`,
  `*.cs`, `*.ts`, `*.js`, `*.html`, `*.swift`, `*.kt` from `git ls-files`, so **an unstaged new file
  is invisible to it**: inspect untracked files before calling a change green, and use
  `git grep --untracked` in new checks. The one exclusion is the composer
  bundle; add no other.
- **CI builds only what a change can break**, via [`changed-areas.sh`](scripts/ci/changed-areas.sh),
  which fails open: add a path to its `case` when you add a directory, or a file a job reads from
  one that builds nothing. On `main` the change is everything since the last green push. **`CI OK`**
  is the one check to mark required in the ruleset, never individual jobs (a skipped job reports no
  status); while the ruleset does not require it, GitHub merges a red PR, so read it first. Only
  `main` writes GitHub's caches. The `apple` job never links `aarch64-apple-ios`.
- **CI jobs share compiled crates through a bucket** ([`.github/actions/kache`](.github/actions/kache/action.yml),
  which says who writes what). A job that compiles the workspace takes that step right after its
  `Swatinem/rust-cache` step, so the bucket serves only what is not a dependency; `checks` and the
  packaging jobs (`linux-snap`, `linux-native`) go without. The bucket's key is in no other step's
  environment; keep it so. The job summary holds the hits and misses, or says why the job built
  without. A `v*` tag and a fork's PR always do.
- **CI retries a download, never a test**: [`apt-install.sh`](scripts/ci/apt-install.sh) for every
  apt package, [`gradle-retry.sh`](scripts/ci/gradle-retry.sh) for a plugin that did not arrive.
- **Android and Linux release builds run only on a `v*` tag**: nothing on a push reads
  `proguard-rules.pro`, and a dev fixture leaking from its `cfg` arm is caught only textually
  ([`cargo xtask check-dev-account`](xtask/src/dev_account.rs)). Build a release variant by hand if
  a change touched shrinker rules or debug-only fixtures.

## Client conventions

- **Apple UI follows the [Human Interface Guidelines](https://developer.apple.com/design/human-interface-guidelines).**
  Read the pages for what you touch first (text at
  `https://developer.apple.com/tutorials/data/design/human-interface-guidelines/<page>.json`):
  system components, 44 × 44 pt touch targets, Apple's own placement, the Mac's own idiom. Where a
  contract departs from the HIG, the contract says why.
- **A control the core gives a state is drawn through its client's control components**
  ([`docs/waiting.md`](docs/waiting.md)); no client busy flag. `cargo xtask check-control-components`.
- **Localisation is client-side.** The core has no locale: it emits machine-readable data and owns
  validation and security gates; clients assemble copy and format dates. `mailcal-l10n` is
  build-time codegen from the inlang catalog (`messages/<locale>.json`). Localised text baked into a
  body (a reply attribution) is assembled in the client.
- **The catalog is the single source of the language list**: **en, nl, de, fr, es, it, pt** (pt-PT,
  es-ES, German formal *Sie*). No client keeps its own list (`L10n.locales` and friends are
  generated; Windows' `L10nLocales.cs` is separate because `Mailcal.Tests` lacks the Windows TFM).
  Adding a language: (1) `messages/<loc>.json` (its `settings_language_<loc>` is the endonym, "Deutsch", never
  "German") and `project.inlang/settings.json`; (2) a
  `ShowcaseLocale` variant with `showcase_data/<loc>.rs` and `showcase_bodies/<loc>.rs`;
  (3) [`docs/capabilities.md`](docs/capabilities.md); (4) the branded listing translation and a
  note in every **pending** changelog fragment; (5) the screenshot lists: `ALL_LOCALES` in
  [`showcase.sh`](scripts/dev/showcase.sh), `showcase_marker_for` in [`lib.sh`](scripts/dev/lib.sh),
  `-Locale` in [`showcase.ps1`](clients/windows/showcase.ps1)
  ([`cargo xtask check-showcase-flag`](xtask/src/showcase_flag.rs)). No shipped client code changes.
- **Android is modern-only**: `minSdk` **31**, no back-compat shims unless asked.
- **Extend the Android JVM suite** (`clients/android/app/src/test/`, Robolectric, no emulator,
  `./gradlew :app:test`). Put client logic (swipe/undo, composer seed JSON, catalog readers) in plain
  classes so it can be tested without composing a screen.
- **Read [`docs/client-traps.md`](docs/client-traps.md) before debugging a client**: platform
  behaviour that looks like our bug and is not, or looks correct and is not.

## Running & debugging a client

**Debug against the local seeded Stalwart harness by default**, not personal accounts. Skills live
in [`.agents/skills`](.agents/skills) ([`.claude/skills`](.claude/skills) links to it), each wrapping
a `scripts/dev/*` script; read the skill before running the script, since each lists the traps that
give a false pass.

⚠️ **Nothing a test or a harness sends may leave the machine.** Address sends to `@test.local`,
never a resolving domain (not `example.com`, `.org` or `.eu`, which the seed uses as senders). The
harness routes every recipient locally ([`docker/stalwart/entrypoint.sh`](docker/stalwart/entrypoint.sh)).
A test needing an outside recipient asserts on the composer and does not press Send.

⚠️ **This repo's harness is its own compose project** (`mailcal-core-harness`, ports
`12xxx`/`28080`), separate from the engine's. When a seed you added is missing, check `docker ps`
for the other project.

Dev accounts (debug builds, `MAILCAL_DEV_ACCOUNT`, each an isolated store): `stalwart` (default,
JMAP); `stalwart-imap` (IMAP, for full mail-action and IDLE fidelity, with SMTP and CalDAV beside it, the split-server shape invitations
break on, [`docs/invitations.md`](docs/invitations.md)); `personal` (the developer's real accounts).
Full loop: [`docs/debugging.md`](docs/debugging.md).

## Where things live

| Area | Location |
|---|---|
| Building, OAuth registrations | [`BUILDING.md`](BUILDING.md) |
| Architecture (layering, crates, ports) | [`docs/architecture.md`](docs/architecture.md) |
| Contracts and every doc | [`docs/README.md`](docs/README.md) |
| Debugging against the local server | [`docs/debugging.md`](docs/debugging.md) |
| Gate and contract checks | [`xtask/`](xtask) |
| The engine | [`allodia-eu/email-calendar-sync-engine`](https://github.com/allodia-eu/email-calendar-sync-engine), pinned in [`Cargo.toml`](Cargo.toml); its `AGENTS.md` governs engine work |
| Native clients | [`clients/`](clients) |
| Paid capabilities | [`allodia_license/`](allodia_license) |
| Store pushes, brand assets, release runbooks | Not here; the publisher's. Here: the contract ([`docs/store-listing.md`](docs/store-listing.md)), [`store_payload.py`](scripts/dev/store_payload.py), [`check_store_copy_length.py`](scripts/ci/check_store_copy_length.py), [`showcase.sh`](scripts/dev/showcase.sh) |
