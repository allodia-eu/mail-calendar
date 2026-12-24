# Background mail delivery + new-mail notifications: cross-platform contract

**Scope.** How every Allodia Mail & Calendar client keeps delivering mail when it is **not in the
foreground**, and raises a **local new-mail notification** when it finds some. On the desktop
(macOS, Windows, Linux) the process keeps running while the window is open or minimised, so the live
runtime (standing IMAP `IDLE` watches, JMAP `EventSource` streams and poll timers) already delivers. On **mobile** (Android,
iOS/iPadOS) the OS suspends or kills the process shortly after it leaves the foreground, freezing
that runtime, so those clients schedule an OS background task that runs one **bounded sync pass**
through the shared core and notifies from the result.

This is also the **groundwork** for a future, opt-in, **paid push add-on**: the server-triggered
wake will call the exact same core entry point (see "Future: push" below), so nothing needs
re-architecting.

**Principle.** Background delivery is **best-effort and intermittent by design**: the OS may defer
or drop a run under battery/usage pressure, and that is acceptable. A notification deliberately
shows **content** (sender, subject, and how the message begins); this is distinct from the
*never-log-content* diagnostic-log rule ([`logging.md`](logging.md)); the user opts into
notifications and the OS hides all of it on the lock screen per their system setting.

## The port (shared) · `crates/mailcal-bindings/src/background_sync.rs` + `crates/mailcal-app/src/background_sync.rs`

The bounded mobile entry point every client drives from its OS background mechanism is:

```
MailcalApp::run_background_sync(budget_seconds: u32) -> BackgroundSyncOutcome
```

Desktop notification hosts use the same detection path without introducing a second network
schedule:

```
MailcalApp::collect_cached_new_mail() -> BackgroundSyncOutcome
```

They call it after the live IDLE/poll runtime publishes a mailbox change. It scans only the updated
cache and shares the same persisted marks, so delivery and notification cadence remain the user's
configured live-runtime cadence.

The live runtime's push is one loop for both protocols (`background/driver.rs`): connect, sync once,
sync on each change, and on any failure reconnect after a capped exponential backoff, never in a hot
loop. What it watches is the core's decision, the account's `PushScope`, which the runtime reads from
the same row the account's page draws ([`settings.md`](settings.md) row 13). Under `PerFolder`
(IMAP) it holds one `IDLE` watch per subscribed folder and syncs the folder it names. Under
`Account` (JMAP) it holds **one `EventSource` stream**, switched on by the account's push switch
alone, and syncs the whole account, folder list included, with the mailboxes shared through it
([`jmap.md`](jmap.md) rule 9). Under `None` it holds no watch and the account polls. A source of
push that is new to the product is a new scope, mapped in one function in the core, and no client
or runtime code asks which protocol an account speaks. Each connect asks the
account's credentials afresh, so an OAuth token that expired mid-stream is replaced on the
reconnect. The loop stops with the account's other tasks, when its settings change or it is removed.

It covers accounts used for mail only: an account used for its calendar or contacts alone has no
Inbox to watch and no mail to report ([`accounts.md`](accounts.md)).

It reports only mail received **after the core was built**. A desktop launch opens with a catch-up
sync, and everything that sync commits is on screen in the list before a host could raise anything,
so the catch-up advances the marks and announces nothing; opening the app after a weekend used to
announce the weekend. The floor is the **session** rather than the pass, which is why it cannot be
expressed as a mark, and it belongs to the core rather than to each host, so no desktop can
disagree about when its notifications start. `run_background_sync` has no such floor: a mobile
pass exists precisely to report mail that arrived while nobody was looking.

