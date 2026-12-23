# Video meetings: cross-platform contract

**Scope.** The meetings an event can be joined at: what the event detail offers for each, how
the grid, the month and the agenda mark an event that has one, and how the editor puts one on an
event or takes it off, at the calendar's own server, at the person's Jitsi server, or through an
account the person connected (Teams through a Microsoft work account, Meet through a Google
account, Talk through a Nextcloud one, Zoom through a Zoom account connected for meetings alone).

**Principle.** A meeting is something to join, not a link to read. The detail puts **Join** first
and the codes and numbers a person needs beside it, the way Outlook and Google Calendar do, so
nobody has to dig a link out of the notes.

## The rules

1. **The engine reads, the core decides, a client draws.** The engine reads every protocol's
   meeting fields, and the links an invitation leaves in a vendor property, a location or the
   description, into one conference per meeting (its `calendar-semantics.md`, "Conferences").
   The core flattens each into `EventDetail.conferences` and sets `has_conference` on every
   block, bar, chip and agenda row. Both answers come from one predicate,
   `mailcal_viewmodel::calendar::meeting::is_shown`, so the glyph and the detail cannot disagree.
   A client adds no meeting it found itself and drops none the core sent.
2. **What the detail shows for a meeting**, in this order: the service's name (`service`) with
   **Join** (`join_url`), then the meeting ID, the passcode, each dial-in number with its PIN,
   and the meeting's own `notes`. A dial-in `number` is the engine's reading of it, never the
   `tel:` URI's text. **Copy link** copies `join_url`. A row with no value is left out, never
   drawn empty. Several meetings are drawn one after the other, in the core's order.
3. **Join and dial-in open through the OS, and the core decides what they open.** Both links
   pass the link policy a clicked link in a message passes (`is_openable_link`) when the detail
   is built, so a client opens them as they are and checks nothing itself. `join_url` is set
   only for a ready meeting and only for an `https` link; the OS hands it to the service's app
   where one is installed, else to the browser. A dial-in `uri` is a `tel:` URI for the phone
   app, the number alone when the server's own carries a pause and a PIN, and `None` for a
   number the policy refuses (a service code), which is then shown as text. A PIN the server
   wrote only into the URI is the row's `pin`, since the tap no longer dials it. Nothing opens inside
   the app, and nothing is opened until the person taps: reading an event sends nothing anywhere.
4. **The service's name is the core's.** It is a brand name, the same in every language. When
   `service` is `None` (a link no rule recognises, such as a self-hosted server), the client
   shows its own catalog words for a video meeting, never the host name or a guess.
5. **A meeting the server is still making** (`state: Preparing`) shows "Preparing the meeting
   link" and no Join; one it could not make (`Failed`) says so. Neither offers anything to tap.
6. **The detail shows `display_notes`, the editor edits `notes`.** `display_notes` leaves out
   each block of text Teams and Google write into an invitation's description whose meeting the
   detail shows, since it repeats that meeting; the block of a meeting not shown stays, since
   it is then the only way in. The engine decides which meeting a block is of
   (`Event::notes`), given `is_shown`.
   `notes` is the description as the server holds it, block included, so a save from the editor
   does not take the link from every invitee. The same holds for the place: the detail shows
   `display_location`, which leaves out a location that is only a shown meeting's link, and the
   editor edits `location`, link included.
7. **The glyph.** A block, bar, chip or agenda row with `has_conference` carries a small video
   camera glyph, from the platform's own set ([`icons.md`](icons.md)): after its title, except on
   the time grid's blocks, which keep it in their top-right corner ([`calendar.md`](calendar.md)
   §4). Its accessibility label says the event has a video meeting. The glyph is never the only
   way the meeting is told: the detail always lists it.
8. **Everything a meeting carries came from whoever wrote the event**, an invitation's sender
   included. A client renders it as text, never markup, and never logs a link, a meeting ID or
   a passcode: a Zoom link carries its passcode in the URL ([`logging.md`](logging.md)).

