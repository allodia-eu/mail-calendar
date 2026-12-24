# Timestamp display: cross-platform contract

**Scope.** How every Allodia Mail & Calendar client turns an engine instant into the date/time a
user reads in the **mail list**, the **reading header** and the **quoted original** of a reply or
forward. The core is tzdata-free: it emits a
UTC ISO instant (`...Z`) or a naive wall-clock and nothing else; each client localises. This
contract fixes the two rendering shapes so the app never disagrees with itself across platforms.

**Principle.** The **list row** shows a compact, relative label; the **reading header** shows the
full absolute date, always within one tap: a header that folds its details away shows the list's
relative label and keeps the absolute date in those details. One policy, every client: it is decided **here**, never per client, because a
support answer ("the date on the row is today, so it shows the time") must hold everywhere.

**Why it is client-side, not core.** Deciding "today vs this week vs older" needs the user's active
time zone *and* the client's "now" to convert the UTC instant to a local calendar day, and the
core carries no tzdata by design (it resolves instants; the host localises). Weekday and month
names are locale text the core also does not hold. So the bucketing and the formatting are both the
client's job; the core's contribution is the unambiguous UTC instant.

## The two shapes

| Surface | Shape | Rule |
|---|---|---|
| **List row** (flat row, thread row, thread sub-row) | Relative label | **today** → time (`09:05`) · **previous six days** → short weekday (`Fri` / `vr`) · **this year** → day + month (`3 Jul` / `3 jul`) · **older** → day + month + year (`3 Jul 2025`). A naive/unparseable value falls back to the absolute shape. A message whose arrival the server did not say, or said unreadably, arrived when this device first stored it, and keeps that date from then on (below). |
| **Reading header** (the opened message's date) | Absolute | The full localised date + time (`2026-07-20 09:05`), in the active display zone. A header that **folds its details away** (the recipients' addresses behind one control) shows the list row's relative label instead, and its details show the absolute date under the label the printout gives it, **Sent**: what is read at a glance is when, and what is checked is exactly when. |
| **Quoted original** (the attribution line and its `Sent:` header) | Absolute | The same shape as the reading header, and for a stronger reason: this one is **sent**, so an unconverted instant lands in the recipient's mailbox. |