- **Bounded + awaited.** It runs one pass of the same `App::refresh_mail` the live runtime uses
  (honouring each account's push/poll settings, the sync-depth window, and offline gating), wrapped
  in a `budget_seconds` timeout (clamped to a sane band), then returns. The host blocks on it, then
  raises notifications and marks its OS task complete.
- **New-mail detection is a persisted per-account high-water-mark.** After the pass, the core scans
  each account's **Inbox** (resolved by role) for **inbound** messages (anything from the owner's
  own address excluded, told as the list's "Sent" badge tells it) received **strictly after** the
  stored mark, and returns them as `NewMailPreview`s (sender, sender name, subject, body snippet,
  received, stable message key).
  "Received" is the instant the list row is ordered by and shows ([`timestamps.md`](timestamps.md)),
  so a notification and its row can never disagree about when a message arrived. It is never the
  `Date` header: one years ahead would hold the mark there, and no later mail would be announced. A
  message the server gave no readable arrival for arrived when this device first stored it, so it
  is announced once, and mail after it is announced as usual. That instant is the device's clock's,
  so on a device whose clock runs ahead, mail arriving within that difference is not announced. The
  pass advances the mark to the newest inbound message it **saw**, reported or not, so nothing is
  ever reported twice and mail withheld by the session floor above is not announced by a later pass
  either.
  **A message dated more than a day ahead of the device's clock counts for nothing here**
  (`within_reach`): it is not announced and does not move the mark, whoever dated it. A server's
  clock can be ahead of the device's by minutes, never by years, but a migration tool can file mail
  with such an arrival, and one would silence the account until then. Where every message held is
  that far ahead, it is the device's clock that is behind, and the pass leaves the account alone.
  The mark moves back in one case (`moved_mark`): it lies after now and no inbound message that
  counts is that late. It returns to now, or to the newest such message if that is later, as every
  message until then would go unannounced. A mark ahead of now whose message counts stands: the
  server's clock is a little ahead. An account whose mail cannot be read keeps its mark.
  The mark is
  stored in the shared `preferences.toml` (`notify_marks`, RFC3339) through the one writer every
  setting goes through, and a pass waits for that write before it returns, because its process
  may end straight after.
- **Three things, in one order: who, what, and how it begins.** The sender is the notification's
  title; the subject and the **body snippet** follow it, in that order, in whatever text slots the
  platform gives. The snippet is the same one the list row shows, so a notification and its row
  cannot quote the message differently, and it is **empty until the body sync has run** (an IMAP
  account commits headers first). A client drops the line rather than drawing a blank one, which
  is the two-line notification every platform had before the snippet existed. A **summary** names
  no single message, so it quotes none.
- **One notification per message, keyed by the message key.** Each client raises **one notification
  per `NewMailPreview`**, identified by its **stable message key**, grouped per account (Android
  group + summary; macOS and iOS `threadIdentifier`). Keying by message, not by account, is a contract
  requirement: because the mark advances past reported mail, a per-account notification would be
  **replaced** by the next pass's, silently losing an earlier still-unseen message. No
  notification sets the app-icon badge: the icon carries the unified Inbox unread
  ([`app-badge.md`](app-badge.md)), which an iOS pass writes once it has run.
- **Clicking one opens the message it names.** The notification carries the
  `(account, message key)` pair the core keys mail on, because a click may also **start** the app,
  and then nothing the process remembers is left to look the message up in: macOS and iOS put it in
  `userInfo`, Android in the launch intent's extras, Windows in the toast's arguments, Linux in the
  portal's default-action target. A **summary** names no message and so opens the app alone. A
  click takes the app to **mail** before it opens anything, since the reading pane lives there and
  one arriving over the calendar would otherwise open the message behind it. The three-pane clients
  then resolve it against the list on screen first, so a message in view opens where it is without
  moving the mailbox off the folder the person left it on; only a message the list
  does not hold moves the mailbox to that message's account, and then for exactly **one** snapshot,
  after which the click is dropped rather than dragging the view back on every later snapshot. A
  click that **starts** the app reaches it before the core has opened, with no list to look in and
  no account to move to, so it waits, unspent, until the core is there.
  Android opens the named message straight away instead, because its reading screen replaces the
  list rather than sitting beside it, so there is no place in the list to keep; until the list has
  the row, the header takes the subject and the sender from the reading snapshot, which carries
  both.
- **A click on Linux is the application's own action.** The portal delivers an action named
  `app.<name>` by calling the application on its bus name (`ActivateAction`), and any other action
  only as a signal, which nothing receives once the app has quit. So the notification carries
  `app.open-message`, and the Flatpak ships a D-Bus service file that starts the app for that call
  (`--gapplication-service`). The desktop entry stays without `DBusActivatable`, so a launcher, a
  mail link and an "Open With" still arrive on the command line.
- **A click on a snap's notification reaches it only while it runs.** The portal knows a snap by
  its desktop-file id (`<snap>_<app>`), which is not a bus name, so the shell signals every action
  instead of calling the application, and snapd starts no application for a D-Bus call. The snap
  listens for the signal while it runs and treats it as the same two actions; a click after it has
  quit does nothing, and no client may claim otherwise.
- **A message's notification is named by its account and its key together.** A provider key is
  unique within its account and never across two, and a second notification under one name
  replaces the first: two IMAP accounts on the same server software hand out the same keys. The
  same holds for whatever a platform derives from it, such as Android's tap intent, whose extras
  take no part in telling two intents apart.
- **First run seeds, never floods.** An account with no mark yet is seeded to its newest existing
  Inbox message (or "now" over an empty inbox) and reports **nothing**: enabling the feature never
  notifies the whole existing inbox.
- **Reuse the live core; cold-build only when there is none.** While the process is still alive
  (Android backgrounded-but-not-killed; iOS suspended-but-resident) the foreground core already holds
  the store open, so the background task **reuses that instance** via a process-global handle
  (`MailcalApplication.interactiveCore`, and `LiveCore.shared`, which is weak) rather than opening a
  **second** engine store + runtime over the same SQLite file. Reuse also keeps the notify high-water-marks in one place, so no
  cross-core `preferences.toml` race. Only a genuinely cold process (the app was killed while
  backgrounded) builds a headless core with `MailcalApp::new_background_worker(...)`: it connects
  accounts and opens the store like `new_accounts`, but does **not** start the standing IDLE/poll
  runtime (one bounded pass, then quiesce). Either path is safe: `refresh_mail` drops the accounts
  read-guard before any network round-trip, and per-scope contention with a live poll is absorbed as
  a skipped (`Busy`) sync.
- **A cold core is handed the OS secure store, as a constructor parameter.** A background
  pass refreshes OAuth access tokens exactly like a foreground one, so the server can hand it a
  **rotated refresh token**, and this core is dropped when the pass ends. `new_background_worker`
  therefore takes the credential store as a **required argument**, not a setter, so it is installed
  before its first connect and forgetting it is a compile error. A rotation that is not stored leaves
  the stored token behind the server's. That is survivable on a provider that keeps the superseded
  token valid (Microsoft) or never rotates (Google), and **fatal** on one that treats a replay as
  theft: Fastmail answers `invalid_grant` and revokes the whole grant. See
  [`provider-oauth.md`](provider-oauth.md) rule 5.
- **A cold core and one opened while it runs share the stored accounts**, their sign-ins included, so
  neither presents a token the other has replaced or stores an older copy
  ([`credential-record.md`](credential-record.md), "Several cores in one process").

## Per-platform mechanism matrix

| Aspect | macOS | Windows | Linux | Android · WorkManager | iOS/iPadOS · BGTaskScheduler |
|---|---|---|---|---|---|
| Mechanism | The always-on **foreground live runtime** (IMAP `IDLE`, JMAP `EventSource` + poll) delivers while the app runs; a mailbox change triggers a cache-only new-mail scan | Same live runtime; a mailbox change triggers a cache-only new-mail scan | Same live runtime; a mailbox change triggers a cache-only new-mail scan | A `PeriodicWorkRequest` (`~15 min`, `CONNECTED`) running a `CoroutineWorker` | A `BGAppRefreshTask` (`UIBackgroundModes: fetch`, id `eu.allodia.mailcal.refresh`) driven by the SwiftUI `.backgroundTask(.appRefresh:)` handler |
| Core call | `collect_cached_new_mail` after the live runtime publishes `MailboxList` | `collect_cached_new_mail` after the live runtime publishes `MailboxList` | `collect_cached_new_mail` after the live runtime publishes `MailboxList` | `run_background_sync`: **reuses the live core** while the process is alive (`MailcalApplication.interactiveCore`), else a headless core built for the run | `run_background_sync`: **reuses the live core** while the app is resident (weak `LiveCore.shared`), else a headless core built for the run |
| Budget | n/a (no network pass) | n/a (no network pass) | n/a (no network pass) | `120 s` (worker), well under the ~10-min cap | `25 s`, under iOS's ~30 s grant |
| Skips when foregrounded | n/a (desktop live runtime) | n/a (desktop live runtime) | n/a (desktop live runtime) | Yes: defers to the live runtime (`MailcalApplication.isForeground`) | Naturally (iOS won't run it while active) |
| Notifications | ✅ `UNUserNotificationCenter`, one per message by account and key (`identifier`), grouped per account (`threadIdentifier`); a summary covers previews beyond the cap; a click **opens the message** | ✅ `AppNotificationManager` (Windows App SDK), one per message by stable key (`Tag`), grouped per account (`Group`); a summary covers previews beyond the cap; a click **opens the message** | ✅ desktop portal (`ashpd`), one per message by stable key; a summary covers previews beyond the cap; a click **opens the message**, in a snap only while the app runs | `NotificationCompat` "New mail" channel, one **per message** (grouped per account + summary), `POST_NOTIFICATIONS`; a tap **opens the message** | ✅ `UNUserNotificationCenter`, one **per message** by account and key (grouped per account via `threadIdentifier`), `requestAuthorization`; a summary covers previews beyond the cap; a tap **opens the message** |
| Content | sender · subject · snippet, as the notification's title, subtitle and body | sender · subject · snippet, as the toast's three text elements | sender · subject and snippet sharing the portal's one body, on one line | sender · subject collapsed, the snippet on the expanded `BigTextStyle` | sender · account subtitle · subject and snippet sharing the body |
| User toggle | Settings → Notifications, the core's | Settings → Notifications, the core's | Settings → Notifications, the core's | Settings → "New-mail notifications", the core's | Settings → "New-mail notifications", the core's |
| Keeping its schedule | n/a (the process is always running) | n/a (the process is always running) | n/a (the process is always running) | Settings → "Background mail delivery" → **Allow** (`BatteryOptimization.kt`, `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`); shown only while not exempt. Without it Doze/OEM sleeping defer the pass by **hours** | Nothing to ask for: `BGTaskScheduler`'s cadence is entirely iOS's call |
| Files | `MailcalModel.Notifications.swift`, `NewMailNotices.swift`, `MailNotifier.swift`, `Mailcal.NotificationOpen.swift`, `NotificationChoiceImport.swift` (live runtime: `crates/mailcal-bindings/src/background.rs`) | `MailboxModel.Notifications.cs`, `MailboxModel.NotificationOpen.cs`, `NewMailNotices.cs`, `NewMailNotifier.cs`, `NotificationOpenInbox.cs`, `NotificationsImport.cs` | `ui/host_tasks.rs`, `ui/notifications.rs`, `ui/notification_click.rs`, `ui/notification_open.rs`, `preferences.rs` | `MailcalApplication.kt`, `MailSyncWorker.kt`, `MailNotifier.kt`, `NotificationsChoiceImport.kt`, `BackgroundSupport.kt` | `BackgroundSync.swift`, `MailNotifier.swift`, `NewMailNotices.swift`, `Mailcal.NotificationOpen.swift`, `NotificationChoiceImport.swift` |

The **toggle is the core's** (`notifications_page().new_mail`, changed by
`PreferenceIntent::SetNewMailNotifications`). Off, a pass still runs and advances the marks and
returns no new mail, so turning notifications on again never floods with a backlog, and a client
posts what a pass returns without a check of its own. A choice a client stored itself before the
core held it is handed over once, as the core is built and before any pass: an off is sent as the
intent and the client's own key is removed.

### A failed pass reports success: never `retry`, never `failure` (Android)

`MailSyncWorker` returns **`Result.success()`** when a pass throws. That looks wrong and is not:

- **`Result.retry()`** hands the *periodic* work to WorkManager's exponential backoff (30s, 1m, 2m,
  4m … doubling to a **five-hour cap**), and `runAttemptCount` resets only on a pass that succeeds. By
  the sixth consecutive failure the backoff is already **longer than the 15-minute period it
  replaced**, and it stays there until something succeeds. A phone moving between 5G, Wi-Fi and no
  coverage fails passes often enough to get there, and delivery then decays to hours apart with **no
  error raised anywhere**, because backing off is exactly what `retry()` is meant to do. **The period
  is the retry**: the next tick is 15 minutes out, sooner than any backoff worth having.