9. **The core says which meetings a calendar can have, a client draws them.** Each
   `CalendarRow` carries `meeting_choices`, in order: the services the calendar's own server
   makes (Teams on a Microsoft calendar, Meet on a Google one), where its account's provider can
   write a meeting, then **Jitsi Meet** once a Jitsi server is set (rule 13). A calendar that
   cannot be written has none. The editor draws a **Video meeting** row only while the chosen
   calendar has a choice: **None** first, then each choice by the core's `name`. Changing the
   calendar redraws the row from the new calendar's choices, and a choice the new one lacks goes
   back to None.
10. **A new event starts with no meeting, and takes its account's default once it has an
    invitee.** Settings → Videoconferencing holds a default per account
    (`VideoconferencingPage::defaults`), none until the person chooses one, and the core resolves
    it against what each calendar offers into `CalendarRow.default_meeting`. A new event's row holds None while nobody is
    invited and the chosen calendar's default from the first invitee on, so an event of the
    person's own makes no meeting at any service. A pick in the row, None included, stands from
    then on; a row nobody picked in follows the calendar when it changes. An event being edited
    never takes a default. A meeting is made when the event is saved, never when it is chosen,
    so nothing is filled into the location or notes before the save: while the row holds a
    choice the event does not have yet, a line beneath it says the link is added when the
    person saves (`event_meeting_added_on_save`).
11. **Editing an event shows the meeting it has.** The row shows the event's first shown meeting
    (`is_shown`) as its current value. Choosing None takes that meeting off, with the block of text
    and the location it left; choosing another service replaces it; leaving the row alone leaves
    the meeting alone. A meeting no choice makes (a Zoom link from an invitation) is shown by its
    name as the current value, and can be taken off but not chosen again. A meeting belongs to the
    series, so in an editor opened on one occurrence a changed meeting makes the save the
    series', as a changed repeat or roster does, rather than asking which occurrences were meant;
    the core refuses a meeting change sent with one occurrence.
12. **A meeting the calendar's server makes is asked of that server**; one made elsewhere is put
    on the event with a block of text in its notes, so invitees whose calendar reads no meeting
    field still have the link. The block's words are the client's, from the catalog, sent with
    the write, because the core has no locale. A Jitsi meeting sends nothing anywhere: its link is
    the server's address and a room name the core draws from the OS's secure random source, and
    the room exists only once someone opens it.
13. **The Jitsi server is the person's, never a default.** Settings → Videoconferencing holds one
    field, empty until the person fills it: an `https` address without a query or fragment, which
    the core checks before it stores it (`PreferenceIntent::SetJitsiServer`). A refused address is
    the page's to say (`VideoconferencingPage::jitsi_refused`), and text that comes to the stored
    server writes nothing. While it is empty, no calendar offers Jitsi.

14. **An account used for video meetings makes them for an event on any calendar.** A Microsoft
    account an organisation administers makes Teams meetings, a Google account makes Meet
    meetings, and an account a Nextcloud sign-in made makes Talk meetings on its server, each
    only while the account is used for `meetings`
    ([`accounts.md`](accounts.md) rule 19). Each such account adds a choice to every writable
    calendar's `meeting_choices`, after the calendar's own services and before Jitsi, carrying
    the account's address (`through`); a client draws it as the service's name with that address
    (`event_meeting_through`), so two work accounts are two choices a person can tell apart. A
    service the calendar's own server makes is offered as the server's only: a Microsoft calendar
    lists its own Teams, not Teams through its account as well, and a Google calendar its own
    Meet. An event's Teams, Meet or Talk meeting that its server did not make opens the editor on the choice through an account when exactly
    one account offers that service, and is otherwise a meeting no choice makes (rule 11). The
    choice follows the account's connection, not the calendar's sync: it is offered once the
    account connects with its meeting service, and goes once it connects without one or is
    removed.