⚠️ **The absolute date is formatted where it is drawn, never carried as text.** Every client keeps
the engine value on `OpenedMessage.date` and writes it out at each display site (the header, a
printout, a quote's attribution) in the zone and on the clock in force then, so changing either
redraws a message already open. A quote formats the core's own `quote.date` at the seam, which is
the instant the original's `Date:` header names, and its delivery only when it has none: the line
says when the sender wrote it, as Thunderbird's and Outlook's do, so a message delivered late (an
import, a migration) is not quoted as written the day it arrived. Formatting
an already-formatted value is not a no-op: every `localDateTime` finds no `Z` and no `T` in
`2026-08-31 07:01` and falls back to the first ten characters, dropping the time.

**A row's date is when the message arrived, never its `Date` header.** The header is the sender's
word: a clock set years ahead would hold a message at the top of every list. Where the server gives
no arrival that can be read, the engine's store dates the message by when this device first stored
it, and that one date orders the list and search, answers `before:` and `after:`, and decides what
is announced ([`background-sync.md`](background-sync.md)). Mail that a longer sync window adds is
dated just before the window it was outside of, as it is older than what was held. A sync or a
restart does not move the date; one that lies ahead of the clock comes back to it when the message is
downloaded again, and an arrival the server gives later replaces it. It is this device's: another device, or
this one after its account is added again, can show another day. The message stays on the device
however short the sync window is set, as the server's own date is what the window compares. The
opened message shows the same date.

**Day 7 is a date, not a weekday**, on purpose: it is the same weekday as today, so `Mon` for it
would read as *this* Monday. The relative window is deliberately the previous **six** days only.

**The time of day follows the 12/24-hour clock setting** ([`settings.md`](settings.md) → General)
in all three shapes, a floating time included, and is drawn as that platform's calendar draws a
time: `14:05` or `2:05 PM`, never one in the list and the other on the grid. Mail always writes the
minutes (`2:00 PM`), where the Linux grid shortens a whole hour to `2 PM`, so a quoted time keeps
its minutes whichever client wrote it; the AM/PM marker is the platform calendar's own, which on
Windows is the app language's (`a.m.` in Dutch). The quoted original inherits it, so a reply
carries the sender's own clock into the recipient's mailbox.

## The names come from the app's language, not the host's

The weekday and month in these labels are **copy**, and they follow the app's own **Language**
setting ([`settings.md`](settings.md) → General), the same setting that picks the chrome. A client
that resolves the two independently will disagree with itself the moment they differ, and the
failure is silent: nothing crashes, the app is simply Dutch with English dates.

That is not hypothetical. Every client applies the language choice through a *resource-lookup*
mechanism, and each platform has a *separate* notion of formatting locale that the mechanism does
not touch:

| Platform | Language choice applies via | Formatting locale must come from |
|---|---|---|
| Android | `AppCompatDelegate.setApplicationLocales` | the same `configuration.locales[0]` every screen already reads |
| macOS / iOS / iPadOS | the `AppleLanguages` default → `L10n.current()` over `Locale.preferredLanguages` | `L10n.appLocale`, **not** `Locale.current`: the bundle ships no `nl.lproj` (l10n is generated Swift), so the OS never resolves the app to Dutch and `Locale.current` stays English. A language set in the app (its own `AppleLanguages`) gives its formatting tag; `system` gives the host's first preferred language the catalog ships, with the host's region |
| Windows | an MRT-Core `ResourceContext` qualifier (`L10n.SetLanguage`) | **not** `CultureInfo.CurrentCulture`: that follows the OS *regional format*, a setting the picker does not write. `AppCulture.Apply` pins it |
| Linux | generated `l10n::active_locale()` lookup | the same resolved locale selects the bundled weekday and month names |

So: **resolve the language once, and format dates against that same resolution.** A `system` choice
follows the host on every platform: the host's own locale is then the single source, and there is
nothing to disagree with.

**A chosen language brings its date order with it.** The catalog's English is British and its
Portuguese European, but CLDR's bare `en` writes `November 30, 2026` and its bare `pt` the
Brazilian forms. A client therefore formats a chosen language against its **formatting tag**:
`en-GB` for `en`, `pt-PT` for `pt`, and the code itself for every other language, whose bare CLDR
form is already the European one. The table is `FORMATTING_TAGS` in `mailcal-l10n`, emitted to
every client (`L10n.formattingTag`, `L10n.FormattingTag`, `l10n::formatting_tag`); no client keeps
its own. Linux formats with ICU4X's CLDR data against that tag, because GLib formats only in the
process locale, which the app's language does not change.

This binds the **calendar** identically (its period title and weekday headers are the same kind of
copy). See [`calendar.md`](calendar.md).

## Per-platform

| Platform | Relative (list) | Absolute (reading header) | Quoted original | Names follow app language | Clock setting | Where |
|---|---|---|---|:---:|:---:|---|
| Android | `relativeDate` → `relativeDatePattern` | `localDateTime`; the header folds the details, so `relativeDate` in the header and `localDateTime` in its details (`ReadingHeader.kt`) | `localDateTime` at the seam | ✅ | ✅ | `clients/android/.../MailDialogs.kt`, `MainActivityCore.kt` |
| macOS / iOS / iPadOS | `relativeDate` → `relativeDatePattern` | `localDateTime`; iPhone and iPad fold the details, so `relativeDate` in the header and `localDateTime` in its details (`ReadingView.TouchHeader.swift`) | `localDateTime` at the seam | ✅ | ✅ | `clients/apple/.../TimeZoneViews.swift`, `Mailcal.AutoAdvance.swift` |
| Windows | `TimeZones.RelativeDate` → `RelativePattern` | `TimeZones.LocalDateTime` | `TimeZones.LocalDateTime` at the seam | ✅ | ✅ | `clients/windows/Mailcal/Services/{TimeZones,MailboxModel.Projection}.cs` |
| Linux | `relative_date` → `relative_date_pattern` | `local_date_time` | `local_date_time` at the seam | ✅ | ✅ | `clients/linux/src/ui/{timestamps.rs,composer_model.rs}` |

Each client implements the same policy in its own language; the pure bucket-selection
(`relativeDatePattern` / `RelativePattern` / `relative_date_pattern`) is factored out so it is
unit-tested rather than trusted (`RelativeDateTest.kt` runs in the Android JVM gate;
`RelativeDateTests.swift` / `RelativeDateTests.cs` in the Apple / Windows suites; Linux tests the
seam in `timestamps.rs`).

## Enforcement

When you change how a client formats a mail timestamp:

1. Keep the three shapes intact: a **relative** label on the list row, the **full absolute** date
   in the reading header (in its details, where it folds them away), and that same absolute date
   in a quoted original. Apply any policy
   change to **every** platform in the same change.
2. **A date that leaves the app is formatted before it goes, and formatted exactly once.** The
   quoted original is the one timestamp a *stranger* reads. `OpenedMessage.date` and a quote's
   `quote.date` are the engine instant on every platform, so each display site formats its own
   and nothing formats a value twice.
3. Take the clock from the setting, never from the host, and draw it as that platform's calendar
   draws a time; each suite asserts the two agree.
4. Change the bucket policy only in the pure `relativeDatePattern` / `RelativePattern` /
   `relative_date_pattern` seam, and update its unit test in the same change: the policy is a
   check that must be able to fail.