- **`Result.failure()`** is worse: for periodic work it is **terminal** and cancels every future run,
  so background mail would stop for good.

The failure is logged (`[background-worker] failed: …`) and the next tick picks it up. Pinned by
`MailSyncRetryPolicyTest`. The same reasoning applies to any future platform whose scheduler backs off
per-task rather than per-tick.

## Forcing a pass on Android, and the trap

**`adb shell cmd jobscheduler run -f … <job-id>` does not reliably run the worker.** It forces
*JobScheduler* to dispatch the job, but WorkManager then applies its **own** period check and quietly
declines:

```
WM-WorkerWrapper: Delaying execution for MailSyncWorker because it is being executed before schedule.
WM-WorkerWrapper: Status … is ENQUEUED; not doing any work and rescheduling for later execution
```

Nothing is logged under our own tag, so it reads exactly like a worker that ran and did nothing. It
*appears* to work only when the job happens to be **overdue** already, which is why it works the
first time you try it and not the second. Watch `adb logcat -s WM-WorkerWrapper` to tell the two
apart. To actually drive a pass:

- **Debug build:** broadcast to `DebugSyncReceiver` (`app/src/debug`), which enqueues a
  `OneTimeWorkRequest` and therefore has no period to be "before".
- **Release build:** wait out the real period (the job's `TIME=+…` in `dumpsys jobscheduler` says how
  long), or observe a natural wake. The `[background-worker] conditions:` line reports the gap it was
  woken after, so the log alone shows whether the OS is honouring the period.

