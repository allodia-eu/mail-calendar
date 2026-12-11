#!/usr/bin/env bash
# The Linux UI suite's calendar legs: the agenda, the calendar pane, the meeting server, events,
# meetings, answering from the calendar and the invitation card. Sourced by test-linux-ui.sh.

# The calendar screen. A destination toggle that is already on stays on, so this is safe to repeat.
show_calendar() {
  ui_press text=Calendar role=toggle-button
  ui_wait text="New Event" role=button enabled=true timeoutMs=45000
}

# An event's peek (docs/event-editor.md). A saved event replaces its agenda row once the core snapshot arrives,
# and the agent can find the outgoing button just before that replacement, so the press is retried
# against the settled row until the details are on screen.
#
# ⚠️ **The press is inside the retry, not above it.** The row can be replaced between being found
# and being pressed, and the press then fails on a handle that is gone: with it above the loop,
# `set -e` ends the run on the first attempt and the retry never does the one thing it exists for.
open_calendar_event() { # <title>
  for _ in {1..5}; do
    if UI_QUIET=1 ui_press text="$1" role=button &&
      UI_QUIET=1 ui_wait id=event-edit enabled=true timeoutMs=5000; then
      return
    fi
    sleep 1
  done
  die "the event's peek did not open"
}

# New Event's flyout, and from it the editor window through More options, with what was typed
# carried over.
open_new_event_window() { # <title>
  ui_press text="New Event" role=button
  ui_one id=event-flyout
  ui_fill id=event-title under="$UI_H" value="$1"
  # The expand button beside the calendar reads the same; the footer's is the second.
  ui_press text="More options" role=button index=1
  ui_wait id=event-title window="New event"
  [[ "$(ui_value)" == "$1" ]] || die "More options lost the title"
}

# Calendar: the same process changes to the deterministic living-week calendar.
#
# This one switch is driven by a **real pointer**, and it is the suite's only guard on pointer input
# working at all. That input is fragile in a way nothing else here would notice: on a seat with no
# physical pointer it works only while one virtual pointer stays open for the whole gesture, so a
# regression in the tooling would silently leave the Linux client with no way to drive a gesture
# (crates/mailcal-vpointer). No stored coordinate: the agent measures the tab where it is drawn.
#
# `New Event` is what makes this a real assertion rather than a hopeful one. It exists only on the
# calendar, so it cannot be satisfied by the click having missed and the mail view still being up,
# which is how a pointer check quietly becomes a no-op.
leg_calendar() {
  ui_wait text=Calendar role=toggle-button
  local point
  point="$(ui_centre)"
  # shellcheck disable=SC2086
  linux_session_pointer click $point
  ui_wait text="New Event" role=button enabled=true timeoutMs=45000
  # AT-SPI: the seeded NEEDS-ACTION hold, on the surface with no border to dash. An agenda row
  # prints the disclosure instead and says it too (docs/calendar.md §4; the picture is per surface,
  # the spoken label is not), and the spoken half is a screen reader's to check.
  atspi wait --name-substring "$AWAITING_LABEL" --showing --timeout 45
  capture calendar-agenda

  # The calendar pane (docs/calendar-pane.md) stands in the folder pane's column beside the
  # calendar.
  ui_wait id=calendar-pane
  ui_within wait id=calendar-list -- text=alice@test.local

  # A day in the mini month seats the grid: from the agenda, that day opens in Day. The living
  # week's Wednesday, worked out as the seed works it out, holds the Workshop.
  local wednesday
  wednesday="$(date -u -d "-$(($(date -u +%u) - 1)) days +2 days" +%F)"
  ui_press id="mini-day-$wednesday"
  ui_wait type=GtkMenuButton text=Day
  ui_wait textLike=Workshop role=button timeoutMs=45000

  # The calendars are one round trip through the cache the grid draws: the living week is on the
  # default calendar, so unticking it takes the Workshop off the grid and ticking it brings it
  # back.
  local default_calendar="Stalwart Calendar (alice@test.local)"
  ui_press text="$default_calendar" role=checkbox
  ui_gone textLike=Workshop role=button
  ui_press text="$default_calendar" role=checkbox
  ui_wait textLike=Workshop role=button timeoutMs=45000

  # The row's colour, from its context menu: the Menu key's Shift+F10, on the focused row.
  ui_one text="$default_calendar" role=checkbox
  ui focus h="$UI_H"
  # shellcheck disable=SC2046
  linux_session_type $(linux_session_chord_args shift+F10)
  ui_press text=Colour role=button
  ui_press id=calendar-colour-4f5ba6
  eventually grep -Fq '#4f5ba6' "$CORE_PREFERENCES" || die "calendar colour was not persisted"
  ui_one text="$default_calendar" role=checkbox
  ui focus h="$UI_H"
  # shellcheck disable=SC2046
  linux_session_type $(linux_session_chord_args shift+F10)
  ui_press text="Use the server's colour" role=button
  capture calendar-pane

  # Back to the agenda the later legs read.
  ui_press type=GtkMenuButton text=Day
  ui_press text=Agenda role=button
  ui_wait type=GtkMenuButton text=Agenda

  # The agenda leaves a hidden calendar out too, and has it back once it is shown again.
  ui_wait text=Workshop role=button timeoutMs=45000
  ui_press text="$default_calendar" role=checkbox
  ui_gone text=Workshop role=button
  ui_press text="$default_calendar" role=checkbox
  ui_wait text=Workshop role=button timeoutMs=45000

  # Mail takes the column back for the folder tree.
  ui_press text=Mail role=toggle-button
  ui_wait id=message-list
  ui_gone id=calendar-pane
  show_calendar
  ui_wait id=calendar-pane

  open_settings Calendar
  ui_wait text="Default calendar"
  # AT-SPI: the seed gives Alice two writable calendars, and both are offered. Grouped check buttons
  # speak as radio buttons, a lone one as a check box, and the role is what is asked.
  for calendar in "Stalwart Calendar (alice@test.local)" "Work"; do
    atspi wait --name "$calendar" --role "radio button" \
      --within "Settings" --within-role frame --showing --timeout 20
  done
  close_settings
  capture calendar-settings
}

