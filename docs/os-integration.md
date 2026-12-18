# OS integration: cross-platform contract

**Scope.** The three doors the operating system knocks on: a **mail link** (`mailto:`), a
**share** ("send this file by email") and a **message file** (a saved `.eml` opened from the file
manager). Plus the question that decides whether the first door is ever used, becoming the OS's
**default mail app**.

**Principle.** What arrives is opaque and hostile, so the shared core decides what it means and a
client only carries it: `mailcal_composer::mailto` decodes a link and
`mailcal_composer::share` decodes a share, both pure and account-free, so a wrapper's whole job is
to convert what its OS handed it and open a composer with the answer. The header allowlist, the
filename and media-type normalisation, the cap, and the decision to offer to become the default
are all one implementation, not five.

**Nothing on any path ever sends.** A link and a share both pre-fill an **editable** composer
that the user must still send themselves; a message file only opens for reading.

## A share may not address a message

A `mailto:` link names recipients because that is what it is for, and RFC 6068 bounds what else it
may name. A share does not: an app that hands us a PDF gets to suggest a subject and some body
text, and nothing else. The one route from a share to `To`/`Cc`/`Bcc` is shared **text** that is
itself a mail link, which is then decoded by the same allowlist a tapped link goes through, so
there is no second, laxer parser to get wrong.

## ⚠️ Attachments never come from a URI

`mailto:?attach=` is not in RFC 6068, and it must never be honoured. A handler cannot tell a URI
that came from a local `xdg-email` from one that came from a web page, so honouring `attach` would
let a page attach any local file it can name and send it off the machine. There is no
configuration under which this becomes safe.

Files therefore reach the composer only through a channel that is **itself a user action**: a
share sheet, an "Open With", or an explicit `--attach` argument. Adding a fifth is a decision, not
a refactor.

Forwarding a message is not a fifth, and is worth stating so nobody reads it as one. The files
come from the mail the user is looking at, they are staged by the core rather than named by
anything outside the app, and the action that puts them in the composer is the user pressing
Forward ([`sending.md`](sending.md) → "What a forward carries"). No URI is involved at any point.

## What the core decides about a shared file

Both the composer's own file picker and a share resolve their metadata through
`mailcal_composer::{safe_file_name, safe_media_type}`, so a seeded attachment and a picked one are
indistinguishable by the time either is sent.

- **The name is the final path component**, never a path: a shared `../../etc/passwd` attaches as
  `passwd`, and both separators count, since a name shared from Windows reaches the core with its
  backslashes intact.
- **Control characters are dropped.** A CR or LF would end the `Content-Disposition` line and start
  a header of the sharing app's choosing.
- **Bidirectional formatting characters are dropped.** `holiday<U+202E>gpj.exe` renders as
  `holidayexe.jpg` in the recipient's list, which is the oldest attachment trick there is.
- **The name is capped at 200 bytes, through the stem**, so the extension survives: it is what
  decides which application opens the file.
- **A declared media type is used only when well formed**, parameters dropped. `*/*`, which is what
  Android hands a share target that accepts anything, is not a media type; it falls back to the
  extension, then to `application/octet-stream`.
- **At most `MAX_SHARED_ITEMS` (20) files**, duplicates by path collapsed.

**A refusal is reported, never silent.** Every item the core will not attach comes back in
`SharePrefill::rejected` with its reason, because a file the user watched go into a share sheet and
never saw again is one they will assume was attached. A client shows what it could not take.

## On Apple, a share arrives in a second process

A Share Extension is a process of its own, and it cannot open the composer: that needs the
accounts, the signatures and the send path, which belong to the one core with the one open store
([`reading-window.md`](reading-window.md)). So the extension does the one thing only it can do. It
copies the shared bytes into a **drop box**, leaves a note saying what arrived, and asks the system
to open the app; the app drains the box when that request arrives and every time it is activated,
hands the note to the core, and opens a composer with the answer.

Five consequences are worth knowing before they surprise someone:

- **The doorbell carries nothing.** The URL the extension opens is only a request to look in the
  box. The share is already there, the app reads nothing from the URL, and a page that guesses the
  scheme can therefore do no more than make the app look in its own box. It is also a scheme of
  its own rather than the app id's, which sign-in redirects use.
- **Both the doorbell and activation drain the box.** An app already in front is not activated
  again, so the doorbell is what reaches it; activation catches the share whose doorbell went
  unanswered. Taking a share removes it, so whichever looks second finds nothing.
- **One share is on screen at a time.** While a share's composer is open the box is left alone,
  and the next share opens once no composer is open, so it never replaces one the user opened in
  its place. Opening one over another would close the first, and a share nobody has written in
  closes without a draft, taking its files with it.
- **Opening the app is best effort.** A share whose doorbell went unanswered is still in the box,
  and is picked up the next time the user brings the app forward, rather than lost. Neither
  platform rings it through `NSExtensionContext.open`, which asks the sharing app to open the URL:
  Finder does not, and iOS honours it for a Today widget alone. macOS asks LaunchServices; iOS asks
  the extension's own `UIApplication`, which Apple does not document for an extension. So when iOS
  refuses, the extension says where the share is waiting (`share_ready_title`,
  `share_ready_body`) rather than closing as if it had gone somewhere.
- **Where the box is depends on what the build was signed with.** iOS and the Mac App Store build
  use an **App Group**, the only place a sandboxed app and a sandboxed extension can both write.
  Every other macOS build uses a **directory under the user's home**, reached by a sandbox
  exception scoped to that one directory: ⚠️ a sandboxed process cannot use an App Group a
  provisioning profile did not grant, a macOS build outside the Store has no profile, and neither
  CI nor a checkout without an Apple account can get one. The grant is deliberately not the engine
  store's directory: an extension should not be able to open the user's mail.

## Opening a message file

A saved message opened from the file manager (a double-click, Open With, a drop on the app's icon,
or Open in the app from Files on iPhone and iPad) opens **read-only in a reading window of its
own**, a sheet on iPhone and iPad and a screen over the app on Android ([`reading-window.md`](reading-window.md)).

- **An open is a file, a share is an attachment.** Opening a `.eml` reads it; sharing one attaches
  it to a new message. A platform that registers both keeps them apart: a file the OS hands over
  as *opened* goes to `open_message_file`, never to the share path.
- **The core decides whether it is a message**, never the extension or the declared type.
  `mailcal_app::message_file` reads at most **50 MiB** and hands the bytes to the engine's
  `read_message`, which takes them as a message only when they carry a `From` or `Date` header.
  Anything else is refused with its reason (too large, unreadable, not a message), which the client
  words and shows; **no window opens** for a refused file.
- **Opening writes nothing and fetches nothing.** It needs no account and never touches the store,
  a mailbox or a provider: nothing is imported, nothing is marked. The body takes every layer of
  [`rendering-security.md`](rendering-security.md), so remote images stay behind their opt-in.
- **One window per file**, keyed by its path (its `content:` URI on Android): opening the same file
  again brings its window forward. On Linux the compositor decides whether it comes forward
  (`xdg-activation`), so the app spends the launch's activation token on the message window, never
  the mailbox. GNOME raises a window already open only while the surface that launched it still
  exists: a double-click in Files brings it forward, and Open With, whose dialog closes first,
  brings only a new window.
  Closing the window frees the file's bytes with its body.
- **What the window offers** is [`reading-actions.md`](reading-actions.md)'s, "A message from a file".
- **A file that arrives before the core is open waits for it** ([`boot-sequence.md`](boot-sequence.md)),
  then opens. A cold launch from a double-click is the common case, not an edge.
- **No default-app offer for the type.** The app registers as a viewer at the lowest rank the
  platform has (`LSHandlerRank: Alternate` on Apple; on Windows, which has no rank, a file type
  association without `AllowSilentDefaultTakeOver`), so it is offered under Open With and never
  takes the type from the system's mail app by itself. Making it the default is the user's own
  step, in their file manager.

A message file is not a fifth way for a file to reach the composer: nothing in it is attached, and
the window has no reply or forward.