## Testing on a physical device

Background delivery **cannot be tested on a simulator**: `BGTaskScheduler` never runs there and
local-notification banners don't render. Use a real iPhone/iPad, driven by
[`scripts/dev/device.sh`](../scripts/dev/device.sh) (the `ios-device-bgsync`
skill). The one CLI-drivable trigger is the **`MAILCAL_RUN_BGSYNC=1`** DEBUG launch hook, which runs
one `handleBackgroundRefresh()` ~6 s after launch (an lldb `_simulateLaunchForTaskWithIdentifier` does
not work over the CoreDevice tunnel from the CLI, and the Darwin `notifyutil` trigger is simulator-only).

```
scripts/dev/device.sh doctor          # device + Developer Mode (manual, on-device) + signing team
scripts/dev/device.sh all             # build + install + launch; then add a real account in the app
scripts/dev/device.sh bgsync          # 1st pass → SEEDED (no notification, by design)
# …send a new email to the account…
scripts/dev/device.sh bgsync          # next pass → DETECTED → banner on the device
```

`bgsync` prints the per-account high-water **mark before/after**, the deterministic signal that a pass
ran and detected mail (`logs` / `marks` expose the on-device `mailcal.log` / `preferences.toml`). All
of this is **Debug-build only**: `MAILCAL_RUN_BGSYNC` and the foreground presenter are `#if DEBUG`.
This tooling is iOS-device-specific and complements the simulator/emulator `debug-app` harness.