# Settings → Videoconferencing (docs/conferencing.md, rule 13). The field commits on Return and on
# losing focus, never per keystroke: an address the core refuses is said and stored nowhere, and a
# stored one is shown as the core keeps it, which is what makes the editor offer Jitsi.
leg_jitsi() {
  open_settings Videoconferencing
  ui_one text="Jitsi server" type=AdwEntryRow
  local field="$UI_H"
  # Focused first, as a person clicking into it would: the row offers its apply button only then.
  ui focus h="$field"
  ui set-text h="$field" text=meet.example.org activate=true
  ui_wait textLike="starts with https://" role=label
  grep -q '^jitsi_server' "$CORE_PREFERENCES" && die "a refused Jitsi server was stored"
  ui set-text h="$field" text=https://meet.example.org/ activate=true
  eventually grep -q '^jitsi_server = "https://meet.example.org"$' "$CORE_PREFERENCES" ||
    die "the Jitsi server was not stored"
  ui_wait text="Jitsi server" type=AdwEntryRow
  [[ "$(ui_value)" == "https://meet.example.org" ]] ||
    die "the Jitsi field does not show the stored address"
  capture settings-videoconferencing
  close_settings
}

# An event created in the flyout, changed in the editor window and deleted from the window's action
# bar (docs/event-editor.md). The server the jitsi leg stored is what makes the editor offer a
# meeting; a new event has none.
leg_events() {
  show_calendar
  ui_press text="New Event" role=button
  ui_one id=event-flyout
  local flyout="$UI_H"
  ui_fill id=event-title under="$flyout" value="$CALENDAR_CRUD_TITLE"
  ui_wait type=GtkDropDown has='{"text":"None"}' under="$flyout"
  ui_press text=Save role=button under="$flyout"
  ui_wait text="$CALENDAR_CRUD_TITLE" role=button enabled=true timeoutMs=45000
  capture calendar-created

  open_calendar_event "$CALENDAR_CRUD_TITLE"
  ui_press id=event-edit
  ui_wait id=event-window-delete window="Edit event"
  ui_fill id=event-title window="Edit event" value="$CALENDAR_CRUD_TITLE updated"
  # A time the list does not hold, typed: the core reads it, and the field shows it back.
  ui_fill id=event-start-time window="Edit event" value=11:15 submit=true
  ui settle
  ui_wait id=event-start-time window="Edit event"
  [[ "$(ui_value)" == 11:15* ]] || die "the typed start reads '$(ui_value)'"
  ui_press id=event-save window="Edit event"
  ui_wait text="$CALENDAR_CRUD_TITLE updated" role=button enabled=true timeoutMs=45000
  capture calendar-edited

  # Delete on the window's bar asks first, then removes the event.
  open_calendar_event "$CALENDAR_CRUD_TITLE updated"
  ui_press id=event-edit
  ui_press id=event-window-delete window="Edit event"
  ui_wait text="Delete this event?" window="Delete Event"
  ui_press text=Delete role=button window="Delete Event"
  ui_gone text="$CALENDAR_CRUD_TITLE updated" role=button timeoutMs=45000
  capture calendar-deleted
}

# Delete from the peek, which asks first as every one-off delete does.
delete_calendar_event() { # <title>
  open_calendar_event "$1"
  ui_press id=event-delete
  ui_wait text="Delete this event?"
  ui_press text=Delete role=button window="Delete Event"
  ui_gone text="$1" role=button timeoutMs=45000
}