15. **A meeting made through an account is made before the event is written**, from the event's
    title and times and nothing else: no invitees, no notes, no location. Meet is told
    neither: it names its space itself. A series is one meeting for every occurrence, from the
    series' start to the end of its last occurrence (`App::meeting_span`), since a service that
    expires a meeting does so after its end; a series that never ends, or one the engine cannot
    expand, gets a meeting a year long. The event is then
    written with it attached, as one made elsewhere (rule 12). If the meeting cannot be made,
    nothing is saved and the editor says so; if the calendar refuses the event, the meeting just
    made is deleted at its service, so no meeting is left that no event names. Meet has no
    delete: its space stays, with a link nobody was given. An event whose write was never
    confirmed keeps its meeting: it may be on the calendar, and on its invitees', with that link.
    That is the only delete: taking a meeting off an event, replacing it, or deleting the event
    leaves the meeting at its service, because nothing in an event can say this app made it (on a Microsoft calendar
    such a meeting is only our block in the body), and deleting one the person pasted in would
    delete their meeting.

    A service that never answers may have made the meeting. Nothing is saved then either, and
    saving the same event again, with the same title and times, asks under the same key. Teams
    keeps the key and answers with the meeting it already made; Zoom, Talk and Meet keep none, so
    they make another, and the first may stay at the service unused.
16. **Every meeting service is called through one place in the core** (`App::make_meeting` and
    `App::delete_meeting`), which is where the jurisdiction check will sit
    ([`provider-oauth.md`](provider-oauth.md) "Sovereignty scope"). A Jitsi meeting passes
    through it too, though making one sends nothing.
17. **A Zoom account is connected for video meetings alone.** It holds no mail, calendar or
    contacts, so it is no account in the account list: Settings → Videoconferencing draws a Zoom
    section from `VideoconferencingPage::zoom`, each account with its address and **Disconnect**,
    then **Connect Zoom**, offered only where the build carries a Zoom client id (`connect`), and
    no section at all where it carries none and nothing is connected. A person may connect
    several; each is a choice of its own on every writable calendar, as rule 14 has it, and
    signing in to one already connected replaces its sign-in. Connect Zoom is
    `MeetingServiceIntent::ConnectZoom`, a browser sign-in the core holds as it holds an
    account's ([`waiting.md`](waiting.md)): the client's driver opens it and hands back the
    loopback redirect, the section draws it from `browser` with its Cancel, and what a sign-in
    that did not complete came to is its `failure`. The redirect is a loopback address on every
    platform ([`provider-oauth.md`](provider-oauth.md) "Zoom"), and the core keeps the grant in
    the host's secure store. Disconnect (`MeetingServiceIntent::Disconnect`) erases the grant off
    the UI thread, its button running meanwhile; a store that keeps it leaves the account
    connected, and the section says so. A meeting is made and deleted as rule 15 says: a
    scheduled meeting for an event of a day or less, and one with no fixed time for anything
    longer. Disconnecting leaves the meetings already made at Zoom, and a default that named the
    account is no longer applied (rule 10). When Zoom refuses an account's stored sign-in (it
    lapses unused, or the person removed the app at Zoom) often enough to ask about it
    ([`provider-oauth.md`](provider-oauth.md) rule 12), the core stores it as ended and raises
    a notice of its own ([`notices.md`](notices.md), `ZoomSignInEnded`) whose button runs Connect
    Zoom; the account stays listed with its Disconnect, and connecting the same Zoom user again,
    a renewal that works after all, or disconnecting it, takes the notice away.

## Per-platform

| | macOS | iOS/iPadOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|
| The detail's meetings, Join first (rules 2 to 5) | ✅ | ✅ | ✅ | ✅ | ✅ |
| The detail shows `display_notes` and `display_location` (rule 6) | ✅ | ✅ | ✅ | ✅ | ✅ |
| The camera glyph and its spoken label (rule 7) | ✅ | ✅ | ✅ | ✅ | ✅ |
| The camera in a time-grid block's top-right corner (rule 7) | ✅ | ✅ | ✅ | ✅ | ✅ |
| The editor's Video meeting row (rules 9 to 12) | ✅ | ✅ | ✅ | ✅ | ✅ |
| The Jitsi server in Settings (rule 13) | ✅ | ✅ | ✅ | ✅ | ✅ |
| A default meeting per account, in Settings and on a new event with an invitee (rule 10) | ✅ | ✅ | ✅ | ✅ | ✅ |
| Teams, Meet and Talk through an account, in the editor (rules 14 and 15) | ✅ | ✅ | ✅ | ✅ | ✅ |
| Video meetings offered on at a Microsoft work account's setup and a Google account's ([`accounts.md`](accounts.md) rule 19) | ✅ | ✅ | ✅ | ✅ | ✅ |
| The accounts that make meetings, in Settings → Videoconferencing ([`settings.md`](settings.md)) | ✅ | ✅ | ✅ | ✅ | ✅ |
| Zoom accounts connected for meetings alone: Connect, Disconnect, and their choices in the editor (rule 17) | ✅ | ✅ | ✅ | ✅ | ✅ |

