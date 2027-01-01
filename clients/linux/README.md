# Linux client

This is the GTK4/libadwaita three-pane mail client for Allodia Mail & Calendar. It links
`mailcal-bindings` directly, keeps mailbox and reading state in the shared Rust core, and uses
Relm4 to marshal observer notifications onto the GLib main loop and render snapshots. The message list is a
virtualised `GtkListView` over one flat model of rows, so a folder of thousands of conversations
costs what a window of them costs: GTK builds widgets for the rows in view and recycles them as the
list scrolls, and a sync or a page of older rows is a splice into the model, never a rebuild. A
conversation is a header row that opens in place into one row per message on the thread and reads
its latest in the pane; unread mail is bold, per row, in the list's own stylesheet. The three
app-specific glyphs there; a conversation, read and unread mail; are **ours**, drawn by
[`icons/generate-symbolics.py`](icons/generate-symbolics.py) and compiled from [`icons/`](icons)
into a GResource by [`build.rs`](build.rs), then registered on the icon theme, so they say the same
thing on every distribution; a theme can only replace a name it ships, and none ships `mailcal-*`.
Chrome that is universal, such as the attachment paperclip and flagged star, stays themed. WebKitGTK
hosts the locked-down reading document and a separate, fresh instance of the shared rich editor.
Every row's menu, a conversation's and a message's inside one included, is the one the core
answers ([`docs/row-actions.md`](../../docs/row-actions.md)): open, reply, read state, flag, report,
the moves and a confirmed permanent delete, a conversation's move leaving its Sent copies and
drafts where they are. A message opens in a window of its own on a double-click or from that menu
([`docs/reading-window.md`](../../docs/reading-window.md)); a reply raised in such a window opens
in a composer window beside it, and closing the mailbox sweeps both. A draft opens into a composer
wherever it is listed. The reading toolbar archives or moves to Trash and advances to the next
visible message. A message that could not be sent waits in the
**Outbox**, one pane row above the accounts and on screen only while something is in it, whose rows
offer send-now, edit and cancel on the ones still waiting
([`docs/sending.md`](../../docs/sending.md)).
The calendar adds an agenda, a composed 6×7 month, and a drawn Cairo time grid whose semantic
AT-SPI event buttons use the same unit-free core geometry as its painted blocks. Its header exposes
day, 3-day, work-week, week, month, and agenda modes plus `< Today >` navigation. Event detail,
create, edit, and delete dispatch the shared provider-neutral intents.

It packages as a Flatpak (see "Package as a Flatpak" below) and has showcase mode, so the
store/marketing captures are produced the same way as every other client's.