# A meeting, end to end through the organiser's editor (docs/calendar.md, "Organising a meeting").
# The harness calendar is JMAP, whose server sends the invitations, so the list is offered; the
# assertions are on Bob's and Dave's own mailboxes, because a meeting stored on Alice's calendar and
# sent to nobody looks exactly like a working one from her side.
leg_meeting() {
  show_calendar
  open_new_event_window "$MEETING_TITLE"
  ui_wait text=Attendees
  for invitee in bob@test.local dave@test.local; do
    ui_fill id=event-invitee value="$invitee"
    ui_press text=Invite role=button
    ui_wait text="Remove $invitee" role=button
  done
  # Alice's own address adds nobody, and says why, rather than being dropped in silence.
  ui_fill id=event-invitee value=alice@test.local
  ui_press text=Invite role=button
  ui_wait text="That’s you: you attend as the organiser."
  ui_fill id=event-invitee value=""
  capture calendar-meeting-editor
  ui_press id=event-save window="New event"
  ui_wait text="$MEETING_TITLE" role=button enabled=true timeoutMs=45000
  wait_for_scheduling_mail bob@test.local "$MEETING_TITLE"
  wait_for_scheduling_mail dave@test.local "$MEETING_TITLE"

  # The organiser's edit: the roster opens with both, and taking Dave off cancels his invitation.
  open_calendar_event "$MEETING_TITLE"
  ui_press id=event-edit
  ui_wait textLike=Organiser window="Edit event"
  ui_press text="Remove dave@test.local" role=button
  ui_gone text="Remove dave@test.local" role=button
  ui_press id=event-save window="Edit event"
  wait_for_scheduling_mail dave@test.local "Cancelled: $MEETING_TITLE"

  # Deleting the meeting tells whoever is still on it.
  delete_calendar_event "$MEETING_TITLE"
  wait_for_scheduling_mail bob@test.local "Cancelled: $MEETING_TITLE"
}

# An invitee answers from the event in her calendar, not only from the invitation email
# (docs/calendar.md, "Answering from the calendar"). Bob's own mailbox is the assertion: the answer
# a calendar stores and tells nobody about looks the same from Alice's side. The buttons' spoken
# descriptions are the invitations leg's to assert; here they only act.
leg_answer() {
  # Bob's invitation reaches Alice's calendar once the harness's scheduler has delivered it, which
  # can be after the calendar was last read; showing the calendar again reads it again.
  for _ in {1..6}; do
    ui_press text=Mail role=toggle-button
    show_calendar
    UI_QUIET=1 ui_wait text="$ANSWER_TITLE" role=button timeoutMs=5000 && break
  done
  open_calendar_event "$ANSWER_TITLE"
  ui_wait text="You haven't answered yet"
  ui_press text=Maybe role=button window="$ANSWER_TITLE"
  wait_for_scheduling_mail bob@test.local "Tentative: $ANSWER_TITLE"
  # The detail stays open and says what the server now holds.
  ui_wait text="You answered tentatively" timeoutMs=45000
  # A decline asks first, because the meeting then leaves the calendar, and the detail with it.
  ui_press text=Decline role=button window="$ANSWER_TITLE" enabled=true
  ui_one type=AdwAlertDialog text="Decline this meeting?"
  ui_press under="$UI_H" text=Decline role=button
  wait_for_scheduling_mail bob@test.local "Declined: $ANSWER_TITLE"
  ui_gone text="$ANSWER_TITLE" role=button timeoutMs=45000
}

