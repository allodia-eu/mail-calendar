# Scheduling assistant: cross-platform contract

**Scope.** While a meeting is organised: the busy times of the organiser, the invitees and the
rooms, drawn over the days around the chosen time, whether everyone is free then, and times that
suit. On a desktop and a tablet it is a view of its own; on a phone it is a summary line under the
invitees in the event editor. Both draw one record.

**Principle.** The busy times are the server's, and the picture is the core's. The engine asks the
account's own server (`engine_api::FreeBusy`, `Rooms`); the core decides who is asked, when, over
which days, every row, every block and every suggestion (`SchedulingGrid`,
`MailcalApp::scheduling_snapshot`); a client draws that record, sends what its editor holds
(`Intent::Scheduling`) and words every state from the catalog (`scheduling_*`). Busy times are never
stored on the device: an answer is true at the moment of asking and is kept in memory only while
the editor is open.

## Who can be asked

1. **The account of the calendar chosen in the editor asks**, under the grant it already holds;
   choosing another calendar opens a new session for its account. A person on another server or in
   another tenant can be asked only through their own server, and no client looks across two.

   | Provider | Asks with | Who answers | Rooms listed |
   |---|---|---|---|
   | CalDAV with scheduling (Nextcloud, Stalwart) | the scheduling Outbox (RFC 6638 §5); Nextcloud is asked in whole days | users of the same server; an administrator can switch it off | where the server offers a room search |
   | JMAP | `Principal/getAvailability` | the principals the account can see | the principals of kind location the account can see |
   | Microsoft 365 (work or school) | `getSchedule` | users, groups and rooms of the tenant | `findRooms`, the first 100 |
   | Google | `freeBusy` | calendars whose busy times the person may see | only the rooms in the person's own calendar list |
   | CalDAV without scheduling, IMAP | nothing | | |
   | Personal Microsoft account | nothing (the server refuses it) | | |

   A server that lists no rooms (`NotListed`) still takes a room typed by its address. A room is
   read back as a room from every provider, on a meeting that already has one.
2. **An account that cannot ask says so.** The calendar row says it beforehand
   (`CalendarRow.can_check_availability`, `NotOffered::ServerCannot`); a refusal found only at the
   first question takes its place (`NotOffered::AccountCannot`, a personal Microsoft account). The
   snapshot then has no rows, and the view or strip shows one line from the catalog
   (`scheduling_not_offered_server`, `scheduling_not_offered_account`).

## Rows

3. **One row per person, grouped**: Organiser, Required, Optional, Rooms (`SchedulingGroup`). The
   organiser's row comes from the same server question as the others, so every row tells the same
   truth. An address appears once. A day with 25 hours (the clock going back) is drawn on the wall
   clock like any other, and a period inside the repeated hour keeps its real length.
4. **Unknown is never drawn as free.** A row is **Loading**, **Answered** with its blocks, or
   **Unknown** with a reason a client words: not found on this server, not shared with you, too many
   days to check, no answer from the server. Any time on a shown day outside the window the server
   answered for is a block of **No information** (hatched), never left empty. Only time inside an
   answered window, with no block, is free. This is the rule `is_materialized` follows
   ([`calendar.md`](calendar.md) §4).
5. **Block kinds**: Busy, Tentative, Out of office, Working elsewhere, Unavailable (outside working
   hours or not bookable, as the server folds them in), This meeting (rule 7) and No information.
   Where two periods overlap the stronger is drawn, in this order: Out of office, Busy, This
   meeting, Unavailable, Tentative, Working elsewhere (`BlockKind::strength`). A period of a kind the engine does not name is Busy.
   A legend names every kind a client draws.
6. **Busy times only.** The subject, location or attendees of a busy period are never asked for and
   never shown, and no address, name or server status text reaches the log
   ([`logging.md`](logging.md)); the log holds counts and the account's handle.
7. **Editing an existing meeting**: `Open` carries the time the meeting had when the editor opened
   (`original_start`, `original_end`; none for a new or an all-day event). A busy or tentative
   period of the organiser, an invitee or a room whose span equals it exactly is almost certainly
   the meeting itself, so it is drawn as **This meeting** (`scheduling_block_this_meeting`) and
   not counted as busy by Everyone free or by the suggestions. It stays visible: nothing is hidden.
   A period that differs by a minute is an ordinary busy period.

