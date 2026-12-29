# Telling a person whether they are running the old one

Every client updates itself, and on no platform do we write the updater: a store, a package manager
or, in the Mac download, Sparkle owns that. What this contract covers is the part that is ours, which is **answering the
question the user actually has**. Not "please update me", which nobody should have to ask, but "am I
on the old one, and if so, when does that stop?"

It matters because the failure is silent by construction. An app that has quietly stopped updating
looks exactly like an app that is up to date, and the user finds out months later, from a bug that
was fixed in a release they never received.

## The rule

**Settings → About carries an Updates group**, under the version, saying two things:

1. **What keeps this copy current**, named as the thing the user would go to. Not a general claim
   that the app updates itself: the mechanism, because a user sent to the wrong one finds nothing
   there and concludes the app is broken.
2. **A way to ask now**, whose answer is one of exactly three: this is the latest version, an update
   is waiting, or the check did not get through.

Three rules bind every platform:

- **The mechanism is read from the platform, never from the brand or the build.** A client works out
  how it was installed by asking the OS, because the same build can arrive by more than one route
  and only the OS knows which.
- **A check that failed is never reported as up to date.** "Could not tell" and "you are current"
  are different answers, and collapsing them is the one mistake that turns a broken update channel
  into silence. A platform whose API has an "unknown" state maps it to the failure, not the success.
- **A client never claims to have installed anything it did not.** Where the platform downloads on
  its own schedule and applies at the next launch, the copy says that, because "updating now" that
  visibly does nothing is worse than an honest wait.

The check does not belong in the core: it is a different OS API per platform answering a question
only that OS can. The core supplies the running version through `AboutInfo`, and decides the notice
below.

## The notice

**A newer version that waits is said once, quietly**, as an ordinary notice
([`notices.md`](notices.md)). The client finds out how far the version has come and reports it
(`NoticeIntent::ReportUpdate`); the core decides what is said and offered.

| What the client knows (`WaitingUpdate`) | What is said | Offered |
|---|---|---|
| `Available`: found, not on the device | "Version 1.2 is available." | View update |
| `InstallsOnQuit`: on the device | "Version 1.2 is ready. It will be installed when you quit." | Restart now |
| `InstallsOnNextStart`: on the device, the system installs it as the app is opened again | "An update is ready. It will be installed the next time you start." | |
| `Installed`: on disk, this process is the older one | "A new version is installed. Close the app and open it again to use it." | |

- **It never interrupts**: no window, no focus taken, no system notification, no badge. It is
  Informational, so any fault is drawn first, and it can be closed. Closing it holds for that
  version at that stage, until the app closes; where the client reports no version (Windows, Linux)
  it holds for any, since the words would be the same.
- **It says no more than is known.** A client that cannot tell a version on the device from one that
  is merely published reports `Available` or nothing. One that cannot tell at all reports nothing,
  and its silence is never shown as "up to date".
- **Restart now is offered only while nothing is being written.** An open message or event would be
  closed with the app, and what was typed since the last save lost ([`drafts.md`](drafts.md)).
- **Only the platform's own updater installs.** A client whose updates belong to a package manager
  starts nothing, and offers no button.

| | Notice | From |
|---|:---:|---|
| **macOS**, our own download | ✅ | Sparkle |
| **Windows**, our own download | ✅ | a version App Installer has staged and not registered (`PackageDeploymentManager.IsPackageRegistrationPending`) |
| **Windows** and **macOS**, the stores | — | the store updates the app and says so itself |
| **iOS / iPadOS**, **Android** | — | the store updates the app and says so itself |
| **Linux**, Flatpak | ✅ | `/app/.updated`, which Flatpak writes into a version once it is replaced |
| **Linux**, `.deb` and AUR | ✅ | the installed metainfo naming a newer version than the one running |
| **Linux**, snap | — | snapd replaces the app only once it is closed, and its desktop integration says so |

On Linux a version that is not installed yet is not announced. Flatpak's portal would ask the remote
every half hour on the app's behalf, apt's lists are as old as their last refresh, and pacman does
not know what the AUR holds.

## Per platform