It ships as a Flatpak ([download](../../README.md#getting-it)). It has email-first setup and autodetection, Google Desktop
OAuth, and standards-discovered JMAP OAuth (RFC 9728 → 8414 → 7591 → PKCE) through the system
browser and bounded `127.0.0.1` loopback callbacks. JMAP sign-in appears only after the core's
pre-flight confirms the server advertises dynamic registration; a failure restores the detected
password/API-token form. Microsoft permission gaps and expired OAuth sign-ins reconnect in place;
an abandoned browser attempt can be superseded immediately. An `oo7` Secret Service store has no
plaintext fallback and persists, replaces and removes account credentials plus refresh-token
rotation. It carries the shared Settings taxonomy; every
category ([`docs/settings.md`](../../docs/settings.md)): Diagnostics, first-run analytics
consent, and local new-mail notifications from the live sync runtime. Calendar management,
default-calendar selection, periodic refresh, device-zone recovery, and packaged-runtime performance
qualification are wired and semantically driven. What remains is the four rows still marked ⬜ for
Linux in [`docs/capabilities.md`](../../docs/capabilities.md): configurable swipe actions, and the
calendar's pinch-to-zoom, continuous day strip and wheel scrolling of the grid. Normal/release startup loads stored accounts
from the system keyring and opens required setup when none exist; deterministic data remains
available through debug-only demo and local Stalwart fixtures.

The app sets glibc's trim and mmap thresholds to 128 KiB first thing in `main`
(`give_freed_memory_back` in `mailcal-bindings`), so memory freed while mail downloads goes back to
the system. It does so in code because a sandboxed launch drops glibc's `MALLOC_*` environment
variables.

## Prerequisites

The supported development baseline is Ubuntu 26.04 LTS. Install the complete native build and
debugging bundle once:

```sh
sudo apt update
sudo apt install --yes \
  git curl ca-certificates build-essential pkg-config \
  libgtk-4-dev libadwaita-1-dev libwebkitgtk-6.0-dev \
  sway grim wtype wayland-utils imagemagick poppler-utils \
  at-spi2-core accerciser python3-pyatspi
```

Arch Linux builds and runs the gate too. Its packages carry their upstream names, and it also
packages `bun` and `reuse`, which the workspace gate needs on every host:

```sh
sudo pacman -S --needed \
  git curl ca-certificates base-devel pkgconf \
  gtk4 libadwaita webkitgtk-6.0 \
  sway grim wtype wayland-utils imagemagick poppler \
  at-spi2-core accerciser python-atspi \
  bun reuse
```

Arch is a rolling release, so its GTK runs ahead of the runtime below rather than beside it.

Then install the GNOME runtime the Flatpak ships on, once; a ~2 GB download, deliberately not
performed by any script:

```sh
sudo apt install --yes flatpak flatpak-builder    # Arch: sudo pacman -S --needed flatpak flatpak-builder
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.gnome.Platform//50 org.gnome.Sdk//50
```

**That runtime: not the `-dev` packages above: is what the client is verified against.** The
baseline tracks the same GNOME generation the Flatpak links (26.04 ships GNOME 50), so the two are
close; they are still two separate builds of GTK on two schedules, and only the runtime is pinned.
`clients/linux/build-and-run.sh` and `scripts/dev/test-linux-ui.sh` use it by default;
`build-and-run.sh --host` is the faster inner loop against the distribution's GTK, for work that has
nothing to do with the toolkit. The `-dev` packages are what `--host` needs; the driving tools below
run outside the sandbox either way.

The **compile-time floor is the crate feature gates** (GTK 4.22 / libadwaita 1.9 / WebKitGTK 2.52
in [`Cargo.toml`](Cargo.toml)): it is what the code may call. It matches the baseline and the
runtime, so a host build and the Flatpak see the same API; `build-and-run.sh --host` checks it
before building.

| Packages | Purpose |
|---|---|
| `git`, `curl`, `ca-certificates` | Clone with submodules and install/update Rust through `rustup` |
| `build-essential`, `pkg-config` | Native linker/build tools and GTK library discovery |
| `libgtk-4-dev`, `libadwaita-1-dev` | GTK 4.22+/libadwaita 1.9+ client build |
| `libwebkitgtk-6.0-dev` | WebKitGTK 2.52+: locked reading/composer content islands and native network content filters |
| `sway`, `grim` | The private headless compositor every capture and the UI acceptance suite run on, and the tool that photographs it |
| `wtype` | A real keystroke on that compositor, for what AT-SPI cannot reach (Escape, Tab, a shortcut) |
| `wayland-utils` | `wayland-info`, which answers whether a compositor offers a capture protocol at all |
| `imagemagick` | Image inspection, and the brand icon generation the packaging scripts do |
| `poppler-utils` | `pdftotext`, which reads back the page the UI acceptance suite prints |
| `at-spi2-core`, `accerciser`, `python3-pyatspi` | Inspect and script GTK's accessibility tree |

`dbus-run-session` comes from `dbus-daemon`, which is already installed on any desktop; the
acceptance suite needs no `dbus-x11`.

Pointer input needs no package either: it is
[`crates/mailcal-vpointer`](../../crates/mailcal-vpointer), built on demand by `cargo`. `wlrctl` is
packaged and looks like the tool for it; it is not, for the reason under "Capture and control the
window".

Install Docker Engine or Docker Desktop separately for the Stalwart harness, and install Rust with
`rustup`; the repository's `rust-toolchain.toml` then selects the exact compiler. The Linux build
script checks the native packages while compiling; GTK, libadwaita, and WebKitGTK are linked into
the binary. A production account also needs the desktop's normal Secret Service provider
(such as GNOME Keyring); notifications use the desktop portal, including inside the Flatpak.

## Run against the local harness

```sh
scripts/dev/harness.sh up
scripts/dev/boot.sh linux                    # JMAP fixture
scripts/dev/boot.sh linux --account stalwart-imap
scripts/dev/boot.sh linux --account demo     # in-memory sample mailbox
```

To open the calendar directly in a debug build, choose one of `day`, `three-day`, `work-week`,
`week`, `month`, or `agenda`:

```sh
MAILCAL_CALENDAR=1 MAILCAL_CALENDAR_VIEW=agenda scripts/dev/boot.sh linux
```

These launch hooks are compiled out of release builds. The calendar always treats
`is_materialized: false` as a loading period, never as an empty one.

The harness stores are isolated under `$XDG_DATA_HOME/mailcal/dev` and `dev-imap` (falling back to
`~/.local/share`). `MAILCAL_DEV_ACCOUNT` and the harness TLS override are compiled out of release
builds. `--account personal` uses the production Secret Service-backed account store and opens the
first-run consent and setup flow when it is empty.

## Read diagnostics

```sh
scripts/dev/logs.sh linux
scripts/dev/logs.sh linux --dump
```

The log is `$XDG_DATA_HOME/mailcal/mailcal.log` (standard fallback: `~/.local/share`) with three
1 MB backups. The sink meets the rotation, best-effort, thread-safety, and privacy contract;
Settings → Diagnostics provides the current-log viewer, privacy-confirmed export, total size,
copyable path, and persisted DEBUG opt-in.

## Capture and control the window

**Run the client headless whenever you mean to photograph or drive it.** That puts it on a private
compositor of our own rather than on the desktop, which is the only way to capture the window
rather than the whole screen:

```sh
MAILCAL_DEV_ACCOUNT=demo clients/linux/build-and-run.sh --headless
scripts/dev/screenshot.sh linux /tmp/mailcal-linux.png   # the window, popovers and all
scripts/dev/control.sh linux ui-dump
scripts/dev/control.sh linux find "Reply"
scripts/dev/control.sh linux activate "Reply"
scripts/dev/control.sh linux set-text "Title" "Team planning"
scripts/dev/control.sh linux key ctrl+k                  # a real keystroke, or a chord
kill -KILL <pid>                                         # the compositor; the READY line names it
```

`screenshot.sh` and `control.sh` find that session by themselves; nothing has to be passed between
them. Each checkout has its own, so two worktrees can each keep one up and neither drives the
other's app; the acceptance suite, the showcase and the widget tests start sessions nobody else can
find, so none of them replaces yours. The client exits with its compositor, so killing the
compositor stops both, and `pkill -f mailcal-linux` is never the way: it matches every checkout's
client, a running acceptance suite's included. [`scripts/dev/linux_session.sh`](../../scripts/dev/linux_session.sh) owns the mechanics.

**Why not simply photograph the desktop.** GNOME offers a Wayland client no way to read pixels and
no way to locate a window, and both are settled facts rather than versions to wait out:

| What you might reach for | On a GNOME 50 session |
|---|---|
| `grim`, and every `wlr-screencopy` tool | Refused. `wayland-info` lists no capture protocol at all, neither `zwlr_screencopy_manager_v1` nor `ext_image_copy_capture_v1`. GNOME exposes capture over D-Bus instead, so no newer grim reaches it. |
| `org.gnome.Shell.Screenshot`, `.ScreenshotWindow` | `AccessDenied`. `gnome-screenshot` is a caller of the first, and its fallback is an X11 session GNOME 50 no longer has. |
| `org.gnome.Shell.Introspect.GetWindows` | `AccessDenied`, so nothing can say where a window is or which one is on top. |
| The `Screenshot` portal | Works, silently after a one-time grant, and hands back **the whole screen**. This is what `screenshot.sh linux` falls back to when no headless session is running, and it says so when it does. |
| The `ScreenCast` portal | Can cast one window, but only behind a picker the user clicks, and its restore token is single-use and dies with the window it names. The client is relaunched on every launch hook, so every capture would raise the picker again. |

Confirm any of this on a given machine with `wayland-info | grep -i capture`.

**On the headless compositor all of it works**, because sway implements what GNOME declines to:
one client is tiled full-bleed with no border, so the output *is* the window; `grim` reads it in
about 60 ms with no portal permission and no focus; and `swaymsg -t get_tree` states the geometry
GNOME refuses.

⚠️ **A capture taken there shows popovers, and one taken on the desktop does not.** An autosuggest
list, a menu, a dropdown and a tooltip are each their own surface, so a *window* capture misses
them; an output capture does not. This used to cost an afternoon per encounter, because the
screenshot showed the state before the thing being debugged and a working feature read as a broken
one. On the headless route a missing popover is now a real finding about the app.

**Controls use exact accessible names and GTK's semantic actions, never stored coordinates.** List
rows do not expose such an action consistently, so use a debug launch hook such as
`MAILCAL_OPEN_SUBJECT="HTML message with a remote image" scripts/dev/boot.sh linux` to establish
that state rather than claiming a synthetic row click worked. A row of the message list is a
recycled widget of a `GtkListView`, so only the rows in view exist to be found; `activate` on one
presses it as a click does, opening a message or folding a conversation open and shut, and the
dump reports its `selected` and, for a conversation, `expanded` state. The count badge does speak: it carries "N
messages" as its accessible label, so what a screen reader hears is not the bare digit on screen.

`key` and `text` are the other half, and the one AT-SPI cannot do: a real keystroke, for a
shortcut, a Tab or a dismissal. Prefer `activate` for anything that acts, because it invokes the
element itself while a keystroke lands wherever focus happens to be.

⚠️ **`wtype`'s first keystroke is dropped without a settle, and the tooling already pays it.** It
creates its virtual keyboard, uploads a keymap and sends the key in one run, and the compositor has
not routed focus to the new device by the time the key arrives: measured here, a bare
`wtype -k Escape` left a popover open where `wtype -s 300 -k Escape` closed it. `control.sh linux
key` sleeps first; a hand-rolled `wtype` call needs to as well.

**Pointer input works, and the packaged tool for it does not.** `click`, `drag` and `scroll` drive
a real pointer through [`crates/mailcal-vpointer`](../../crates/mailcal-vpointer), which is built on
demand and ships in nothing. It is the only way to reach a **gesture** or the **wheel**, and the
only way to open a **list row**, which exposes no AT-SPI action.

Compose it with `locate`, so a flow never stores a coordinate:

```sh
scripts/dev/control.sh linux click $(scripts/dev/control.sh linux locate "Lunch on Friday?")
```

`locate` reports the centre of a node's **window** extents. Desktop coordinates are unusable here
and not obviously so: Wayland does not tell a client where it is on screen, so every node reports
`0,0` in `DESKTOP_COORDS`, which reads as a valid point. Window coordinates are measured and
correct, and the headless compositor tiles the client full-bleed at the origin, so they are also
the output's.

⚠️ **A virtual pointer has to stay open for the whole gesture, which is why `wlrctl` cannot do
this.** A seat with no physical pointer gains its pointer capability only while a virtual pointer
is alive. `wlrctl` creates one, sends a single action and exits, so the device is gone before a
client has bound `wl_pointer`, and a move in one invocation and a click in the next are two
unrelated pointers. Measured here: three `wlrctl pointer` invocations to move and click a control
changed **zero** pixels; one connection doing the same move and click changed 702,956.

That is worth knowing before reading
[cage#305](https://github.com/cage-kiosk/cage/issues/305), which reports this as a wlroots bug and
reproduces it with the same invocation-per-action shape. Treat "virtual pointer does not work on
headless" as a claim about that shape rather than about the protocol. So do not install `wlrctl`
for this: it will create the device and turn the capability on, which is exactly what makes a
non-delivering setup look like a working one being driven wrongly.

⚠️ **A headless client still talks to the desktop's session bus, so a portal dialog opens on the
desktop, not on the headless compositor.** The SDK launch is a sandbox, so GTK and WebKitGTK reach
the file chooser and the print dialog through `xdg-desktop-portal`, whose backend draws them on the
developer's GNOME session: the capture shows nothing and a dialog appears on the real screen. Drive
a print through `scripts/dev/test-linux-ui.sh` instead, whose private bus carries a fixture portal
that answers it and keeps the PDF.

Use only the demo or Stalwart harness for captures, never a personal account.

## Package as a Flatpak

```sh
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.gnome.Platform//50 org.gnome.Sdk//50
clients/linux/package.sh --install --run
```

The runtime is a ~2 GB one-time download and is deliberately **not** installed by the script. The
GNOME runtime is what decouples the app from the host distribution: whatever the user runs, the
bundle links GTK 4.22, libadwaita 1.9 and WebKitGTK 2.52 from the runtime.

The build compiles `--release`, so the debug-only fixtures (`MAILCAL_DEV_ACCOUNT`, showcase mode,
the harness trust path) are absent by construction. It then **generates** the desktop entry and the
AppStream metainfo from the resolved `branding/<brand>-listing.md`, [`VERSION`](../../VERSION)
and the assembled release notes ([`flatpak_metadata.py`](../../scripts/dev/flatpak_metadata.py)), and
validates both against the installed tree with `desktop-file-validate` and `appstreamcli`: a store
rejection caught during the build rather than after an upload. The icons under `flatpak/icons/` are
committed, derived from the one brand source by `flatpak/generate-icons.sh`.

### A Flatpak with seeded data, for a recording or a capture

`--release` is exactly what puts the fixtures out of reach, so the packaged app cannot be pointed at
the harness: `MAILCAL_DEV_ACCOUNT` is `cfg(debug_assertions)` and the harness CA trust is compiled
out, so the Stalwart certificate is refused as well. What survives one step further is **showcase**,
which is `cfg(any(debug_assertions, feature = "dev-harness"))`:

```sh
clients/linux/package.sh --development-core --install
flatpak run --env=MAILCAL_SHOWCASE=en <app-id>          # or nl, de, fr, es, it, pt
```

That is a real Flatpak on the seeded showcase dataset, with no keyring and no real mail, which is
what a store video or a sandbox-only bug wants. `MAILCAL_DEV_ACCOUNT` names no canned account in
this build and says so; besides showcase it takes `first-run`, an empty namespace for accounts added
by hand. It is a development core, which offers the writing assistant to everyone, so it is asked
for by that name and never shipped ([`BUILDING.md`](../../BUILDING.md), "A package never carries a
development core").

The manifest that publishes Allodia's build is deliberately not in this tree. It states an
application id and a download host as literals, which is the one thing `branding/` exists to
prevent here, and a build from source never reads it anyway: it compiles the client rather than
downloading one.

⚠️ **It installs over the shipped one**, because both carry the same application id, and it is *not*
the artifact to upload. The script says so on every run. Rebuild without `--features` before
packaging anything for release.

### Keep one installed as your everyday app

`--install` adds a `mailcal-local` remote over `target/flatpak/repo` and installs from it, so the
same command builds and refreshes:

```sh
clients/linux/package.sh --install          # build, then install or update in place
clients/linux/package.sh --install --run    # and launch it
```

It installs `--user`, so it needs no root and touches nothing outside `~/.local/share/flatpak`.
This is a **real** install: it reads the real keyring and the real accounts, which is the point of
having one; but it means a build from a feature branch is the app you will be reading your mail
in until you install another.

**The remote is re-pointed at this checkout on every install.** It has to be: a worktree builds into
its own `target/`, so a second checkout finds `mailcal-local` already pointing at the first one's
repository, and without this the install quietly serves *that* build and reports success. Check
which one you are actually running when something looks wrong:

```sh
flatpak remotes --user -d | grep mailcal-local          # which repository it installs from
flatpak info --user <app-id> | grep -E 'Commit|Date'    # and which build is deployed
```

If the deployed commit is older than the build you just made, the remote was aimed elsewhere.

To go back to the released app, or to stop tracking a branch build:

```sh
flatpak uninstall --user <app-id>
flatpak remote-delete --user mailcal-local
```

Then install the released app again from the link under [Getting it](../../README.md#getting-it).

**Sandbox permissions are minimal on purpose**, and the manifest records why each omission is safe:
credentials go through the Secret *portal* (oo7 picks its backend from the sandbox state) rather
than the Secret Service bus name, and attachments go through the FileChooser and OpenURI portals
rather than a `--filesystem` grant. Verified: the app comes up with an isolated, empty keyring, and
its store, log and preferences land under `~/.var/app/<app-id>/`: `eu.allodia.mailcal`
for an Allodia build, `org.mailcal.client` for an unbranded one (docs/branding.md).

**GTK single-instances on the application id.** An installed Flatpak and a `target/debug` build own
the same name, so whichever starts second hands off and exits without reading its own environment,
which looks exactly like a launch flag being ignored. `flatpak kill <app-id>` before
running a dev build, and vice versa.

**The local MCP relay ships inside the Flatpak.** Settings → Advanced generates a client snippet
that runs `flatpak run --command=<relay>` (the brand's `MAILCAL_MCP_RELAY_NAME`), entering the
installed app before connecting to its private data-directory socket. Development builds use the
`mailcal-mcp` cargo built beside `mailcal-linux`, or `<relay>` on `PATH` when the binaries are
installed separately.

### Known gaps

- **Not submitted to Flathub yet.** The listing is generated but not pushed, so the screenshots
  the store would show are captured rather than published
  ([`store-listing.md`](../../docs/store-listing.md)): which is also why the generated metainfo
  carries the sovereignty framing and no feature bullets.
- **Flathub builds with no network and requires every source declared in the manifest.** This
  manifest instead passes `--share=network` to the build and lets rustup fetch the pinned toolchain
  and cargo fetch crates.io and the pinned engine commit. A submission additionally needs a
  generated `cargo-sources.json` (flatpak-builder-tools) regenerated whenever `Cargo.lock` moves,
  and the toolchain declared as a source: the static.rust-lang.org archive of the pinned version,
  per architecture with its checksum.
- **The gallery has no published images.** `showcase.sh linux` captures them; nothing uploads them
  yet (see `store-listing.md` → Known gaps).

## Package as a snap

The package the Snap Store and Ubuntu's App Center install. snapcraft builds it in an LXD
container, set up once per machine; log in again after the `usermod` for the group to apply:

```sh
sudo snap install snapcraft --classic --channel=latest/candidate   # 9.2 or later, for core26
sudo snap install lxd && sudo lxd init --auto && sudo usermod -aG lxd "$USER"
clients/linux/package-snap.sh --install
```

[`package-snap.sh`](package-snap.sh) fills [`snap/snapcraft.yaml.in`](snap/snapcraft.yaml.in)
from the brand and builds a copy of the tree under `target/snap/project`: the snap is named
`MAILCAL_SNAP_NAME`, a Store reservation that is not the application id (docs/branding.md).
GTK, libadwaita and WebKitGTK come from the `gnome-core26` platform snap, GNOME 50 as in the
Flatpak's runtime. The build compiles `--release` and generates and validates the desktop entry and
metainfo from the same listing as the Flatpak; the Store's title, summary and description are read
from that metainfo. The first build is cold; the container keeps cargo's caches after that.

What differs from the Flatpak, each verified on an installed snap:

- **Its data is under `~/snap/<snap>/common/.local/share/mailcal/`**, the directory every
  revision shares, because snapd copies a revision's own directory on every refresh. The keyring
  file the Secret portal keeps is in the revision's directory, `~/snap/<snap>/current/`.
- **It plugs `network-status`.** GIO's network monitor asks the portal whether the machine is
  online, and the portal answers a snap only with that plug; without it the app reads as offline
  for good and never syncs mail.
- **A notification click reaches it only while it runs** (docs/background-sync.md).
- **It owns the application id on the session bus**, as the Flatpak does, through the `dbus`
  slot. With both installed, whichever starts second hands off to the first and exits.
- **The MCP snippet runs `/snap/bin/<snap>.<relay>`** (docs/mcp.md).

## Build for a native install

The tarball a `.deb` or an AUR package is made from: the release binaries and every file installed
beside them, as a `/usr` tree.

```sh
clients/linux/package-native.sh    # target/native/<name>-<version>-<arch>.tar.xz and its .sha256
```

It needs the build packages above, plus `desktop-file-utils` and `appstream` to validate the
desktop entry and metainfo it generates. It builds in a directory of its own under
`target/native/build`, so the first run is a cold release compile. The binaries are named
`MAILCAL_LINUX_PACKAGE_NAME` and `MAILCAL_MCP_RELAY_NAME` (docs/branding.md), and the licence
files follow the build: GPL-3.0-only, and `LicenseRef-Allodia-1.0` beside it when the Allodia
sign-in is compiled in.

**Build it on the oldest distribution it should run on.** It links against the host's GTK,
libadwaita and WebKitGTK, and a binary needs at least the glibc it was linked against, so one
built on Ubuntu 26.04 runs there and on newer distributions such as Arch, and not the other way
round. CI builds it there on both architectures at a tag, and checks the x86_64 tarball's
libraries against current Arch. Packing it as a `.deb` or for the AUR, and publishing either,
belong to the publisher.

What differs from the Flatpak:

- **It runs against the distribution's GTK, libadwaita and WebKitGTK**, not the GNOME runtime
  this client is verified against. The compile-time floor holds on any distribution as new as
  Ubuntu 26.04.
- **Its data is under `~/.local/share/<data dir>/`**, outside any sandbox, so a Flatpak and a
  native install on one machine keep two mailboxes. Both own the application id on the session
  bus, and whichever starts second hands off to the first and exits.
- **It needs a Secret Service**, such as GNOME Keyring: with no sandbox there is no Secret portal,
  and the client has no plaintext fallback.
- **The MCP snippet runs `/usr/bin/<relay>`** (docs/mcp.md).

## Capture the showcase set

```sh
scripts/dev/showcase.sh linux                      # 7 screens x 7 languages
scripts/dev/showcase.sh linux --locale de --screen calendar
```

`signatures` is captured on request rather than by `--screen all`. Asking for a screen this
client cannot reach makes it **exit 2** rather than fall back to the mailbox list, because a clean
capture of the inbox filed under another screen's name is the one failure nothing downstream can
detect. `cargo xtask check-showcase-flag` holds the offered list and the client's accepted list
together.

## Verify

```sh
cargo clippy -p mailcal-linux --all-targets --all-features -- -D warnings
scripts/dev/with-headless-session.sh cargo test -p mailcal-linux --all-features
cargo doc -p mailcal-linux --no-deps
cargo build --release -p mailcal-linux
/usr/bin/python3 -m unittest scripts/dev/tests/test_linux_ui_atspi.py
scripts/dev/test-linux-ui.sh --start-harness
scripts/dev/test-linux-calendar-perf.sh
clients/linux/package.sh
```

The headless wrapper builds with `dev-harness`, creates a private compositor plus D-Bus, AT-SPI,
portal and XDG fixtures, and opens the seeded HTML message through an exact debug-only subject
hook. It drives the
first-run analytics preview, consent and withdrawal; the time-zone prompt; foreground progress;
Settings navigation; Diagnostics view/export; periodic calendar refresh; and notifications off then
on, proving the portal sees only the enabled message. It goes on through reading, reply/send, search,
calendar visibility/colour/default selection, calendar create → detail → edit → delete, meeting
invitations, contacts, recipient autosuggest, signatures, and mail actions. It relaunches on
`stalwart-multi`, the only shape that can show one person filed in two accounts, and then on the
showcase for the notices and questions no fixture can stage. Each of those is a leg:
`--list-legs` names them and `--leg <name>` runs one after the legs it needs. A leg acts through
the app's test agent ([`docs/test-agent.md`](../docs/test-agent.md)) and asks AT-SPI only what a
screen reader gets; the Calendar tab is clicked with a real pointer, and Escape and Return are real
keystrokes where the key is what is tested. Screenshots, the final tree, each leg's time and
privacy-safe stdout/stderr land under `target/ui-test-artifacts/linux/<timestamp>`; a failure
captures the agent's and AT-SPI's trees and the window before teardown. `--no-build` reuses the
current debug binary.

The unit tests need a display too, which is what `with-headless-session.sh` is for: run on the
desktop they drive the live compositor, and a test that pumps the main loop then dispatches Wayland
events for surfaces an earlier test destroyed, which segfaults inside libwayland-client.

When the wrapper itself runs inside Codex's bubblewrap, WebKit cannot create a second unprivileged
user namespace. The wrapper detects that case and disables only WebKit's nested process sandbox;
the outer Codex sandbox still contains the deterministic harness run. A normal developer or CI run
keeps WebKit's own sandbox enabled.

The calendar performance script needs a real display and GPU. It builds an optimised
`dev-harness` binary inside the pinned GNOME SDK, scrolls a week holding at least 125 events for 600
frames, and reads completed GDK presentation timestamps. It fails if p90 exceeds 1.5 refresh
intervals or more than 5% of the motion misses that boundary. The sighted measurement runs without
semantic overlay nodes; `test-linux-ui.sh` separately proves the same grid with AT-SPI enabled.

Also exercise `scripts/dev/boot.sh linux --account demo` when changing row rendering. The demo
deliberately covers localised/plain-text punctuation such as `&`; it must launch without a
GTK/Pango markup warning.