On Apple the section is `EventConferenceView.swift`, and `EventConferenceTests` pins that Join and
a dial-in row open the core's links as sent. Its Zoom section is `ZoomAccountsSection.swift`, whose
Connect Zoom binds `LoopbackFlow.swift`'s port before the core is asked and is opened by the
driver in `MailcalModel.BrowserSignIn.swift`: the default browser on the Mac, the auth session on
iOS and iPadOS; `ZoomAccountsSectionTests` pins its words and the redirect the port takes. On Windows the section is `EventConferenceSection.cs`
over the WinUI-free `EventMeeting.cs`, which `EventMeetingTests` pins the same way; the grid draws
its camera in `CalendarBlockDraw.cs`. The editor's Video meeting row is drawn by
`EventDraftFields.cs` from the core draft's `EventDraftView::meeting`, which `mailcal-bindings`
tests, and the Jitsi server is `SettingsView.Videoconferencing.cs`. The Zoom section is
`SettingsView.Zoom.cs` over the WinUI-free `ZoomSectionRules.cs`, which `ZoomSectionRulesTests`
pins; `MailboxModel.Zoom.cs` binds the loopback the sign-in returns to, and the browser driver
that opens an account's sign-in opens it (`MailboxModel.BrowserSignIn.cs`). On Android the section is `EventConferenceSection.kt` over
`EventMeeting.kt`, and `EventMeetingTest` drives the section; the grid draws its camera in
`CalendarBlockDraw.kt` and the all-day bars in `CalendarTitleDraw.kt`. On Linux the rows are
`conference.rs` over `meeting.rs`, and the grid paints its camera in `grid/glyphs.rs`. The editor's Video meeting row is `meeting_row.rs` over the
GTK-free `editor_meeting.rs`, which its unit tests drive, and the Jitsi server is
`settings/videoconferencing.rs`. The Zoom section is `ZoomCard` in `SettingsZoom.kt` on Android,
where `ZoomLoopback.kt` listens on 127.0.0.1 for Zoom's return and then sends the Custom Tab back to
the app, and `settings/zoom.rs` on Linux, whose sign-in loopback takes Zoom's `/zoom` path at its
root.

## Enforcement

- [`event_conference_tests.rs`](../crates/mailcal-account/src/event_conference_tests.rs) pins
  rule 3's links: a service code is never offered to dial, a PIN only the URI carries is still
  shown, and a meeting still being made offers no Join whatever link it carries.
- `is_shown` and `has_conference` in
  [`meeting.rs`](../crates/mailcal-viewmodel/src/calendar/meeting.rs) are the one rule; the
  detail's projection ([`event_conference.rs`](../crates/mailcal-account/src/event_conference.rs))
  and every row call it.
- [`tests_calendar_conference.rs`](../crates/mailcal-app/src/tests_calendar_conference.rs) reads
  a meeting through the app: the detail offers it and the grid marks its block, and the
  block's notes stay out of `display_notes`.
- [`tests_calendar_meeting_default.rs`](../crates/mailcal-app/src/tests_calendar_meeting_default.rs)
  pins rule 10's default: it is one account's alone, and one no calendar offers is not applied.
- [`tests_calendar_meeting_only.rs`](../crates/mailcal-app/src/tests_calendar_meeting_only.rs)
  pins rule 17's choices, one per Zoom account until it is disconnected, and rule 15's series
  meeting, lasting until the last occurrence ends or a year for a series that never ends; and
  [`zoom_tests.rs`](../crates/mailcal-bindings/src/zoom_tests.rs) that a stored grant is connected
  at launch and is no mail account, that the section draws the sign-in out with its Cancel and
  says why one did not complete, that Disconnect runs off the caller's thread and leaves an
  account connected while the store keeps its grant, and that a grant Zoom refused often enough
  is stored as ended and stands as a notice until it is renewed, or that user is connected again
  or disconnected.
- A field added to `EventConference` is drawn on every client that ships rule 2, or it is not
  added.
