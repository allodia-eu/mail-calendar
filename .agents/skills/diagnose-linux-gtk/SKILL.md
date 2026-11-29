---
name: diagnose-linux-gtk
description: Trace a Gtk-CRITICAL / GLib-GObject-CRITICAL, a widget acting as if absent, or a 25-second hang in the Linux client back to our code, with scripts/dev/gtk-trace.sh (gdb backtrace, D-Bus trace, in-app probe, leaked bus names). Covers the false answers.
---

# diagnose-linux-gtk: turn a GLib diagnostic into a line of our code

Booting is **debug-app**; driving the shipped toolkit is `scripts/dev/test-linux-ui.sh`. A GLib
critical is a failed precondition inside the toolkit: it names the assertion, never the code that
reached it, and the widget usually still renders, so every rendering assertion passes. `crash.rs`
writes them to the diagnostic log ([`docs/logging.md`](../../../docs/logging.md)).

## The rule

**Get a backtrace. Do not reason from the assertion's name to widget code**: the plausible cause is
usually the wrong one.

```sh
scripts/dev/gtk-trace.sh test                                 # whole widget suite
scripts/dev/gtk-trace.sh test ui::mailbox::tests::gtk_rows    # one test
```

It runs `G_DEBUG=fatal-criticals` under gdb, so the first critical stops in the frame that raised
it. The frame you want is the first in `clients/linux/`.

## Four false answers

1. **The host's toolkit is not the one that ships.** `cargo test -p mailcal-linux` links the
   distribution's GTK, the app the runtime's (`scripts/dev/sdk.sh versions` prints both); they
   differ about focus in particular. An empty `test` is not an answer: go to `probe`.
2. **The same message from two places.** The host suite and the app can raise one critical from
   different sites (one in the product, one in a test helper). Confirm the backtrace names the path
   you care about before fixing.
3. **A handler you installed is silently gone.** GLib cannot read the installed handler, so
   `glib::log_unset_default_handler()` restores **GLib's** default, and `glib_records()`
   ([`mailbox_tests.rs`](../../../clients/linux/src/ui/mailbox_tests.rs)) ends with that call: a
   probe installed beside it stops firing and the run goes green over the bug. Use the modes here
   (gdb, `crash.rs`), never a hand-rolled handler.
4. **A 25-second failure is not a hang**: it is GIO's default D-Bus call timeout, waiting on a peer
   that never answers.

   ```sh
   scripts/dev/gtk-trace.sh dbus <filter>     # the last call before the stall is the one
   scripts/dev/gtk-trace.sh squatters         # leaked processes owning our app id; kill what it names
   ```

   The usual cause is a leaked widget-test run still owning its application id: the next run becomes
   GApplication's remote instance and fails at registration with `Timeout was reached`, which reads
   like a broken session bus. Tests register `NON_UNIQUE`; anything that does not is exposed.

## When it only happens in the running app

Attach a backtrace to the record `crash.rs` writes; the probe only has to be in the **binary**, is
removed however the command exits, and the acceptance suite is the cheapest way to drive the app:

```sh
scripts/dev/gtk-trace.sh probe 'box != NULL' -- scripts/dev/sdk.sh cargo build -p mailcal-linux
scripts/dev/test-linux-ui.sh --no-build
grep -A 30 GTKTRACE target/ui-test-artifacts/linux/*/xdg-data/mailcal/mailcal.log
```

## When GTK's own frames are `???`

The distribution strips its libraries and Ubuntu's debuginfod lacks some updates' symbols
(`debuginfod-find`: "No such file or directory"). Fetch the symbol package for the installed version,
unpack without installing, and check its build id matches `readelf -n` on the library:

```sh
curl -fLO "http://ddebs.ubuntu.com/pool/main/g/gtk4/libgtk-4-1-dbgsym_<version>_amd64.ddeb"
dpkg-deb -x libgtk-4-1-dbgsym_*.ddeb dbg
gdb -iex "set debug-file-directory $PWD/dbg/usr/lib/debug:/usr/lib/debug" ...
```

With symbols, a `dprintf` on the toolkit's functions traces an object's life without a rebuild (see
[`gtk_test_display.rs`](../../../clients/linux/src/ui/gtk_test_display.rs)'s input-method crash).

## Fixing it, and proving the fix

Find what the user loses; it decides whether a changelog fragment is due.

- Drive the behaviour. Keyboard reachability: `window.child_focus(DirectionType::TabForward)` in a
  loop, reading `GtkWindowExt::focus(&window)`.
- **Assert on structure or behaviour, never on the property you set**: `ActionRow::title()` returns
  your string whatever the label shows, a green light for a blank row.
- Revert the fix, watch the test fail, restore it.
- Finish on the shipped toolkit: `scripts/dev/test-linux-ui.sh`, and diff the app's own log for the
  message.

## Rows, specifically

`AdwActionRow`, `AdwSwitchRow`, `AdwEntryRow`, `AdwComboRow` and `AdwExpanderRow` are
`GtkListBoxRow` subclasses. Appended to a plain `GtkBox`, one renders, but the focus walk fails
`gtk_list_box_row_grab_focus`'s precondition and skips it. Put rows in an `AdwPreferencesGroup`,
and call `every_row_belongs_to_a_list`
([`mailbox_tests.rs`](../../../clients/linux/src/ui/mailbox_tests.rs)) from any widget test that
presents them, as the welcome, About and appearance cases do.