## When the core asks

8. **The client sends what its editor holds** (`SchedulingIntent`): `Open` with the account,
   calendar and zone when the editor opens, `Update` with the span and the roster on every change,
   `ShowDays` with the days its timeline shows, `ListRooms` when the room list is wanted, `Close`
   when the editor closes. The core waits until the changes stop (`DEBOUNCE`, 300 ms), asks once,
   and drops an answer to an earlier session. A client needs no debounce of its own. Nothing waits on
   a UI thread ([`waiting.md`](waiting.md)); a row being asked is **Loading**, drawn through the
   client's control components and held only after `held_look_after_ms()`. Closing the editor, or
   opening another, stops the asks still to be made; an answer to an earlier session is dropped.
9. **What is asked**: whole days in the editor's zone: the event's days, the seven days after the
   last, and any other days the timeline shows (the event's first day and the next, until the client
   says). One request covers a run of missing days for everybody who lacks them; the engine splits
   it to what the server answers. A day's answer is reused while it is younger than five minutes.
   After that it is **still drawn** until the next ask replaces it, and the next ask is made on the
   next change the editor sends (a new time, person or day), or when the editor opens again; it
   does not run by itself. A client needs nothing for this: a stale answer is the server's last
   word. An ask that failed on the way keeps an answer already held (a failed ask says nothing
   new), and the core asks again by itself after 15 seconds, with no intent needed and no retry
   control to draw; a person who has no answer yet shows the unknown reason "no answer from the
   server" until it succeeds. A client may show up to 31 days at once.

## The chosen time and suggestions

10. **The chosen time is one frame across every row** (`ChosenSpan`). In the full view
    (desktop and tablet) dragging it, or choosing a suggestion, sets the editor's start and end. On a
    phone the time is set by the editor's fields and by the suggestions, and the frame is not
    dragged. A suggestion has the chosen duration.
11. **Everyone free** (`everyone_free`) concerns the required people and the rooms; the organiser
    and optional people do not decide it. It is `Some(false)` as soon as one of them is busy over
    the chosen time, `Some(true)` only when each was answered over all of it and is free, and `None`
    otherwise (loading, unknown, an answer that stops part way through, or nobody to ask). The summary never says everyone is free for
    `None`: it says not everyone could be checked. A period of Working elsewhere or of This
    meeting does not make anyone busy; every other kind does.
12. **Suggested times**: up to five (`SUGGESTION_LIMIT`) of the chosen duration, on 15-minute
    steps, between 08:00 and 18:00 in the editor's zone, on the event's day and on each Monday to
    Friday in the seven days after it, never before now and never the chosen start itself, none
    overlapping another. A time is offered only where every required person and room that was
    answered is free over the whole time. A required person or room whose answer stops part way
    through a time (some of it is No information) blocks that time, because it cannot be called
    free. Only one whose server gave no busy times at all (**Unknown**: not found, not shared, no
    answer) blocks nothing and is counted under the suggestion (`not_checked`), as an optional
    person who cannot be checked is. Nothing is offered while any of them is loading, nor when
    none was answered, nor for an all-day event. Clients say "No time found" only where the core
    says the search found nothing (`no_time_found`): the search ran under those conditions and
    returned no time. Ranked by fewer not checked, then fewer busy
    optional people (`optional_busy`), then earlier.

## Rooms

13. **A room is invited as a room** (iCalendar `CUTYPE=ROOM`, JMAP kind location, Graph resource,
    Google resource), so the server books it where it books rooms, and its busy times are asked
    like a person's. The listing (`MailcalApp::scheduling_rooms`) is read once per session and says
    how complete it is: `Complete`, `VisibleOnly` (the group says other rooms can be typed by their
    address) or `NotListed` (the group says to type an address). A listing that was not offered or
    failed says so, and a failed one is asked again.

## Layout