## Future: push (opt-in, paid; designed, not built)

The paid add-on turns intermittent background sync into **real-time** delivery without changing this
port:

- A server watches the mailbox (server-side IMAP `IDLE` / JMAP push) and sends a **content-free**
  wake: APNs silent (`content-available: 1`) on iOS, an FCM data message on Android ("go sync").
  The device then connects to the **user's own** mail server and fetches: **mail content never
  touches Allodia's push server**, so the design stays sovereignty-preserving even in the paid tier.
- The push handler calls the **same `run_background_sync`** → identical path to the local schedulers
  built now.
- Not built here: the server, APNs (`aps-environment` entitlement + `registerForRemoteNotifications`
  + a real provisioning profile / app-group for a Notification-Service-Extension), FCM (dependency +
  token registration), billing/entitlement, and a `JurisdictionGate` review of routing the wake
  signal. The **local background sync stays free and always-on for everyone**; push is the opt-in
  upgrade. The free/paid boundary this sits inside is [`pledge.md`](pledge.md).

## Known gaps / follow-ups

- **Only Linux and Windows gate the notification itself.** All three desktops share the
  cache-only detection seam and each posts through its own host, but what a gate can watch differs.
  Linux's GNOME-runtime AT-SPI run posts on the shipped default first and only then turns the
  toggle off, so the silence it asserts afterwards is measured against a notification that provably
  crossed the portal. Asserted the other way round it was a gate that could not fail, and did not,
  for as long as the portal call hung ([`client-traps.md`](client-traps.md)). Windows's
  `NotificationClick` suite reads each notification it clicks from the shell's history, so a toast
  that never reached the shell fails it, but it does not assert the silence with the toggle off.