## A link or share reaching a running app

The app runs once (`docs/reading-window.md`), so a link or share that arrives while it is running
is handed to that process, and **its window comes to the front** with the composer open. A link
whose only visible effect is a composer behind other windows reads as a click that did nothing.
The launch that delivered it **exits**: a process left behind for every link clicked is a leak a
person never sees until the machine slows.

- **Linux:** the second launch forwards its command line over D-Bus (`HANDLES_COMMAND_LINE`).
  The running app presents its window while it answers that command line, which spends the
  activation token the launching app passed along. ⚠️ It never activates the application on the
  way: GLib hands a local activation this process's own platform data, which carries no token, and
  GNOME then only announces the window ("is ready"). A click on a new-mail notification is answered
  the same way ([`outside_request.rs`](../clients/linux/src/outside_request.rs)).
  The forwarding process exits once registration has said it is the remote one, with 0 whatever
  the running app answered: relm4's `run` discards the status `g_application_run` returns. A
  launch whose registration fails exits 1: the bus refused it (a snap's launch cannot call a
  running app outside the snap), so it has nowhere to deliver the link.
  `scripts/dev/test-linux-ui.sh` fails a forwarding launch that does not exit by itself, or exits
  non-zero, and [`failed_registration.rs`](../clients/linux/tests/failed_registration.rs) one the
  bus refused that does not exit.
- **Windows:** the redirected activation takes foreground rights itself (`MainWindow.MailLink.cs`),
  because a bare `Activate()` from the redirected-to instance is ignored.
- **macOS and iOS:** the system activates the app that opens the URL.
- **Android:** the activity is `singleTask`, so the intent brings the running task forward and
  arrives through `onNewIntent`.

### Checking the Linux raise by hand

No test can see whether the desktop raised a window: a token is valid only when minted from a
person's own click, and the headless compositor's focus policy is not GNOME's. Check each package
(native, Flatpak, snap) on GNOME on Wayland after a change to this path:

1. Make the app the default mail handler:
   `xdg-mime default <desktop id> x-scheme-handler/mailto`, where the desktop id is
   `<app id>.desktop` for the native build and the Flatpak and `<snap>_<app>.desktop` for a snap.
   ⚠️ Keep it pointed at the app, never at a browser: a browser whose own mail setting is "Use
   system default" then hands every link back to itself and opens windows without end. Check one
   package at a time, with its own entry as the handler: all three claim the same bus name, and a
   snap's launch cannot reach an instance outside the snap (AppArmor refuses the call).
2. Start the app, then bring a browser window in front of it.
3. Click a `mailto:` link to a `@test.local` address in the browser, a Flatpak one included. The
   mailbox window comes to the front with the composer open. A "… is ready" notice instead is the
   failure.

A launch from a terminal (`<command> mailto:…`) proves nothing here: a terminal passes no token,
so GNOME is right to only announce the window, and the diagnostic log says the launch came
"without permission to bring the window to the front". The same line after a click means the
browser or the portal passed no token. To see what the running app did with one, start it with
`WAYLAND_DEBUG=1`: answering a link must send `xdg_activation_v1.activate` with the token the
launch carried, never one it has just asked for (`get_activation_token` with `set_serial(0, …)`).

## Offering to become the default mail app

The core owns *whether to ask*; each platform owns only its own call. `should_offer_default_mail_app`
answers **no** when:

- there is no account yet (a first launch cannot send mail, so the offer asks for a commitment to
  something the person has not seen working);
- the app is already the default;
- the offer has already been put, whatever came of it. **Once.** A prompt closed without an answer
  counts as answered: an unanswered question is not permission to ask again. "Once" is a promise
  only a store can keep, so a core with **no preferences file** never puts the offer at all: the
  showcase dataset and the demo run on an in-memory one, and there the offer came back on every
  launch, over the mailbox, which is both the screen a store capture photographs and the one a UI
  suite has to get past to reach Settings.

Where the host cannot tell whether it is already the default it reports `None`, which is treated as
"not default": offering where we need not is recoverable, staying silent where we are not is the
state this feature exists to change.