| | What updates it | Where a person asks | Ships |
|---|---|---|:---:|
| **Windows**, Microsoft Store | the Store | Settings → About → Updates, in place | ✅ |
| **Windows**, our own download | App Installer, from the `.appinstaller` ([`windows-channels.md`](windows-channels.md)) | Settings → About → Updates, in place | ✅ |
| **macOS**, Mac App Store | the App Store | Settings → About → Updates, which opens the App Store's updates page | ✅ |
| **macOS**, our own download | Sparkle, from our feed ([`macos-channels.md`](macos-channels.md)) | Settings → About → Updates and the app menu, in place | ✅ |
| **iOS / iPadOS** | the App Store | ⬜ | ⬜ |
| **Android**, Google Play | Play | ⬜ | ⬜ |
| **Linux**, Flatpak | the user's Flatpak remote, through their software centre | ⬜ | ⬜ |
| **Linux**, snap | snapd, which refreshes in the background and replaces a running app only once it is closed | ⬜ | ⬜ |
| **Linux**, `.deb` | apt, from the publisher's repository, which the package adds when it is installed, through the system's software updates | ⬜ | ⬜ |
| **Linux**, AUR (`-bin`) | the user's AUR helper, when the package moves to a new release; pacman alone never does | ⬜ | ⬜ |

Windows and macOS come first because they ship through two mechanisms each, and in their hosted
channels nobody else is watching. The rest are a store the user already knows how to open, which is
why they are a gap rather than a defect.

### Windows

`Package.Current.GetAppInstallerInfo()` is the discriminator, and it is the platform's own answer
rather than an inference: a package installed from an `.appinstaller` has one, and every other
packaged build has none. Reading the identity name instead would be a guess, wrong for a
hand-sideloaded build, which is exactly the build a support question comes from.

- **Hosted**: `Package.Current.CheckUpdateAvailabilityAsync()`. It asks; it does not download. The
  copy therefore says an update installs at the next start, because that is what happens. A link to
  the `.appinstaller` is offered alongside for anyone who wants it sooner, since the
  `ms-appinstaller:` protocol that used to make that one click is disabled on consumer machines.
- **Store**: `StoreContext.GetAppAndOptionalStorePackageUpdatesAsync()`, and an empty list is the
  "up to date" answer. `RequestDownloadAndInstallStorePackageUpdatesAsync` then does the work, with
  the Store's own progress and consent, so this is the one channel where the app can finish the job
  rather than point at it. Two constraints come with it: the call must be awaited on the UI thread
  with an owner window set on the `StoreContext`, or it fails as `ERROR_INVALID_WINDOW_HANDLE`; and
  it performs at most **one real check every 30 minutes**, and ten a day, returning the last known
  status past either. So the copy says what is true of a check rather than claiming a fresh one.

  ⚠️ **It is not interchangeable with the hosted check.** `Package.CheckUpdateAvailabilityAsync`
  asks App Installer about a URL the Store never gave us, and `StoreContext` asks the Store's
  licensing service about a product it has no record of for a hosted copy. Either one pointed at
  the other's channel answers "nothing is waiting", forever and without erring.
- **Unpackaged** (the dev loop): the group is absent. There is no package to replace, and a button
  that could only ever fail is worse than its absence.

`Required` folds into "available" and `Unknown` folds into "could not check"
(`AppIdentity.CheckForUpdateAsync`), and `UpdatesTests` pins the channel resolution, which
`Package.Current` makes untestable at its call site.

### macOS

Which channel a copy came from is read from the copy (`MacUpdateChannel`): one that carries an
updater is the download, one with an App Store receipt is the Store's, and one with neither was
built here and draws no group.

- **Store**: Apple gives an app no way to ask whether an update waits, so the group names the App
  Store and opens its updates page, where the answer is.
- **Download**: a button, a switch for checking automatically and one for downloading and
  installing automatically, held while the first is off. Both are on from the start. Sparkle's own
  windows answer the button, in the app's language: this is the latest version, an update with
  **Install**, or that the check failed. Each check's outcome is in the diagnostic log.

  What a daily check finds is downloaded in the background and installed when the app quits. Sparkle
  would open its window after a week, or at once where it needs an administrator's permission or
  automatic installing is off; the app takes each of these over and draws the notice instead
  (`SparkleUpdater`). While a version is ready the button is held, and the group says why.

## Known gaps

- **Only Windows and macOS ship it.** The remaining rows above are the work, not a decision that those platforms
  do not need it.
- **Nothing reports a channel that has gone quiet.** An installation whose `.appinstaller` URL stops
  resolving reports "could not check" when someone looks, and nothing when nobody does.