- **Nothing drives an Apple notification from a test.** What a pass *says* is pinned per platform
  (`NewMailNoticesTests` on the host, `NewMailNoticesIOSTests` on a simulator), and what a click
  opens either side of the banner (Enforcement, item 4), but neither platform's banner is reachable:
  `UNUserNotificationCenter` posts outside the app's accessibility tree, so XCUITest cannot see
  it, and the OS suppresses one raised while the app that posted it is frontmost. The `DEBUG`
  foreground presenter exists so a dev run can see it at all, which makes the banner a **hand**
  check on both, on the same footing as Windows's ([`debugging.md`](debugging.md)). Verified that
  way: a delivery into the watched Inbox raised one notification carrying the sender, the subject
  and the snippet, advanced the mark to it, and opened that message when clicked.
- **iOS app-group store is deferred.** `BGAppRefreshTask` runs in the main app process, so it needs
  no app group. A future push Notification-Service-Extension will need one. That, and the app-group
  store move it forces, land with the paid push add-on and real signing, since an app-group
  entitlement would break the current ad-hoc simulator signing.
- **Android notification *content* isn't localised.** The Settings copy (the toggle and Android's
  battery-exemption card) comes from the shared catalog on Android, iOS, and Linux
  (`settings_notifications_*` / `settings_battery_*`); Linux's portal content is catalog-backed too.
  The Android notification channel name and notification texts themselves ("N new messages",
  "+N more") are still hardcoded English: they render in a background context where the per-app
  locale needs separate handling.
- **Android delivery is subject to OEM battery policies** and iOS cadence is entirely OS-controlled,
  both accepted (best-effort by design). Measured on a real Samsung (S24 Ultra, One UI / Android 16,
  five days of the on-device log): while the phone is **awake** the pass lands on its 15-minute period
  to the second; once it is **idle in a pocket** Doze + One UI's app sleeping stretch that to **1–3
  hours**, and **~11 hours overnight**. The scheduling is not at fault and there is nothing to fix in
  the worker: Android is simply choosing not to wake an app it has not exempted. The **battery
  exemption prompt** (below) is the only lever the platform offers; a user who declines it keeps the
  best-effort cadence. **Do not diagnose this as a bug in `MailSyncScheduler`**: the OS job history
  (`adb shell dumpsys jobscheduler | grep -A25 MailSyncWorker`) and the app's own
  `[background-worker]` log lines settle it in minutes.