The support level is a property of the **build**, not the platform: the same macOS source may set
the handler when signed for Developer ID and may not when sandboxed for the Mac App Store. So a
host reports `SetDirectly` / `OpenSettings` / `Unsupported`, and a build that can do nothing never
shows the offer, because a prompt that cannot lead anywhere is worse than silence.

The permanent way back is **Settings → General → Default mail app** ([`settings.md`](settings.md)),
present on the same condition: only where the build can act.

## Per-platform

Registration, and what each platform can do about the default. The security gates these surfaces
must meet are Gate 12 and Gate 15 in [`composer-security.md`](composer-security.md).

| Platform | `mailto:` registration | Share ingress | Message file (`.eml`) | Can it ask to be the default? |
|---|---|---|---|---|
| **macOS** | ✅ `CFBundleURLTypes` + `LSHandlerRank: Alternate` | ✅ Share Extension (`com.apple.share-services`), any file plus text and a web link | ✅ `CFBundleDocumentTypes` (`com.apple.mail.email`, `Viewer`, `LSHandlerRank: Alternate`), a reading window per file | **Developer ID only.** `NSWorkspace.setDefaultApplication(at:toOpenURLsWithScheme:)`, which shows a system consent alert. The **App Store build cannot**: the sandbox refuses it, and there is no replacement for `LSSetDefaultHandlerForURLScheme`. |
| **iOS / iPadOS** | 🚧 `CFBundleURLTypes` declared, and inert until the entitlement lands | ✅ Share Extension, the same one | ✅ the same `CFBundleDocumentTypes`, opened in place (`LSSupportsOpeningDocumentsInPlace`), a sheet per file | **Only with Apple's grant.** The `com.apple.developer.mail-client` entitlement is requested by email and excludes the browser entitlement. There is no prompt API; the app deep-links to Settings → Apps → Default Apps. |
| **Windows** | ✅ MSIX `windows.protocol` `mailto` | ✅ `windows.shareTarget` (any file type, plus Text and WebLink) | ✅ `windows.fileTypeAssociation` (`.eml`, `message/rfc822`) in the one manifest both channels share, arriving as a file activation, never the share target; a reading window per file. The first open after install shows Windows' own chooser with the app under Suggested apps and the current default still selected; nothing changes unless the user picks Always | **Deep link only**, by design since Windows 10: open `ms-settings:defaultapps?registeredAUMID=…`, the parameter for a packaged app. (`registeredApp` / `registeredAppUser` name an installer's own `RegisteredApplications` key, which this app does not write.) An AUMID is absent in an unpackaged build, and the plain page opens instead. |
| **Android** | ✅ `ACTION_VIEW` + `ACTION_SENDTO` on scheme `mailto` | ✅ `ACTION_SEND` / `ACTION_SEND_MULTIPLE` on `*/*` | ✅ `ACTION_VIEW` on `content:` `message/rfc822`, copied into the app's cache and deleted once read; a screen per file. Only that type matches: a `content:` URI carries no file name, so a file manager that types a `.eml` otherwise does not offer the app | **No, and nothing to add.** There is no `ROLE_EMAIL` in `RoleManager`; the chooser is the mechanism, and it already works. |
| **Linux** | ✅ desktop `MimeType=x-scheme-handler/mailto` | ✅ curated `MimeType=` ("Open With") + a local `--attach`, both through `Exec=mailcal %U` | ✅ `message/rfc822` in `MimeType=`: an argument the desktop types as a message goes to `open_message_file`, any other file is shared, and `--attach` always attaches; a reading window per file | **No, and it cannot even tell.** No default-apps portal was ever shipped, and inside a Flatpak `GAppInfo` has no host application database to ask, which is why [`cargo xtask check-desktop-handoff`](../xtask/src/desktop_handoff.rs) already bans those calls. The desktop entry declares the handler; the user chooses it in their desktop's settings. |

## Known gaps

