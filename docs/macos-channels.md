# macOS: the App Store, and our own download

The Mac app ships twice: through the Mac App Store, and as a `.dmg` we host for people who want it
without an Apple account. Both are the same app, for Apple silicon and Intel in one file, and
[`capabilities.md`](capabilities.md) has one macOS column. Two things differ, because Apple's rules
bind only the build Apple distributes: what updates the app, and who sells the subscription.

| | Mac App Store | Our download |
|---|---|---|
| Built by | `package.sh --app-store` | `package.sh --developer-id` |
| Signed with | Apple Distribution, then by Apple | Developer ID, notarised |
| Sandboxed | yes | no |
| Updated by | the App Store | Sparkle, from our feed |
| Sells through | the App Store | Allodia's own checkout ([`purchasing.md`](../allodia_license/purchasing.md)) |
| Data | the app's container | `~/.local/share/<data dir>` |

## Rules

1. **Sparkle is in the download and nowhere else.** Apple refuses an app that can install code of
   its own. [`project.direct.yml`](../clients/apple/project.direct.yml) holds the dependency, the
   sources that use it (`clients/apple/Direct/`) and its settings, and `project.yml` includes that
   file only when `package.sh` builds the download, so a Store project does not mention Sparkle.
   `package.sh` fails a Store build that holds any trace of it, and a download that lacks it.
2. **A build asks what it was given, never which channel it is.** The app hands its session an
   updater or none (`MacDownloadUpdater`); the Updates group, the menu command and the shop all
   follow from that. No other code may differ by channel.
3. **Both hold both architectures.** `package.sh` fails when any executable in the app lacks one. A
   build on a developer's machine holds that machine's alone.
4. **The feed's address and the public key are permanent.** Every installed copy carries both, and
   one whose feed is gone stops updating without telling anyone. They are brand values
   ([`branding.md`](branding.md)), and `package.sh` refuses to build the download without them.
5. **Every update, and the feed itself, is signed** with an EdDSA key that is on no server and in no
   repository, and is checked before an archive is opened. Whoever controls the download server
   cannot ship an update. [`appcast.sh`](../clients/apple/Scripts/appcast.sh) makes the feed and
   refuses a key that is not the one the build carries.
   **A lost key delays updates and does not end them**: an installed copy refuses the new key's feed
   for 20 days, then takes an update from it if that is a notarised, stapled `.dmg` signed with the
   same Developer ID. So the image itself is stapled, and the key and the certificate are never
   replaced together.
6. **Files are published before the feed that names them**, and a published version is never
   replaced.
7. **It checks once a day from the start, and installs what it finds when the app quits.** The
   version is downloaded in the background, and a notice says it is ready and offers to restart
   ([`updates.md`](updates.md)). A switch in Settings → About turns the check off, and another the
   downloading and installing; a version found then waits for the person. So does one Sparkle
   cannot install by itself, because the app's folder needs an administrator. The request carries
   the app's name and version and no identifier; Sparkle's system profile stays off.
8. **It updates only once it has been moved out of the download.** Until Finder moves it, macOS runs
   a downloaded app from a read-only place, where Sparkle cannot replace it: the daily check fails
   in the log alone, and a check by hand says why. So the `.dmg` shows the Applications folder
   beside the app.

## Moving between the two

They share a bundle id, so installing one over the other replaces it. The data does not move: the
Store's is in its container, and the download does not read it. Somebody who changes channel adds
their accounts again and their mail syncs anew, so a page that offers the download says so.

## Sovereignty scope

The update check goes only to the publisher's own feed, which for Allodia is a server in the EU that
records no address. It decides nothing by jurisdiction, so it has no `JurisdictionGate` call: a
carve-out. **It ends** if the feed or the files it names move to a host that is not the publisher's.