- **The exemption is a prompt, not a guarantee** (Android · `BatteryOptimization.kt`). Settings shows
  a **Background mail delivery** card *only while the app is not exempt*, explaining plainly that
  Android is postponing its checks, with one **Allow** button raising the system dialog
  (`ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`, with the `package:` URI; without it the system
  shows the list of *every* app instead of a prompt for this one). Once granted the card disappears;
  the user can revoke it in Settings at any time and the sync degrades, it never breaks.
  **Play Store:** this permission has a restricted acceptable-use list; keeping mail delivered in the
  background is the app's core function, which is the declared basis. If that ever fails review, the
  fallbacks are `ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS` (deep-links to the list, needs no
  permission, more friction) or a foreground service, which is what **Thunderbird** does, and why its
  jobs keep their network while ours are slept: its process sits at `procState=FGS`.
- **iOS has no equivalent lever.** `BGTaskScheduler`'s cadence is entirely at iOS's discretion and
  there is nothing to ask the user for, so the Android exemption has no iOS counterpart by design.

## Enforcement

When you change background delivery or new-mail notifications:

1. Update this document (the port, the per-platform matrix, and known gaps) **and** the capability
   matrix in [`capabilities.md`](capabilities.md) in the same change.
2. Keep the core contract identical across platforms: the same `run_background_sync` port, the
   high-water-mark dedupe + first-run seeding, the inbound-Inbox-only semantics, and the notification
   content policy.
3. A new platform ships background delivery meeting this bar **before** it ships to users; a
   shortfall is closed, never recorded ("Work leaves no known gaps" in
   [`AGENTS.md`](../AGENTS.md)).
4. Keep what a **click** does under a gate on every platform that can run one. The click itself is
   the shell's and no suite reaches it, so each gate delivers what the shell would:
   - **Linux**: `scripts/dev/test-linux-ui.sh` calls the notification's own `app.` action on the
     app's bus name, as GNOME Shell does, once with the app running and once with it quit, against
     a service file standing in for the Flatpak's. It asserts the reading pane opened the message.
   - **Android**: `NotificationOpenTest` takes the intent a tap would deliver from the posted
     notification and reads it back through the activity's own decoder.
   - **Apple**: `NotificationOpenTests` (MailcalKitTests) reads the `userInfo` the notifier posts
     back to the message it announced, and a summary's back to none, then drives the drain that
     opens it: a message on a row of its own and one inside a conversation open, one the list
     does not hold moves the mailbox to its account once and is then dropped, and one that
     arrives before the core has opened waits for it.
     `UNNotificationResponse` cannot be built outside the OS, so the click between the two halves
     is a hand check. The suite runs on the host and, through `test-ui.sh --with-kit`, on an iOS
     simulator in CI (`ios-simulator.yml`), because `swift test` never compiles the phone's branch.
     A pull request only compiles it, unless it is given the `ios-simulator` label.
   - **Windows**: `Mailcal.UiTests/Suites/NotificationClickTests.cs` reads the toast the app posted from the
     shell's notification history and calls the app's notification activator with its arguments,
     as the shell does on a click: over the calendar with the app running, over a composer, and
     with the app closed, so that COM starts it. It asserts the reading pane opened the message, and
     over a composer that what was written is in Drafts. It runs against the IMAP harness, which
     CI cannot serve, so it is run by hand before a change to this path is pushed.
   - **Windows**, the launch: a click that *starts* the app reads its activation before anything
     else, and the Windows App SDK fails the process fast if the notification platform is not
     registered first ([`client-traps.md`](client-traps.md)).
     `cargo xtask check-notification-registration` pins the ordering in the source, in CI, and
     `Mailcal.UiTests/Suites/NotificationLaunchTests.cs` runs the real binary through a
     notification activation.
     ⚠️ That suite has to **close the app first**, since a running instance has already registered
     the platform and a second process then reads its activation on a broken build as well as a
     fixed one, and it has to wait out the full **7 to 8 seconds** the failfast takes. It skips on a
     host whose system setting reads `Unsupported`, which includes the GitHub Windows runner, so
     outside CI it is run by hand with the `NotificationClick` suite.