- **Only Apple names what it could not take.** The refusal rule above binds every client, and
  Windows, Android and Linux each count refusals into the log and stop there, so a file the core
  would not attach leaves that user's share sheet and is never mentioned again. The Apple clients
  open the composer showing the names.
- **A macOS share extension is off until the user turns it on.** Nothing in a build can change
  that: macOS ships every third-party sharing extension disabled, and it is enabled in
  System Settings ▸ General ▸ Login Items & Extensions ▸ Sharing. So the app appearing in the
  share sheet is a step the *user* takes, and no copy may promise it happens on install.
- **The Mac App Store build's App Groups are a portal registration, not a build setting.** The
  Store archive is the one macOS build that can carry the group, and its provisioning profile has
  to grant it to the **extension's** App ID as well as to the app's. `package.sh` checks only the
  app's, so a profile missing the extension's half signs cleanly and hands the user a share that
  goes nowhere.
- **A `MimeType=` entry is a claim to *open* that type, and Linux has no way to say otherwise.**
  There is no key for "I will attach this but not display it", so appearing in "Open With" for a
  PDF also makes this app selectable as a PDF handler. The list is therefore kept to what a person
  plausibly emails, a test pins it exactly, and widening it is a decision about what a user picking
  us for that type should expect, not a formality.
- **iOS/iPadOS offers nothing yet, and cannot until Apple grants the entitlement.** It reports
  `Unsupported`, so no offer is put and no Settings row is drawn: sending someone to Default Apps
  to pick an app that is not in the list is worse than staying quiet. macOS and Windows both ship
  the offer and the row.
- **The Mac App Store build reports `Unsupported` at runtime**, from the sandbox container
  variable, so one binary's worth of source behaves correctly in both signings. That is the only
  place this repo decides something from the *signing* rather than the platform, and it is why
  `DefaultMailApp.support` is a computed property rather than a constant.
- **⚠️ On iOS, declaring the `mailto` scheme buys nothing on its own.** Unlike every other
  platform here, iOS does not offer a chooser for a mail link: it routes `mailto:` to the app set as
  the **default** mail app and to nothing else. Being set as that needs
  `com.apple.developer.mail-client`, which Apple grants only by request to
  `default-app-requests@apple.com`, after checking the app can genuinely send *and* receive mail;
  it is also mutually exclusive with the browser entitlement. So the declaration is a prerequisite,
  not the feature, and `onOpenURL` never fires for a mail link on iOS until the entitlement is in
  the provisioning profile. It is kept in place so that entitlement is the only thing left to add.
  **Nothing in a PR closes this**, and no copy may claim mail links work on iPhone or iPad until it
  is granted and checked on a device.
- **Linux has no share portal to use.** "Open With" plus a local `--attach` is the closest
  equivalent a desktop offers, and it is reached by the user naming this app, so it satisfies the
  user-action rule above. A file manager's "Send to → Email" reaches us only where it is configured
  to call the default handler.
- **The Mac App Store build can never set the default itself.** The offer must be *absent* there,
  not failing: the sandbox returns an error, and an offer that cannot work is worse than none.

## Enforcement

When you add or change an OS entry point:

1. **Never widen what a URI may carry.** The allowlist is
   `mailcal_composer::parse_mailto`'s, and `attach` is not on it. A client that pulls a field out
   of a URI itself has already left this contract.
2. **Stage bytes, then hand over a path.** A host holding an OS handle (an Android `content://`
   URI, a Windows `StorageFile`, an `NSItemProvider`) copies it into its own private storage first.
   The core reads bytes at submit; they never cross FFI.
3. **Resolve names and types through the core**, never with the platform's own helper: one
   normalisation, or five that disagree about the same file.
4. **Ask the core whether to offer**, and record what came of it. A client that keeps its own
   "have we asked?" flag has just made a second answer that can disagree with Settings.
5. **A message file the OS hands over as opened goes to `open_message_file`**, never to the share
   path, and the client draws the core's refusal rather than testing the bytes itself.
6. Update this doc's rule **and** its matrix, [`capabilities.md`](capabilities.md) if a
   capability's reach shifted, and write a changelog fragment if a user could notice.
