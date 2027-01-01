# Debugging the clients against a local mail server

The loop for running any client (macOS, the iPhone/iPad simulators, Android, Windows, Linux)
against a **local, seeded [Stalwart](https://stalw.art) server** instead of a personal account.
Everything here is **debug-build only**: the dev-account switch and the IMAP trust path are compiled
out of release binaries.

The `mail-harness` and `debug-app` skills wrap `scripts/dev/*` (human-runnable) and own the
step-by-step driving; this file is the reference they point at.

## Never send outside the harness

The rule and what the harness enforces are in [`AGENTS.md`](../AGENTS.md) ("Nothing a test or a
harness sends may leave the machine"). The traps:

- **A reply to a seeded fixture opens with an external address already in To** (`news@example.com`,
  `ahmed.elamrani@example.eu`), and nothing on screen says it is not local. Clear To, and check
  **Cc**: a plain reply leaves it empty, a *reply-all* does not.
- A harness started before the local-delivery route existed
  ([`docker/stalwart/entrypoint.sh`](../docker/stalwart/entrypoint.sh)) still has the default route:
  `scripts/dev/harness.sh down` and `up` again.
- Send to `@test.local` (`alice@`, `bob@`) anyway: a bounce is noise in the inbox the next run reads.
  A `--account personal` run is real mail with no such floor.
- On Windows a DEBUG build on a harness dev account also refuses such a send and logs the
  recipients outside `test.local` (`Services/HarnessRecipientGate.cs`); inactive under
  `--account personal` and in release.

## Prerequisites

- **bash 5** and, on macOS, **GNU coreutils**: [`AGENTS.md`](../AGENTS.md), "Building & verifying".
- **Docker** (for the harness).
- **macOS + Xcode** for `macos` / `iphone` / `ipad` (simulators, no device needed).
- **Android**: SDK + NDK (`ANDROID_HOME`) and a running emulator or attached device
  (`adb devices`).
- **Windows**: the WinUI client builds and runs only on Windows (`scripts\dev`, or
  `clients/windows/build-and-run.ps1`).
- **Linux**: the package bundle in
  [`clients/linux/README.md`](../clients/linux/README.md#prerequisites) (GTK, libadwaita, WebKitGTK,
  `sway`, `grim`, `wtype`, `wayland-utils`, ImageMagick, AT-SPI) **and the GNOME SDK runtime** from
  the same page (~2 GB, installed by neither script): `build-and-run.sh` and `test-linux-ui.sh`
  build and run inside it ([`scripts/dev/sdk.sh`](../scripts/dev/sdk.sh)). `build-and-run.sh --host`
  is the runtime-free loop against the `apt` packages.
- **`idb`**, for `control.sh iphone|ipad` other than `agent` (`ui-dump`, `find`, `tap`, `text`,
  `press`): `brew tap facebook/fb && brew install idb-companion && pip3 install fb-idb`. The CLI
  lands in `~/Library/Python/<ver>/bin`, **not on `PATH`** by default; until it is, `control.sh`
  reports `idb` missing. The test agent and the launch hooks need none of it.

## 1. Start the local mail server

```sh
scripts/dev/harness.sh up            # start + seed; blocks until healthy
scripts/dev/harness.sh up --bulk     # also seed dozens of extra messages
scripts/dev/harness.sh status        # health + host ports + accounts
scripts/dev/harness.sh reset         # wipe and re-bootstrap from empty, client dev stores included
scripts/dev/harness.sh test          # every gated live suite, as CI runs them
scripts/dev/harness.sh deliver       # append a fresh message to alice's Inbox; --from/--subject
scripts/dev/harness.sh down          # stop
```

`deliver` gives a background-sync detect pass (§6) or an IDLE push new mail to find. Accounts,
ports, seed content and the reset trap: the `mail-harness` skill and
[`docker/stalwart/README.md`](../docker/stalwart/README.md). The main one is `alice@test.local` /
`harness-alice-pw`.

## 2. Boot a client against it

```sh
scripts/dev/boot.sh macos                            # defaults to the harness (JMAP)
scripts/dev/boot.sh iphone                           # iOS simulator; also ipad
scripts/dev/boot.sh android                          # device/emulator via adb reverse
scripts/dev/boot.sh windows                          # Windows host only; builds via PowerShell
scripts/dev/boot.sh linux                            # Linux host only
scripts/dev/boot.sh macos --account personal         # your real stored accounts
scripts/dev/boot.sh macos --account stalwart-imap    # IMAP + SMTP + CalDAV instead of JMAP
scripts/dev/boot.sh windows --account stalwart-multi # two harness accounts
scripts/dev/boot.sh iphone -- --simulator "iPhone 16" # args after -- go to build-and-run
```

`boot.sh` always picks a **simulator** for iphone/ipad, even with an iPhone plugged in: the harness
is loopback-only. To run on a connected device against a real account, use
[`clients/apple/Scripts/build-and-run.sh`](../clients/apple/Scripts/build-and-run.sh) `--iphone`.

The switch is `MAILCAL_DEV_ACCOUNT`, honoured by every client's build-and-run script. Every
`stalwart*` mode injects a canned account config at boot, **bypassing the setup UI**, into an engine
store of its own:

| Mode | Accounts | Store (Apple `mailcal-dev*` / Windows and Linux `dev*`) |
|---|---|---|
| `stalwart` (default) | alice over JMAP | `mailcal-dev` / `dev` |
| `stalwart-multi` | alice + bob over JMAP; the seeded `shared-*.vcf` card shows as one person "In 2 accounts" | `-multi` |
| `stalwart-imap` | alice over IMAP, with `[smtp]` and `[caldav]` halves: the split-server shape meeting invitations need ([`invitations.md`](invitations.md)) | `-imap` |
| `stalwart-linked` | alice's mailbox (IMAP+SMTP, mail only) plus alice's and bob's CalDAV/CardDAV as accounts without a mailbox ([`accounts.md`](accounts.md)); alice's calendar is the one suggested for her mailbox | `-linked` |
| `stalwart-stored` (Apple) | alice over JMAP, put in the Keychain and read back from it as the shipped app reads its accounts, for what a launch does when that read fails ([`boot-sequence.md`](boot-sequence.md)) | `-stored` |
| `first-run` (Apple, Windows, Linux) | nothing injected: shows analytics consent and the first-account screen ([`onboarding.md`](onboarding.md)) again | `-first-run` |
| `first-run-2`, `first-run-3` (Apple) | as `first-run`, two more of it: for comparing one first sync with another (§3) | `-first-run-2`, `-first-run-3` |
| `demo` | in-memory, no credential store | Windows prefs in `dev-demo` |
| `personal` / unset | the developer's stored accounts | see the macOS table |

- **`stalwart-linked` persists nothing across launches**: canned accounts connect without what the
  namespace stored. On Android its account writes go to `DevLinkedCredentialStore`, which persists nothing.
- **Clearing `first-run` takes two things**: the directory *and* the accounts in the platform
  keystore; delete the directory alone and the next launch reads the accounts back. Windows:
  `clients/windows/clear-dev-namespace.ps1 -Namespace dev-first-run` clears both. Apple: also delete
  the keychain items under service `<app id>.dev.first-run` (`DevNamespace.keychainService`). The
  other two clear the same way, under their own names. Linux: remove the accounts in the app first;
  their keyring items carry `namespace=dev-first-run`.
- **Windows**: an unknown value logs a warning and opens the stored accounts.
- **Linux**: an unknown value is refused (exit 2, before the window exists, naming the fixtures it
  boots). An optimised development build (`-- --release`) carries no canned account and boots only
  `first-run`, `personal` and showcase. Stores live under `$XDG_DATA_HOME/mailcal/dev*`; `personal`
  uses the Secret Service store ([`secrets.rs`](../clients/linux/src/secrets.rs)).

> ⚠️ **Relaunching a simulator build by hand silently switches it to the personal account.**
> `xcrun simctl launch` passes none of your shell's environment, so the app opens on the
> developer's real mail with no warning. Prefix the variables with `SIMCTL_CHILD_`:
>
> ```sh
> SIMCTL_CHILD_MAILCAL_DEV_ACCOUNT=stalwart-multi xcrun simctl launch <udid> eu.allodia.mailcal
> ```
>
> Only for a relaunch without a rebuild (what survives a restart); otherwise use `boot.sh`.

> ⚠️ **`--no-core` also skips the shared composer editor on Apple.** `build-core.sh` copies
> [`clients/composer/dist/editor.html`](../clients/composer/dist/editor.html) into `MailcalUI`'s
> resources, so `boot.sh macos -- --no-core` builds green around a **stale** editor and you verify
> the old behaviour. After changing `editor.html`, drop `--no-core`, or copy it and assert it landed:
>
> ```sh
> cp clients/composer/dist/editor.html clients/apple/Packages/MailcalKit/Sources/MailcalUI/composer/editor.html
> grep -c "<a string from your change>" \
>   clients/apple/build/DerivedData/Build/Products/Debug/AllodiaMail.app/Contents/Resources/MailcalKit_MailcalUI.bundle/Contents/Resources/composer/editor.html
> ```

**macOS**: every DEBUG build is separated from the installed app, `personal` included, by
`DevNamespace` ([`DevNamespace.swift`](../clients/apple/Packages/MailcalKit/Sources/MailcalUI/DevNamespace.swift));
`DevNamespaceTests` pins that no two modes collide and none resolves to production:

| | shipped app | `personal` / unset / `demo` | `stalwart` | `stalwart-multi` | `stalwart-imap` | `stalwart-linked` | `stalwart-stored` |
|---|---|---|---|---|---|---|---|
| Keychain service | `eu.allodia.mailcal` | `…mailcal.dev` | `…dev.stalwart` | `…dev.stalwart-multi` | `…dev.stalwart-imap` | `…dev.stalwart-linked` | `…dev.stalwart-stored` |
| Engine store (`~/.local/share/`) | `mailcal` | `mailcal-dev-personal` | `mailcal-dev` | `mailcal-dev-multi` | `mailcal-dev-imap` | `mailcal-dev-linked` | `mailcal-dev-stored` |
| Preferences | `UserDefaults.standard` | suite `…mailcal.dev` | suite `…dev.stalwart` | suite `…dev.stalwart-multi` | suite `…dev.stalwart-imap` | suite `…dev.stalwart-linked` | suite `…dev.stalwart-stored` |

**Known gap:** SwiftUI `@SceneStorage` is written by the framework into the app's saved-state bundle
and stays shared with the installed app. The `NSSplitView` autosave name is namespaced
(`AppPrefs.autosaveName`). The diagnostic log is shared on purpose: one file diagnoses whatever ran
last.

- **`defaults write eu.allodia.mailcal …` edits a file the app never reads**: `defaults` resolves
  the bundle id through the sandbox container, while an unsandboxed dev build writes
  `~/Library/Preferences/eu.allodia.mailcal.plist`. Pass the **full path** to
  `defaults`/`PlistBuddy`, and `killall -u $USER cfprefsd` after writing and before reading with
  `plutil -p` (it caches both ways). Split-view frames land in the app's own domain regardless.
- **Seeding a pane width to test persistence: pick a value the layout cannot produce.** The list is
  `minWidth: 420, idealWidth: 540, maxWidth: 720`, so seeding any of those passes either way. Seed
  e.g. 600 and read the divider from `control.sh macos ui-dump` (the "Select a message to read."
  label reports its centre).
- **Sign dev builds with a persistent certificate, or macOS re-prompts for Keychain access on every
  rebuild.** The keychain partition id of an ad-hoc binary is its `cdhash:`, new each build.
  `Scripts/build-and-run.sh` re-signs with an Apple Development identity (`teamid:`) and warns when
  it cannot find one; Xcode's Run button stays ad-hoc. An "any application" ACL
  (`security add-generic-password -A`) does not get round the partition check.

**Windows**: the credential store switches to the mode's namespace
(`CredentialStore.UseDevNamespace`) and the preference files (language, window placement, pane
width, log level) move into the same dev subdir (`AppPaths.PrefsDir`), so nothing a harness run
persists reaches a normal launch. The log stays shared. `AppPathsTests` pins that no two modes share
a subdir and none resolves to the real paths.

### JMAP (default) vs IMAP fidelity

- **`stalwart` (JMAP)**: read, render, sync, **send**, calendar read, on every platform. **Not**
  mail actions (read/flag, archive, delete, move) or push: the engine's JMAP adapter lacks them
  ([`jmap.md`](jmap.md), "Known gaps").
- **`stalwart-imap`**: the full mail-action surface and **IDLE push**, on every platform. Needs the
  harness's self-signed cert delivered to the core (the dev-harness custom root: `debug_assertions`
  on every platform, and the `dev-harness` feature in Android's `--release` core). `boot.sh` handles it:

  | Platform | How the cert reaches the core |
  |---|---|
  | macOS / iOS / Linux | `MAILCAL_EXTRA_CA` names a host path |
  | Windows | the same as a Windows path (`C:\…`, not MSYS `/c/…`), inherited across `bash → pwsh → Start-Process`; `build-and-run.ps1` refuses to launch if unreadable |
  | Android | base64 intent extra `MAILCAL_EXTRA_CA_PEM`; `MainActivityCore.kt` writes it to the sandbox and sets `MAILCAL_EXTRA_CA` |

  The PEM is **added** to the bundled and OS roots (`TlsPolicy::roots(true, true, custom)`); chain
  and hostname verification stay on. With IDLE, `harness.sh deliver` lands in an already-rendered
  list with no refresh: the only faithful way to reproduce live-arrival list bugs.

### Exercising email-first autodetection against the harness

Needs a **fresh** app (no stored account). Public domains work over the network without a login
(`x@gmail.com` → IMAP card, `x@fastmail.com` → manual, `x@outlook.com` → Microsoft). For the JMAP
route against `test.local`, point the probe at the harness with `MAILCAL_AUTODETECT_WELL_KNOWN_BASE`
(debug/`dev-harness` only; also waives the probe's HTTPS requirement):

- **Android**: `adb reverse tcp:28080 tcp:28080`, then
  `adb shell am start -n eu.allodia.mailcal/.MainActivity -e MAILCAL_AUTODETECT_WELL_KNOWN_BASE http://127.0.0.1:28080`;
  type `alice@test.local`, connect with `harness-alice-pw`.
- **macOS**: `MAILCAL_AUTODETECT_WELL_KNOWN_BASE=http://127.0.0.1:28080` in the app's environment.

### Signing in to an IMAP account against the harness

From any harness boot (`first-run` included), add **`alice@localhost`**: detection finds the sign-in
server's autoconfig, setup offers "Sign in with your provider", and the browser opens the Stalwart
login (`alice@test.local` / `harness-alice-pw`). `boot.sh` delivers the certificates whenever the
harness is up. What serves it: "Signing in to an IMAP account" in
[`docker/stalwart/README.md`](../docker/stalwart/README.md).

### Meeting a certificate that does not verify

Set up a calendar-and-contacts account by hand with `https://localhost:12443` as CalDAV and CardDAV
server (`alice@test.local` / `harness-alice-pw`). Its certificate is one `boot.sh` never delivers,
so Connect is refused and the form asks to accept it
([`certificate-exceptions.md`](certificate-exceptions.md)).

### Making a stored password stop working

On Windows, `Harness.SetPassword` in
[`Mailcal.UiTests/Driver/Harness.cs`](../clients/windows/Mailcal.UiTests/Driver/Harness.cs) changes a
seeded user's password on the server. Put `harness-alice-pw` back afterwards, or `harness.sh reset`.

### Making the server refuse a login that is valid

[`imap-fault-proxy.py`](../scripts/dev/imap-fault-proxy.py) passes every byte through and refuses
only the auth command (as Dovecot's `[AUTHENTICATIONFAILED]` does while sibling folders log in):

```sh
scripts/dev/harness.sh up
scripts/dev/boot.sh android --account stalwart-imap           # build + install once
python3 -u scripts/dev/imap-fault-proxy.py --refuse-all       # or --refuse-every 5
adb reverse tcp:12993 tcp:12994                               # AFTER boot.sh, which re-points it
```

Drive each case by **replaying the launch**, since the trust root is a launch extra:

```sh
PEM="$(base64 < docker/stalwart/tls/fault-proxy-cert.pem | tr -d '\n')"
adb shell am force-stop eu.allodia.mailcal
adb shell am start -n eu.allodia.mailcal/.MainActivity \
  -e MAILCAL_DEV_ACCOUNT stalwart-imap -e MAILCAL_EXTRA_CA_PEM "$PEM"
```

- The proxy prints a line per connection (`conn[5] login REFUSED`) to match against the app log.
- `--refuse-every 5` hits **another folder** after INBOX authenticated (the mixed dial);
  `--refuse-all` refuses the first login.
- To make the credential work again without relaunching, restart the proxy **with no flags**.
  Re-pointing the reverse at the harness fails the next dial with `UnknownIssuer` (the app still
  trusts the proxy's cert).
- It cannot fail one folder of an already-connected account: IMAP keeps its session
  ([`provider-oauth.md`](provider-oauth.md), "Known gaps").

### Learning a writing style and drafting a reply against the harness

The seed appends eight of alice's own replies to `Sent Items` (five English, three Dutch, one
quoting, one signed; `docker/stalwart/seed/sent/`), dated inside a new account's sync window and
appended after the row-menu conversations; no harness expectation reads that folder's newest rows
or its count. Every recipient is a non-account `@test.local` address.

[`ai-mock.py`](../scripts/dev/ai-mock.py) is a canned OpenAI-compatible endpoint on loopback:

```sh
scripts/dev/ai-mock.py                      # http://127.0.0.1:28434/v1; --delay, --status, --key
adb reverse tcp:28434 tcp:28434             # Android only
```

Set it under Settings → Advanced → Own AI endpoint as `http://127.0.0.1:28434/v1`, any model,
declared as run in the EU by a European company. A draft gets one `[date]` gap, a summary and a task
of each other kind (Dutch when asked); learning gets one fixed description. `--delay` holds each
answer so progress states can be seen, `--status` answers every request with that status (402, 429,
500), `--key` refuses any other bearer. It logs a line per request, never its content.

## 3. Read logs in the background

```sh
scripts/dev/logs.sh macos            # follow the rotating file log
scripts/dev/logs.sh android --dump   # print the on-device log once
scripts/dev/logs.sh windows          # follow app.log (--dump prints it once)
scripts/dev/logs.sh linux            # follow the XDG log
```

Run it as a background job while you drive the app. Paths and privacy policy:
[`logging.md`](logging.md).

### The durations in that log are a measurement: read them as one

`timings.py` reduces the timing lines to `Operation | n | p50 | p90 | p99 | max`, the same shape as
the engine's `cargo bench -p mailbox-fixture` tables, so the two can be compared:

```sh
scripts/dev/timings.py                             # this machine's log + rotations
scripts/dev/timings.py ~/Downloads/app.log         # a log a user handed over
scripts/dev/timings.py --since 2026-08-12 --top 5  # one day; the slowest runs with timestamps
scripts/dev/timings.py --unmatched                 # timing lines no pattern claimed
```

For a device, dump first: `scripts/dev/logs.sh android --dump > app.log`. **Run `--unmatched` after
touching any `log::info!` that carries a duration**: a renamed line drops out of the table silently
and reads like an operation that never ran.

**A slow folder switch on Linux** is one `debug` line, `folder switch: click>dispatch ...`, written
once the frame is painted. It splits the click, the hand-offs to the core and back, each pane's redraw
and the paint, so the stage that owns the time is the one to open (the field list is in
`clients/linux/src/ui/switch_trace.rs`). It is not a `timings.py` operation, and it needs the debug log
level.

### What a first sync costs, on a real account

```sh
scripts/dev/first-sync-trial.sh build    # macOS only, once: the optimised development build
scripts/dev/first-sync-trial.sh drawn    # the list drawn from the list feed (list-feed.md)
scripts/dev/first-sync-trial.sh off      # drawn from the snapshot, on a second empty profile
```

`drawn` and `off` each start an optimised development build on an empty profile of its own and record
it until the app quits. Add the account by hand; your stored accounts are not opened. On Linux they
build the app first, and the profiles are under `~/.local/state/mailcal-trial`; on the Mac they are
`first-run-2` and `first-run-3`. The result is `~/.local/state/mailcal-trial/results/<feed>-<time>/`
on both: `samples.jsonl`, one line a second, and `summary.txt`:

- **CPU**: 100% is one core. Threads of one name are added up; the last column is the busiest one.
- **Main thread above 50% and 90%**: for how many seconds it was that busy.
- **Longest main-loop wait** (Linux) or **main held** (macOS): how long a click would have waited.
  This is what a person feels as a hang, and a blocked main thread uses no CPU.
- **Memory**: the peak. The Mac's footprint and Linux's resident size are not the same measure.
- **The table at the end**: the core's own durations, from [`timings.py`](../scripts/dev/timings.py).

How each figure is measured, and what it misses, is at the top of the host's recorder:
[`record-load.py`](../scripts/dev/record-load.py) (Linux),
[`thread_recorder.py`](../scripts/dev/thread_recorder.py) (macOS).

- ⚠️ **The application log stays on the machine.** An error in it quotes what a server answered, which
  can name a folder or an address. On Linux the whole log, at debug level, is in the result as
  `app.log`; on the Mac it stays where the app writes it. Share `summary.txt`, not the folder.
- **A fair comparison needs the same account state in both runs**: the same messages, folders and sync
  depth. A first sync of a real account is not repeatable: mail arrives, and the server has the
  mailbox in its cache the second time. Repeat both runs, in turn, before reading a small difference,
  and do not compare one host with the other.
- **It is not quite the build that ships**: `dev-harness` is compiled in, and the main thread is asked
  for a sign of life 20 times a second. On Linux the debug level writes more log lines; on the Mac the
  app runs outside the sandbox, and "Include more detail" is best left off.
- **`drawn` still builds the snapshot** beside the feed, so its core threads do the work of both.
- **On the Mac, answer "Not now" when the app asks to open mail links**, or this build becomes the mail
  app. It does not quit while that question or "Your name" is open.
- ⚠️ **On the Mac, `--configuration Release` is no substitute** for `build-and-run.sh --macos
  --optimised`: it ignores `MAILCAL_DEV_ACCOUNT` and opens the shipped app's store.

## 4. See it: screenshots

```sh
scripts/dev/screenshot.sh macos [out.png]     # whole screen; prints the saved path
scripts/dev/screenshot.sh iphone
scripts/dev/screenshot.sh android
scripts/dev/screenshot.sh windows             # the WinUI window itself (PrintWindow)
scripts/dev/screenshot.sh linux               # the window, when the client runs headless
```

macOS captures the **whole screen** and the app may not be frontmost; for store captures use
`showcase.sh` (§4b).

**On Linux, launch headless to photograph**:
`MAILCAL_DEV_ACCOUNT=demo clients/linux/build-and-run.sh --headless`. Otherwise `screenshot.sh linux`
returns the whole screen (GNOME offers no per-window capture). ⚠️ A `GtkPopover` (autosuggest, menu,
dropdown, tooltip) is its own surface, so a *window* capture omits it and a working feature looks
broken; the headless output capture includes it. Cross-check with
`control.sh linux ui-dump | grep -i "<the popover's list>"` or `control.sh linux agent dump`.
Details: the `debug-app` skill and
[`clients/linux/README.md`](../clients/linux/README.md#capture-and-control-the-window).

### Linux semantic acceptance

```sh
scripts/dev/test-linux-ui.sh --start-harness       # whole run, private compositor
scripts/dev/test-linux-ui.sh --list-legs           # each leg and what it covers
scripts/dev/test-linux-ui.sh --no-build --leg meeting   # one leg, after the legs it needs
```

Legs drive the Stalwart harness, then the showcase for notices no fixture can stage, through the
[test agent](test-agent.md); AT-SPI is asked only what a screen reader gets. Never a personal
account. Artifacts (states, AT-SPI tree, logs, `leg-times.tsv`) land in
`target/ui-test-artifacts/linux/<timestamp>`.

## 4b. Showcase mode: the store screenshot set

`MAILCAL_SHOWCASE` boots a **seeded in-memory dataset** (two fictional accounts, mail, a calendar):
nothing persisted, no network, background sync off, so no personal mail, notification or
permission dialog reaches a capture. Debug builds only.

- **Language**: `MAILCAL_SHOWCASE=<locale>` seeds that locale's mail *and* pins the chrome to it for
  the launch; any catalog locale (`en` · `nl` · `de` · `fr` · `es` · `it` · `pt`). `=1` follows the
  app's own language.
- **Screen**: `MAILCAL_SHOWCASE_SCREEN` = `list` (default) · `reply` · `settings` · `add-account` ·
  `calendar` · `invitation` ([`invitations.md`](invitations.md)) · `meeting`
  ([`conferencing.md`](conferencing.md)) · `signatures`. `signatures` must be **named explicitly**
  (not in `--screen all`): only Windows and Linux drive to it.

```sh
scripts/dev/showcase.sh macos                            # 8 captures x 7 languages
scripts/dev/showcase.sh iphone --locale nl
scripts/dev/showcase.sh android --screen reply --no-build
scripts/dev/showcase.sh ipad --simulator "iPad Air 13-inch (M4)"
scripts/dev/showcase.sh android --serial emulator-5554   # a specific device
scripts/dev/showcase.sh android-tablet-10                # Play's 10-inch slot
scripts/dev/showcase.sh android-tablet-7 --locale nl     # Play's 7-inch slot
scripts/dev/showcase.sh windows --screen settings        # on a Windows host
scripts/dev/showcase.sh linux --locale de                # on a Linux host
```

Output: `showcase-screenshots/` (git-ignored), `<target>-<locale>-<screen>.png`. Layout, store-valid
sizes (each **asserted**; a mismatch deletes the file), the Play feature graphic and the two ways a
run photographs the wrong build or device: [`store-screenshots.md`](store-screenshots.md).

| | Launch flag | Chrome language | Capture |
|---|---|---|---|
| macOS | env var | `-AppleLanguages` (session-only) | `screencapture -l <CGWindowID>`, window alone; app sizes itself to 1440×900 pt |
| iPhone / iPad | env var via `SIMCTL_CHILD_*` | `-AppleLanguages` | `simctl io screenshot`, 09:41 status bar |
| Android | intent extra | `adb shell cmd locale set-app-locales`, reset afterwards | `adb exec-out screencap`, display held awake, 09:41 status bar |
| Windows | env var | in-memory MRT-Core override (session-only) | `PrintWindow` + `PW_RENDERFULLCONTENT`; app pins 1440×900 epx, ignores and does not persist saved placement and pane split |

Traps and guards:

- **Linux**: refuses an unreachable screen name (exit 2) rather than falling back to the list.
  **`flatpak kill eu.allodia.mailcal` first**: GTK single-instances on the app id, so an installed
  Flatpak swallows every launch and the set photographs it, real accounts included.
- **Android devices**: every capture names its emulator in the git-ignored
  `scripts/dev/devices.local.sh` (copy `devices.local.sh.example`). Tablets fall back to
  `Small_Tablet` / `Pixel_Tablet`; the phone has no fallback and **refuses rather than shoot the
  attached device** (usually the developer's own phone). `--avd` overrides for one run, `--serial`
  skips resolution. Tablet targets boot their AVD if needed, shut it down afterwards, and pin
  portrait, re-asserted per capture.
- **The showcase-launch proof.** A screenshot of real mail passes the `MIN_CAPTURE_BYTES` blank
  floor, and a binary that predates showcase mode ignores the flag. So every capture first checks
  that **this launch's** log bytes contain the line `boot::build_showcase` logs from inside the
  in-memory engine, in the seeded locale; a failure stops the client and writes no PNG. The marker is
  `SHOWCASE_LOG_MARKER` in `scripts/dev/lib.sh`, spelled in Rust, bash and PowerShell and kept in
  step by [`cargo xtask check-showcase-flag`](../xtask/src/showcase_flag.rs). If a run aborts with
  "did NOT enter showcase mode" while the app plainly is, suspect `client_log_path`; the byte count
  in the error says whether the log was found.
- **Windows** also requires the built assembly to contain the showcase driver before launching
  (`clients/windows/showcase.ps1`). That needs a raw byte search: .NET stores literals as UTF-16 at
  any alignment, so `Select-String -Encoding unicode` misses an odd-aligned one.
- **`reply`** has the furthest to load (sync, body, composer WebView, quote). Its settle is 16 s and
  `min_capture_bytes` gives it its own floor (120 kB): a half-loaded composer with a spinner is
  ~63 kB of real app and passes a blank-frame floor. The reply text is the core's
  (`showcase_reply`), inserted as plain text ([`composer-security.md`](composer-security.md),
  Gate 11).
- **Physical Android**: the script holds the display awake, asserts `Awake` before each shutter and
  rejects implausibly small captures (a sleeping screen returns black PNGs with success).
- **Android status bar**: SystemUI demo mode pins 09:41, full battery unplugged, full wifi, cellular
  hidden, every element set explicitly (demo state survives `exit`/`enter`), undone at the end with
  `sysui_demo_allowed`. Before **every** shutter the script exits and re-enters demo mode (a cold
  boot otherwise draws two wifi glyphs, and the first `enter` of a run lays the clock out wrong),
  clears notifications, and dismisses the keyboard on `reply` (BACK only while
  `dumpsys input_method` reports `mInputShown`, else BACK leaves the composer; disabling IMEs does
  not work).
- **Notifications are cleared on emulators only** (`ro.boot.qemu`) with `cmd notification snooze`,
  which is one-way (`unsnooze` is denied to the shell); demo mode's `notifications -e visible false`
  is a no-op and `icon_blacklist` covers system icons only. On a physical device they stay and the
  script says so. **Capture store assets on an emulator.**
- None of the status-bar work can be asserted: SystemUI ignores demo broadcasts while disallowed and
  nothing reports what the bar draws. The screenshot is the evidence.

## 5. Control it

Prefer the **deterministic launch hooks**: debug builds only (`#if DEBUG` in
`MailboxModel.Debug.cs`; `cfg(debug_assertions)` in the core). Android has no env vars: a hook
reaches it only as an intent extra that `clients/android/build-and-run.sh` forwards, so check that
script before trusting a hook there.

```sh
MAILCAL_OPEN_FIRST=1 scripts/dev/boot.sh macos     # open the first message
MAILCAL_CALENDAR=1   scripts/dev/boot.sh iphone    # start on the calendar
MAILCAL_OFFLINE=1    scripts/dev/boot.sh iphone    # Apple: reads as offline, banner up
# Apple: a locked Keychain at launch. Any of read, list, write and delete, separated by commas; with
# MAILCAL_KEYCHAIN_ANSWERS_ONCE=<path>, only until that file exists, so Retry can then succeed.
MAILCAL_KEYCHAIN_FAILS=read,list scripts/dev/boot.sh iphone --account stalwart-stored
# Apple: the app killed while it writes a Keychain item, over and over, on a connected device or a
# sandboxed Mac build (MAILCAL_KEYCHAIN_KILL; the script's header says how to install one first).
scripts/dev/keychain-kill.sh
# Android: the app killed while it writes to an account vault, over and over, on a connected device
# (MAILCAL_VAULT_KILL; the script's header says how to install a build for it first).
scripts/dev/vault-kill.sh
# Windows: a Credential Manager that will not list; `unlisted-once` lets Retry through.
MAILCAL_FAKE_KEYSTORE=unlisted scripts/dev/boot.sh windows --account first-run
MAILCAL_OPEN_SUBJECT="HTML message with a remote image" scripts/dev/boot.sh linux  # open by exact subject

# Windows: swipe the first row (delete|archive|star) through the gesture's code path. The undo
# window stays open ~4 s: screenshot (or Undo) within it, or wait to see the action dispatched.
MAILCAL_SWIPE=archive scripts/dev/boot.sh windows

# Windows: open nothing outside the app (browser sign-in, link, Join); the UI suites use it.
MAILCAL_NO_EXTERNAL_OPEN=1 scripts/dev/boot.sh windows

# Windows: read Settings → Automatic replies' message editor for what was typed only this often (ms),
# so leaving the page or closing Settings is the only thing that carries it; the UI suites use it.
MAILCAL_REPLY_EDITOR_SAMPLE_MS=60000 scripts/dev/boot.sh windows

# Core: the RSVP delivery verdict. The ONLY way to the "the organiser wasn't told" prompt
# (invitations.md, "Exercising it"); the failure path also needs the CalDAV half.
MAILCAL_FAKE_REPLY_DELIVERY=failed:5.2 scripts/dev/boot.sh windows --account stalwart-imap

# Core: a server lookup finds calendar/contacts at this URL. The ONLY way to the paused use and its
# Review question (account-autodetect.md rule 14). The lookup runs only once a stored server refuses
# the sign-in or says its start is gone, so change the harness password; Allow really connects.
MAILCAL_FAKE_SERVER_CHANGE=http://localhost:28080 scripts/dev/boot.sh windows

# Core: the list feed (list-feed.md). `shadow` compares its rows with the list on screen after every
# rebuild and logs the counts ("mail list check"); `drawn` is for a client that draws from it.
MAILCAL_LIST_FEED=shadow scripts/dev/boot.sh linux

# Core: hold the download bar up. `<fetched>/<total>` determinate, bare `<fetched>` indeterminate.
MAILCAL_FAKE_SYNC_PROGRESS=1200/3387 scripts/dev/boot.sh windows

# Core: the background hint (sync-progress.md). `<account-id>:<done>/<total>` is the folder phase,
# `<account-id>:<done>` the body phase; comma-separated for several. Showcase ids are addresses.
MAILCAL_FAKE_SYNC_HINT=eva.jansen@example.com:3/12 scripts/dev/boot.sh windows
MAILCAL_FAKE_SYNC_HINT=eva.jansen@example.com:2022 scripts/dev/boot.sh macos

# Core, showcase only: the first account's calendar paused for a server on another site; Allow is
# refused (no servers to change).
MAILCAL_SHOWCASE_SERVER_CHANGE=1 MAILCAL_SHOWCASE=1 scripts/dev/boot.sh macos

# Core, showcase only: the first account asks to sign in again for mail and calendar
# (provider-oauth.md rule 11); signing in opens the account's page. Works in a debug build or a
# release core with `dev-harness`, as Android's build-and-run.sh --release builds it (so does the above).
MAILCAL_SHOWCASE_REAUTH=1 MAILCAL_SHOWCASE=1 scripts/dev/boot.sh macos

# Core, showcase only: every question the core can ask (notices.md rule 8): a sent copy missing from
# Sent and an unpassed invitation reply on the first account (answering does nothing visible), and
# a changed time zone.
MAILCAL_SHOWCASE_QUESTIONS=1 MAILCAL_SHOWCASE=1 scripts/dev/boot.sh macos

# Core, showcase (either dataset) and demo only: the writing assistant offered (ai.md rule 5).
MAILCAL_OFFER_AI=1 MAILCAL_SHOWCASE=1 scripts/dev/boot.sh macos

# Apple, harness accounts: store an Allodia sign-in for this address that the account service
# never issued, so it refuses it at launch and the sign-in shows as ended (entitlement.md). It asks
# the production account service; Sign in again replaces the entry.
MAILCAL_ALLODIA_ENDED=alice@test.local scripts/dev/boot.sh iphone --account stalwart

# Every platform: start light or dark (`system` restores the machine's); a Settings pick still wins
# for the session, nothing persisted.
MAILCAL_APPEARANCE=dark scripts/dev/boot.sh macos

# Linux: 1.5x text and animations off, which a private compositor cannot set.
MAILCAL_LARGE_TEXT=1 MAILCAL_REDUCED_MOTION=1 scripts/dev/boot.sh linux -- --headless
```

**`MAILCAL_OFFER_AI`** stages, on a boot with an account, for the first account: two learned styles
("Work", reveal shown, the drafting style; "Newly learned", reveal not shown, pages in English,
Dutch and German with greetings and sign-offs only); an own endpoint `http://localhost:11434/v1`,
model `showcase-canned`, declared EU-native; and on the showcase, seven learnable sent messages
(four English, three Dutch), so its review is Ready while the second account's is NothingUsable.
Nothing leaves the device. A draft from `showcase-canned` is canned (a summary, a `[delivery date]`
gap, a file to attach, a task) and reaches Drafted; any other model ends Failed, unreachable.
Learning always fails as unreachable (Learning → Failed with Try again); a typed key is refused.
Without the hook an in-memory boot offers AI to nobody, which keeps it out of store captures.

**`MAILCAL_APPEARANCE`**: Windows' `control.ps1` keeps it between verbs, so a whole suite can run in
dark. On Windows it paints every window the app opens, until a pick in Settings repaints the app. `showcase.sh` sets it per shot (light per screen plus `<locale>-list-dark.png`) and overwrites
an ambient one ([`store-screenshots.md`](store-screenshots.md)).

A launch behaviour that is a real product affordance ships as a command-line flag, never a
`MAILCAL_*` hook. **Release-safe launch flag**: `--calendar` (or `/calendar`), `Mailcal.exe --calendar`, opens the
calendar grid on today, scrolled to now, in every configuration and on a second launch of the running
app. It and `MAILCAL_CALENDAR` both end at `MainWindow.ShowCalendarSurface`.

### Direct input

```sh
scripts/dev/control.sh android tap <x> <y> | text "<s>" | key back | swipe ... | ui-dump
scripts/dev/control.sh macos  agent dump | press <filter> | fill <filter> value=<text> | settle | escape h=<h> | verbs
scripts/dev/control.sh iphone agent dump | press <filter> | fill <filter> value=<text> | settle | scroll h=<h> direction=up
scripts/dev/control.sh iphone ui-dump | find "<label>" | press "<label>" | probe <x> <y> | tap <x> <y> | text "<s>"
scripts/dev/control.sh macos  tap <x> <y> | text "<s>" | key return | find "<label>" | ui-dump
scripts/dev/control.sh windows open-first | calendar | home | swipe <delete|archive|star> | ui-dump
scripts/dev/control.sh linux agent dump | press <filter> | fill <filter> value=<text> | settle | screenshot path=<png> | verbs
scripts/dev/control.sh linux activate "<accessible name>" | find "<accessible name>" | set-text "<accessible name>" "<value>" | ui-dump
```

The **`debug-app` skill** owns how to drive each platform: the test agent first on Linux, macOS and
the simulators ([`test-agent.md`](test-agent.md)), then `macos-ax.swift`, idb and AT-SPI for
gestures, real keys and outside accessibility reads. The traps that read as app bugs:

- **macOS** `control.sh` (Accessibility API + `CGEvent`) needs Accessibility permission for the
  terminal's host app; without it, reads are empty and clicks swallowed, and `control.sh macos`
  exits 3. SwiftUI **`.swipeActions` do not fire from synthetic events**: ask for a hand test.
- **iOS idb** cannot enumerate the **navigation bar** (one unlabelled `AXGroup [220,89]`), so a
  toolbar item missing from `ui-dump` is not a finding; use `control.sh iphone agent dump`, or
  `probe <x> <y>` then `tap`. Never hand-roll a bare `idb` call: with a second simulator ever used it
  dies with *"No udid provided and there are multiple companions"*. `control.sh` resolves the booted
  simulator via `simctl`, so it never drives a physical device
  ([`scripts/dev/device.sh`](../scripts/dev/device.sh) does).
- **Assert VoiceOver reachability, not pixels.** `.accessibilityLabel` on an
  `.accessibilityElement(children: .contain)` container collapses it into one node on iOS (not
  macOS), hiding its controls from VoiceOver while the screenshot looks fine. After adding or
  wrapping a container, dump both and compare:

  ```sh
  scripts/dev/control.sh iphone ui-dump | grep -cE "Organiser|When|Where"   # 0 on a collapsed card
  scripts/dev/control.sh macos  ui-dump | grep -cE "Organiser|When|Where"
  ```

- **Windows** `control.sh windows` relaunches the built exe into a known state through the hooks
  (the app is single-instanced). `home` re-syncs the INBOX, which is how JMAP picks up
  `harness.sh deliver`; on `stalwart-imap` IDLE delivers it. To **assert** on the WinUI tree,
  dot-source [`clients/windows/uia.ps1`](../clients/windows/uia.ps1) and read the
  **`verify-windows-ui` skill** first: several automation traps give a green assertion for something
  not on screen.

### Apple: the other half, for assertions rather than exploration

`control.sh` drives a running app in about a second, but holds no **gesture**.
[`clients/apple/Scripts/test-ui.sh`](../clients/apple/Scripts/test-ui.sh) finds and presses through
the same test agent and adds XCUITest for launch, real keys and chords, and gestures; it relaunches
and runs compiled tests, so it is for repeatable assertions, not exploring.

```sh
clients/apple/Scripts/test-ui.sh                           # the booted iPhone simulator
clients/apple/Scripts/test-ui.sh --only CalendarPinchTests # one class, or one test
```

Every test but the harness classes (those launched through `HarnessApp`) uses the in-memory showcase
(no harness, account or network). Those need `scripts/dev/harness.sh up`, and the script stops
before building when the harness's certificate is missing: `scripts/dev/harness.sh certs`.
Simulator only: a physical device cannot reach the agent's socket on the Mac.

### WinUI touch can be injected

Win32 `InitializeTouchInjection` / `InjectTouchInput` deliver genuine touch to `SwipeControl`,
`ScrollView` and the calendar's pointer owner from an unelevated, unpackaged process. (The WinRT
`InputInjector` needs `inputInjectionBrokered` and package identity; the Win32 one does not.) Use
[`clients/windows/touch.ps1`](../clients/windows/touch.ps1); its header and the `verify-windows-ui`
skill carry the five traps, including that it is a **real finger** landing on whatever window is
under the point.

It cannot land a gesture one frame into the previous gesture's animation, where the calendar's
swallowed-swipe race lives ([`calendar.md`](calendar.md) §9). That race is covered by
`clients/windows/Mailcal.Tests/CalendarFlickTests.cs`, which owns the clock. Use both.

### Seeing a new-mail notification

**macOS**: boot `--account stalwart-imap` (IDLE delivers into the running app), let the launch sync
settle, then `harness.sh deliver`. What reads as broken but is not:

- mail already in the Inbox when the core was built is marked seen and announced by nothing;
- macOS suppresses a banner while its app is frontmost (a debug build works round it with
  `DebugForegroundNotificationPresenter`);
- permission is asked only once an account exists and the usage-statistics question is answered, so
  a namespace where neither happened never prompts or posts ([`background-sync.md`](background-sync.md)).

**Windows and Linux** raise theirs the same way. A real **click** is the shell's and no suite reaches
it, so click by hand, aiming deliveries at an account the mailbox is showing **and** one it is not
(open in place against search after an account switch). On Linux a click reaches a running dev run;
one that has quit starts only if the session bus has a service file for the app id (the Flatpak
installs one, a dev run does not; `click_notification_cold` in `test-linux-ui.sh` writes one).

⚠️ **A click that STARTS the Windows app cannot reach the harness account.** COM starts it with the
shell's login-time environment, which has no `MAILCAL_DEV_ACCOUNT` (setting it for the user does not
reach the shell), so it opens the ordinary store and opens nothing: exactly the bug's shape. Check
that half against a real account. `Mailcal.UiTests/Suites/NotificationClickTests.cs` is unaffected
(it activates with the harness's environment). The log separates outcomes:
`notification click: opening the message it named`, then silence (opened) or
`the message it named is not in the list, nothing opened`.

**A click that STARTS the macOS app can reach the harness**: `launchctl setenv MAILCAL_DEV_ACCOUNT
<mode>` (`launchctl unsetenv` afterwards), and with a release build installed, build the dev one
under another id (`MAILCAL_APP_ID=org.mailcal.client MAILCAL_APP_NAME=MailCal scripts/dev/boot.sh
macos …`), or the click may start the installed app on your accounts. `--account stalwart-multi` is
JMAP, which the harness does not push: press **Sync** after a delivery.

## 6. Physical iOS device: background sync + notifications

A simulator runs no `BGTaskScheduler` and draws no banners. Use a real device with
`scripts/dev/device.sh`; the **`ios-device-bgsync` skill** owns the loop, its preconditions and how
to read the result.

```sh
scripts/dev/device.sh doctor          # device + Developer Mode + signing team: run first
scripts/dev/device.sh all             # build + install + launch; add a real account in the app
scripts/dev/device.sh bgsync          # 1st pass → SEEDED (no notification, by design)
scripts/dev/device.sh bgsync          # after new mail → DETECTED → banner on the device
scripts/dev/device.sh logs --grep RE  # pull the on-device log; `marks` prints the high-water marks
```

The harness is loopback-only: a physical iOS device uses a **real account** and real inbound mail
(Android reaches the harness through `adb reverse`). For a self-serve loop on a simulator/emulator,
pair `MAILCAL_RUN_BGSYNC=1` (iOS) or
`adb shell am broadcast -a eu.allodia.mailcal.DEBUG_RUN_SYNC -p eu.allodia.mailcal` (Android) with
`harness.sh deliver`. Contract: [`background-sync.md`](background-sync.md).

## 7. Testing Apple against your **real** accounts: the Keychain trap

> **A dev-signed build silently reads only the Keychain items it already owns.** Item ACLs bind to
> the signature that created them, so `build-and-run.sh --macos` (Apple Development) cannot read
> what the installed **Developer ID** app wrote. No prompt, no error: the app boots with **fewer
> accounts**, and any it does read may be a **stale copy it wrote on an earlier run**, so a healthy
> account can present as `invalid_grant` and be misdiagnosed as a provider-side expiry.

Count stored configs with `security dump-keychain | grep -c '"svce"<blob>="eu.allodia.mailcal"'`.
Use a build signed like the installed app (`--no-notarize` suffices: the ACL keys on the signing
identity), run from the export directory so the installed app stays put:

```sh
clients/apple/Scripts/package.sh --no-notarize
open clients/apple/build/package/export/AllodiaMail.app
codesign -dv --verbose=2 <app> 2>&1 | grep Authority=Developer   # must match the installed app's
grep -E "NewAccounts|syncing [0-9]+ account" ~/.local/share/mailcal/mailcal.log | tail -2
```

- One address can have **several Keychain items**, one per signing identity; prune stale ones by
  hand, since the app cannot tell them apart.
- **Quit the running app before starting another build on the same store**: both open the same
  SQLite file, and `~/.local/share/mailcal` is the real one.

## 8. Testing Apple the way the Mac App Store runs it

An ordinary macOS build is **not sandboxed**; the Store's is, and a sandbox-only failure passes every
gate here (a loopback listener for Google sign-in needs `com.apple.security.network.server`; the MCP
socket in the App Group container needs the group).

```sh
clients/apple/Scripts/build-and-run.sh --macos --sandboxed          # add --configuration Release for optimisation too
```

The app then carries exactly `App/AllodiaMail.appstore.entitlements`, the Share Extension the Store's
group set, and the relay is sandboxed with the group. For the Store's own archive and signing with
the release core: `clients/apple/Scripts/package.sh --sandboxed`
([`clients/apple/README.md`](../clients/apple/README.md), Flow B).

**It needs a development provisioning profile that grants the app group** (`keychain-access-groups`
and `com.apple.security.application-groups` are restricted; ad-hoc signing has no team, and Xcode's
*Mac Team Provisioning Profile* grants no group). Without one the build stops at
`"AllodiaMail" requires a provisioning profile`. In the developer portal: Identifiers ▸ the app id ▸
enable **App Groups** ▸ assign the group ▸ Save; then Profiles ▸ **+** ▸ **macOS App Development** ▸
that App ID ▸ your Apple Development certificate ▸ this Mac. Double-click the download, copy it into
`~/Library/Developer/Xcode/UserData/Provisioning Profiles/`, or set
`MACOS_DEV_PROVISIONING_PROFILE=<path>`.

**The Share Extension needs its own**, made the same way for `<app id>.share` (same group,
certificate, Mac); `MACOS_DEV_SHARE_PROVISIONING_PROFILE=<path>`. The script stops without it
rather than build an extension that stages shares where the sandboxed app does not look
(`ShareBox.shared`).

- **A profile names one Mac** by the *Provisioning UDID* from `system_profiler SPHardwareDataType`
  (not `IOPlatformUUID`). One that does not list the machine gets the app killed before `main()`
  with nothing on stdout (AMFI -413, "No matching profile found"); the resolver checks the device
  list first.
- **It expires**, with the same silent kill. Renew before the date.
- **The store moves**: a sandboxed build uses
  `~/Library/Containers/<app id>/Data/.local/share/mailcal`, so accounts, mail and the log do not
  carry over either way, and the Keychain treats it as a different app (section 7).

An unsandboxed dev build keeps the Share Extension on `App/AllodiaMailShare.macOS.entitlements`,
reaching the hand-off through a home-relative path; `--sandboxed` signs it with the group under a
profile of its own App ID ([`os-integration.md`](os-integration.md)).

## Build time and disk

The repo's defaults are tuned; the rest is per-machine.

### `cargo clean` is a symptom, not a maintenance task

A clean throws away the gap between a 10-second and a 3-minute rebuild; if you clean for disk, find
what is misconfigured. ⚠️ **Except once `target/` has bloated**: a 34 GB target on a 96%-full disk
rebuilt 19 crates in 479 s (mostly kernel wait) against 57 s for a cold build of everything, so past
that point `rm -rf target` is the fastest move. Check `du -sh target` first.

What the repo already does, and what to keep in mind when editing it:

- **`debug = 0` in `[profile.dev]` and `[profile.test]`**, ours and dependencies alike. On Apple,
  `split-debuginfo=unpacked` otherwise keeps DWARF in per-CGU objects that Cargo never evicts (one
  tree held 39.5 GB). For a backtrace with file and line, use `--profile debugger` or
  `CARGO_PROFILE_DEV_DEBUG=line-tables-only` for one invocation. `[profile.release]` is unchanged.
  ⚠️ **`[profile.test]` must repeat the `debug` key**: `cargo test` (so `cargo xtask gate`) does not
  inherit it from `dev`, while the `package."*"` override is inherited. A build fix placed only in
  `ci.yml` reaches nobody who builds locally.
- **`cargo rustc --crate-type`, not a third `[lib] crate-type`**: crate-type is not per-target, so a
  declared iOS `staticlib` made every other platform build a 1.9 GB archive only
  [`build-core.sh`](../clients/apple/Scripts/build-core.sh) opens.
- **Duplicate toolchains**: compare `rustup toolchain list -v` with `rustc +<name> --version`;
  several ~1.5 GB copies can be one rustc. The sibling engine repo has no pin and builds on
  `stable`, so keep that one.
- **Stale test binaries**: every rebuild links a new test executable and keeps the old (434 of them,
  5.7 GB, in a day). Deleting test executables (`<target>-<hash>`) under
  `target/debug/build/*/*/out/` older than a couple of days is safe (worst case a relink). The
  same directories hold each build script (`build_script_build`) and proc-macro library, which are
  old because they are stable: deleting one, or the `.rlib`s, rebuilds every crate that depends on
  it.

**On macOS, check Gatekeeper before you profile anything.** `syspolicyd` and `XProtectService`
assess every new executable on first run, so a workspace test run pays one assessment per test
binary, invisible to a profiler (low CPU, constant disk reads): measured 35.8 min wall for 19.3 s of
tests. Fix: **System Settings → Privacy & Security → Developer Tools**, add the app hosting the build
(terminal or editor), restart it; it covers everything it spawns. Measured 35.8 → 7.8 min. It does
not disable Gatekeeper; `spctl --master-disable` is not the answer.

### The incremental cache is 20 GB, and nothing reclaims it

`target/*/incremental` is pure cache. Cargo keeps a session directory per compilation context and
prunes none; each engine re-pin or toggle of the local-engine `[patch]` mints a fresh set (~430 MB
for `mailcal-app`), so deleting "old" directories reclaims nothing. Two days on one branch left
20 GiB. No cargo collects it: `cargo clean` has no age or size option, and `cargo clean gc` (`-Zgc`)
and `cache.auto-clean-frequency` cover `$CARGO_HOME` only.

Dropping it costs one slower rebuild (measured 3.3 s warm, 12.0 s once after, 3.4 s thereafter;
a larger cache cost 70 crates and 323 s), so it is your disk trade to make:

```sh
rm -rf target/*/incremental        # safe, always; costs one non-incremental rebuild
du -sh target/*                    # where the rest went
```

Leave the rest of `target/debug/build` alone: that is the three-minute rebuild.

### Link with lld

On Windows, `lld-link.exe` (Visual Studio's optional *C++ Clang tools for Windows*) is faster than
`link.exe` (measured 10.60 s → 7.96 s for a one-line change, `cargo build -p mailcal-ffi`, arm64). It
cannot be tracked (a box without the component fails to link), so put it in a `.cargo/config.toml`
**above** your checkouts, which Cargo merges in:

```toml
# D:\repos\.cargo\config.toml: applies to every checkout beneath it, committed to none
[target.aarch64-pc-windows-msvc]
linker = "lld-link.exe"
[target.x86_64-pc-windows-msvc]
linker = "lld-link.exe"
```

⚠️ Set `linker` and **nothing else**: a `rustflags` key for the triple *shadows* the repo's and drops
`-C target-feature=+crt-static`, whose absence fails Store certification. After adopting it, and
after any Visual Studio update:

```powershell
. .\clients\windows\rust-crt.ps1
Assert-StaticCrt -Dll .\target\debug\mailcal_bindings.dll
```

If `lld-link` goes missing, delete the file: the build falls back to `link.exe`, slower, never wrong.

### Worktrees each grow their own `target/`

A `.claude/worktrees/*` checkout builds in its own `target/` (whole dependency tree, several GB),
removed with the worktree. Never share one build directory between checkouts
([`AGENTS.md`](../AGENTS.md), "Every checkout builds in its own `target/`"): Cargo names artifacts by
workspace-relative path, so a checkout can be handed another's binary, and a test asserting
`2 + 2 == 5` reports `1 passed`.

### Share the compile work with kache

[kache](https://github.com/kunobi-ninja/kache) keys on content with workspace, target and Cargo home
paths mapped to placeholders, so it hits across worktrees (sccache keys on absolute paths and
misses, base-directory setting included). Set it up once per machine; `kache init` writes the
`rustc-wrapper` into your own `~/.cargo/config.toml`, never a tracked one (that would break the
Flatpak SDK sandbox and the CI jobs that build without it):

```sh
cargo install kache --locked
kache init
kache doctor --probe        # compiles a throwaway crate and proves a local hit
```

`cargo xtask gate` notes when cargo is not using it; a build without it is the same build, slower.
Cold `cargo build -p mailcal-ffi`, Windows arm64: 233 to 267 s without, 102 s in a worktree filled
from the main checkout, 87 s in a second build directory of the same checkout. A hit is a clone where
the filesystem supports it and a copy otherwise (ext4: 54 s for 4.6 GB per build directory; a
`--clients` gate on Linux fills four).

A worktree hits only with:

- **The same gitignored inputs**: without `.env` or the brand files our own crates miss, correctly.
  [`.worktreeinclude`](../.worktreeinclude) copies them into Claude Code worktrees; a plain
  `git worktree add` copies nothing, and `mailcal-oauth`'s build warns when the main checkout has a
  `.env` and the worktree does not.
- **The same cargo configuration**: a worktree under `.claude/worktrees/` also reads the main
  checkout's `.cargo/config.toml`, so an array there is passed twice and nothing matches;
  [`.cargo/config.toml`](../.cargo/config.toml) keeps every value a string.
- **Cacheable units**: Windows caches a DLL (the `mailcal-ffi` cdylib), but an executable or a test
  binary only with `cache_executables = true` under `[cache]` in kache's configuration, and MSVC's
  `cl.exe` passes through (`ring`'s C compiles every time). macOS and Linux cache executables and
  build scripts too.

When a result cannot be squared with the diff, rerun that build with `RUSTC_WRAPPER=` set to
nothing; `kache explain <crate>` says why a crate missed.

## Known gaps / follow-ups

- **No `--set docs` driver for Linux**: `doc_screens_for` in
  [`showcase.sh`](../scripts/dev/showcase.sh) offers none, because the `setup-*` moments need a
  typed address and the Linux setup flow takes no seeded one.
- **Android tablets are single-pane** (no `WindowSizeClass`/list-detail layout), most visible in
  the 10-inch `list` and `settings` captures. Closing it needs a layout, not a screenshot change.
- **A tablet AVD the run booted may lose its app install** (`-no-snapshot` plus `emu kill`), so a
  later `--no-build` run finds no activity; the showcase check fails loudly. Re-run without
  `--no-build`.
- **macOS showcase PNGs keep an alpha channel** (`screencapture -o -l`). Flatten if a store rejects
  transparency.
- **Windows `control.sh` is launch-hook only**: no pixel `tap`/`text`/`swipe`; `ui-dump` is
  read-only. Use `touch.ps1` or the `verify-windows-ui` skill for input.
- **Android dev runs share the real preferences**: app-wide `SharedPreferences` (e.g.
  `diagnostic_log_debug_enabled`) are not isolated by `MAILCAL_DEV_ACCOUNT`, so a toggle flipped in
  a harness run persists for the real app. Windows and Apple DEBUG builds isolate them (§2).