14. **Desktop and tablet** (macOS, iPadOS, Windows, Linux): a view of the event of its own, opened
    from the event editor: date, start, end and all day along the top, the people on the left with
    an add field, one timeline scrolling sideways across days, the chosen-time frame, the legend and
    the suggestions. On Windows and macOS it is a window of its own (a dialog cannot hold the
    timeline; [`reading-window.md`](reading-window.md) is the precedent), on Linux the editor window
    grows to hold it, on iPad a full-screen view. The timeline **opens on the working day**: the
    core's `opens_at_minutes` (08:00 on the meeting's first day, or an hour before a meeting that
    starts earlier) is at the left edge, and a client scrolls further only when the meeting's end
    would otherwise be out of view. It opens with no field focused (Tab reaches each), the summary
    and suggestions sit directly under the rows, and its date fields are in the app's language.
15. **Phone** (iOS, Android): **one "Find a time" row** under the invitees. It reads as the action
    it is: a calendar-and-clock glyph, the label `scheduling_find_time` in the accent colour, and a
    chevron, with the verdict of rule 11 as a second, smaller line in secondary text
    (`scheduling_everyone_free`, `scheduling_someone_busy`, `scheduling_not_everyone_checked`, or
    `scheduling_loading` while any row loads). It is one button, spoken as the label then the
    verdict, and it is shown only while there is someone besides the organiser to ask. A press opens
    a **sheet** titled `scheduling_find_time` (Android's modal bottom sheet, iOS's sheet with its
    medium and large detents) holding the strip: the event's day around the chosen time, scrolling
    sideways, one row per person, then the legend and the suggestions. Choosing a suggestion sets
    the editor's time and closes the sheet. The editor's form never holds the strip itself.

    Why: on a phone the strip took more of the form than the fields being filled in, for an answer
    that is one line long. Google Calendar's "Find a time" and Outlook for phones put the detail a
    tap away in the same way. A verdict alone ("Not everyone could be checked") does not say that
    a press leads anywhere, so the row names where it leads first.
16. **Quiet drawing, every platform.** The timeline supports the form; it does not outshout it.
    - No block is filled with the accent at full strength. **Busy** is a light fill of the accent
      (about 40%) with a hairline edge in the full accent: the edge is what keeps 3:1 against the
      surface (WCAG 1.4.11). Tentative and Working elsewhere are lighter fills with the same kind of
      edge at lower strength; Out of office is a muted tone of its own; This meeting is an outline
      in the accent.
    - A block is about two thirds of its row's height, centred, with rounded ends, so rows read as
      lanes with gaps between them.
    - The **chosen-time frame** is the accent at about 12% opacity with hairline edges, never a
      heavy border.
    - **No information** (rule 4) is a faint hatch in the text colour at about 15%.
    - An **Unknown** row draws no blocks: its reason, in secondary text, sits in its own lane.
    - A person's name takes what the row can give before the timeline does: on a phone the name
      column is at least a third of the sheet's width, and the reason or address is a second line
      under the name, not a truncated tail of it.

## Per-platform matrix

| Capability | Shared core | macOS | iOS/iPadOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| Rows, block kinds, No information, Loading, unknown reasons, not offered (rules 2 to 9) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Chosen-time frame, Everyone free, suggestions (rules 10 to 12) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Rooms: listing, typed address, invited as a room (rule 13) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| The full view (rule 14) | — | ✅ | ✅ (iPad) | ✅ | — | ✅ |
| The "Find a time" row and its sheet (rule 15) | — | — | ✅ (iPhone) | — | ✅ | — |
| Quiet drawing (rule 16) | — | ✅ | ✅ | ✅ | ✅ | ✅ |

## Enforcement

- `mailcal-viewmodel` scheduling tests: unknown is never free, No information outside the answered
  window, the strength order, Everyone free, the suggestions.
- `mailcal-app` scheduling tests: the debounce and the session guard, staleness and retry, a
  whole-account refusal, rooms invited as rooms, and the logging test.
- Each client's UI test against the showcase dataset: its "Design sync" is organised by the
  showcase account, and its server knows a person whose calendar is not shared
  (`daniel.owusu@northwind.example`) and lists every room.
