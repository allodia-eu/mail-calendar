---
name: ios-device-bgsync
description: Test background sync and new-mail notifications on a PHYSICAL iPhone or iPad (scripts/dev/device.sh); a simulator runs no BGTaskScheduler and shows no banner. Use for background delivery, local notifications, anything needing a real iOS device.
---

# ios-device-bgsync: background sync and notifications on a real iOS device

```
scripts/dev/device.sh <doctor|build|install|run|logs|marks|bgsync|all>
```

It derives the signing team, checks Developer Mode, terminates before launching (so a fresh
`onAppear` fires the launch hook), and pulls the on-device log and `preferences.toml` to show the
mark moved. Contract: [`docs/background-sync.md`](../../../docs/background-sync.md), "Testing on a
physical device". Everything here is **Debug-build only** (`MAILCAL_RUN_BGSYNC` and the foreground
presenter are `#if DEBUG`).

## 0. Preconditions: `scripts/dev/device.sh doctor`

- **Device connected and paired** (USB or the same Wi-Fi). With several attached, set
  `MAILCAL_DEVICE=<udid>`.
- **Developer Mode on**, on the device: *Settings → Privacy & Security → Developer Mode → On*,
  restart, confirm. No CLI can set it, and install fails without it.
- **Device unlocked** to launch: a locked device refuses the launch.
- **Signing**: an *Apple Development* identity in the keychain, and the device added to the team's
  devices (once in Xcode, or by the first device build). The team is `DEVELOPMENT_TEAM`, else the
  one in `clients/apple/signing.local.xcconfig`, else the OU of the keychain's Apple Development
  certificates when they all belong to one team; certificates of several teams with neither set is
  refused, naming them.

## 1. Build, install, launch

```
scripts/dev/device.sh all        # build + install + fresh launch
scripts/dev/device.sh build      # --core also rebuilds the Rust XCFramework
scripts/dev/device.sh install
scripts/dev/device.sh run        # terminate, then a FRESH launch
```

`clients/apple/Scripts/build-and-run.sh --iphone` also builds, installs and launches on a connected
device (rebuilding the core every time); use it to run the app, and `device.sh` for this loop.

A fresh install has **no account**. ⚠️ This is a real account: only the user can enter its
credentials in the app (they live in the device Keychain), and the mail is theirs. Accept the
notification prompt that appears **after the first account connects**; without it there are no
banners. Confirm the sync: `device.sh logs --grep 'refresh_mail: syncing'` shows `1 account(s)`.

## 2. The test loop

`bgsync` launches with `MAILCAL_RUN_BGSYNC=1`, which runs one bounded background pass: the only
trigger the CLI can reach (`BGTaskScheduler` cannot be simulated over the CoreDevice tunnel, and
`notifyutil` works only on a simulator). It prints each account's high-water **mark before and
after**:

```
scripts/dev/device.sh bgsync      # first time → RESULT: SEEDED  (no notification, by design)
# ...send a new email to the account, from anywhere...
scripts/dev/device.sh bgsync      # next time  → RESULT: DETECTED → banner on the device
```

- **SEEDED**: an account's first pass sets the mark to its newest message and reports nothing, so
  enabling the feature never floods the inbox. No banner is expected.
- **DETECTED**: a mark moved, or the messages kept beside it did: new inbound Inbox mail was found
  and `notifyNewMail` fired. Look at the device: the DEBUG foreground presenter shows the banner
  even in the foreground. ⚠️ The first pass over a store whose file has no `[notify_seen]` yet
  writes that list, so it reads as DETECTED without new mail: run it once more.
- **No mark change**: no new mail, or the pass did not run. A new `session start` line per run in
  `device.sh logs --grep 'session start|refresh_mail'` confirms the fresh launch, and so the trigger.

`bgsync` with the app in the foreground exercises the **live-core reuse** path (no second store
opened); the cold worker shares the same core path.

## 3. Observe

```
scripts/dev/device.sh logs [--grep RE]   # pull and print the on-device mailcal.log
scripts/dev/device.sh marks              # print the high-water marks and the messages beside them
```

A physical device has no CLI screenshot: look at it for the banner. The log and the marks are the
machine-checkable signal. For simulator, emulator and macOS UI work, use the **debug-app** skill.