# Meeting invitations. This leg runs AFTER the calendar leg on purpose: the card withholds its day
# preview until the calendar has actually been read (`conflicts_known`), and "we have not looked" is
# a different fact from "nothing else then"; so a run that asked before the agenda had events would
# assert the cold-start card and never see the rule. The agenda proves the read happened.
leg_invitations() {
  open_mail_message "$INVITE_SUBJECT"
  ui_wait text="Meeting invitation" timeoutMs=45000
  # AT-SPI: the two-condition gate passing, as three buttons that each say what they act on; three
  # bare verbs read out of context tell a screen-reader user nothing about which invitation they
  # belong to (docs/invitations.md). The qualifier is the DESCRIPTION and it has to be: a GtkButton
  # with a label is `labelled-by` that label, and a relation beats an explicit accessible label, so
  # an assertion on the name alone would pass over a button announcing a bare "Accept".
  atspi wait --name "Accept" --role "push button" \
    --description "Accept this invitation" --enabled --showing --timeout 20
  atspi wait --name "Maybe" --role "push button" \
    --description "Answer maybe to this invitation" --enabled --showing --timeout 20
  atspi wait --name "Decline" --role "push button" \
    --description "Decline this invitation" --enabled --showing --timeout 20
  # The iMIP body part is not a file: a card and NO attachment row. The published .ics below is the
  # other half of that contrast.
  ui_gone text=Attachments
  # The count in words, then the picture; docs/calendar.md §4: a grid the user has to read carefully
  # is not a disclosure. The Monday invitation lands in the review/triage overlap.
  ui_wait text="Around this meeting"
  # AT-SPI: the meeting itself, drawn on that preview as a hold and SAYING so. A dashed border is
  # invisible to a screen reader, and GTK exposes no getter for an accessible label (AGENTS.md).
  atspi wait --name-substring "$AWAITING_LABEL" --showing --timeout 20
  capture invitation-card

  # The published .ics, and the contrast the seed exists for: same media type, dispositioned as a
  # file, METHOD:PUBLISH, no ATTENDEE. No card, and the chip stays. Attendee-matching alone is not
  # the gate; nobody is waiting on a reply to this one.
  open_mail_message "$PUBLISH_SUBJECT"
  ui_wait text=Attachments timeoutMs=45000
  ui_gone text="Meeting invitation"
  capture invitation-published

  # The weekend invitation is the fixture that makes the preview rule able to FAIL. Its day is
  # deliberately empty, so under the rule this replaced ("open only when the count is non-zero") the
  # disclosure would be shut; a suite that only ever saw the conflicted Monday would pass under
  # both. Whenever the calendar was read, the grid is open.
  open_mail_message "$FREE_DAY_SUBJECT"
  ui_wait text="Meeting invitation" timeoutMs=45000
  ui_wait text="Around this meeting"
  # AT-SPI, for the reason above.
  atspi wait --name-substring "$AWAITING_LABEL" --showing --timeout 20
  capture invitation-free-day
  search_for ""
}

# The scheduling assistant's chosen-time frame, dragged with a **real pointer** on the showcase
# (docs/scheduling-assistant.md, rule 10). A press beside the frame is refused and must leave the
# app running and the time where it was; the frame dragged by its own width must start where it
# ended, with the strip holding still under the pointer. Save waits on a title, and the bar's item
# goes back to the form. Measured where the frame is drawn: the
# strip has a node over it, so no coordinate is stored. The twins are
# clients/windows/Mailcal.UiTests/Suites/SchedulingAssistantTests.cs and
# clients/apple/UITests/SchedulingAssistantTests.swift.
leg_scheduling() {
  stop_app
  MAILCAL_SHOWCASE=1 MAILCAL_SHOWCASE_SCREEN=calendar launch_app "" "$ARTIFACT_DIR/scheduling"
  app_ready
  ui_wait text="New Event" role=button timeoutMs=60000
  open_new_event_window ""
  ui_press id=scheduling-assistant
  # Measured once the strip has scrolled the chosen time into view.
  ui settle
  ui_wait id=scheduling-chosen
  local before number='([0-9]+)(\.[0-9]+)?'
  before="$(ui_first_text)" || die "the chosen time has no text"
  [[ "$UI_REPLY" =~ \"bounds\":\ \[$number,\ $number,\ $number,\ $number\] ]] ||
    die "the chosen time has no bounds: $UI_REPLY"
  local width="${BASH_REMATCH[5]}" x y
  read -r x y < <(ui_centre "Scheduling assistant")
  info "the frame '$before' is ${width} px wide, centred at $x,$y"
  capture scheduling-before

  # Beside the frame: refused, and nothing moves.
  linux_session_pointer drag "$((x + 2 * width))" "$y" "$((x + 3 * width))" "$y"
  ui settle
  ui_wait id=scheduling-chosen text="$before"

  # On the frame: by its own width, so the new start is the old end.
  linux_session_pointer drag "$x" "$y" "$((x + width))" "$y"
  ui settle
  [[ "$before" =~ ([0-9]{1,2}:[0-9]{2})$ ]] || die "the chosen time reads '$before'"
  local end="${BASH_REMATCH[1]}"
  ui_gone id=scheduling-chosen text="$before"
  ui_wait id=scheduling-chosen
  local after
  after="$(ui_first_text)" || die "the chosen time has no text"
  [[ "$after" == "$end"* ]] || die "the frame moved to '$after', not to start at $end"
  capture scheduling-dragged

  # No title: the bar's Save waits, and the assistant's own item goes back to the form.
  ui_wait id=event-save enabled=false
  ui_press id=scheduling-assistant
  ui_gone id=scheduling-chosen
  ui_wait id=event-title
  capture scheduling-back-to-form
  # The drag moved the time, so Discard asks before it loses that.
  ui_press id=event-discard
  ui_wait text="Discard changes?"
  ui_press text=Discard role=button window="Discard changes?"
  ui_gone id=event-save
}
