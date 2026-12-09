// The scheduling strip's decisions, tested without composing a screen: the geometry that turns the
// core's (day, minute) into pixels, which days are asked about, what the editor sends and how a
// room joins the roster.
package eu.allodia.mailcal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.mailcal_bindings.InviteeCheck
import uniffi.mailcal_bindings.MeetingInvitee
import uniffi.mailcal_bindings.MeetingInviteeKind
import uniffi.mailcal_bindings.MeetingInviteeRole
import uniffi.mailcal_bindings.SchedulingChosen
import uniffi.mailcal_bindings.SchedulingGroup
import uniffi.mailcal_bindings.SchedulingIntent
import uniffi.mailcal_bindings.SchedulingRoom
import uniffi.mailcal_bindings.SchedulingRooms
import uniffi.mailcal_bindings.SchedulingRoomsCoverage
import uniffi.mailcal_bindings.SchedulingRoomsState
import uniffi.mailcal_bindings.SchedulingRowState
import uniffi.mailcal_bindings.SchedulingUnknownReason

class SchedulingModelTest {
    private val geometry = SchedulingGeometry(pxPerHour = 60f)

    @Test
    fun a_day_and_minute_land_at_pixels_per_hour_along_the_laid_out_days() {
        assertEquals(0f, geometry.x(0, 0), 0f)
        assertEquals(600f, geometry.x(0, 600), 0f)
        assertEquals(1440f + 30f, geometry.x(1, 30), 0f)
        assertEquals(2880f, geometry.width(2), 0f)
    }

    @Test
    fun a_day_before_the_first_is_drawn_at_the_start() {
        assertEquals(0f, geometry.x(-1, 600), 0f)
    }

    @Test
    fun the_strip_opens_an_hour_and_a_half_before_the_chosen_time_and_keeps_it_in_view() {
        val chosen = SchedulingChosen(0, 600u, 0, 660u)
        assertEquals(600 - 90, geometry.scrollFor(chosen))
        assertTrue(geometry.isVisible(chosen, scroll = 510, viewport = 300))
        assertFalse(geometry.isVisible(chosen, scroll = 0, viewport = 300))
        assertEquals(0, geometry.scrollFor(SchedulingChosen(0, 30u, 0, 90u)))
    }

    @Test
    fun the_last_visible_day_is_the_one_under_the_right_edge() {
        assertEquals(0, geometry.lastVisibleDay(scroll = 0, viewport = 300))
        assertEquals(1, geometry.lastVisibleDay(scroll = 1300, viewport = 300))
        assertEquals(0, geometry.lastVisibleDay(scroll = 1140, viewport = 300))
    }

    @Test
    fun reaching_the_last_day_shown_asks_for_one_more_up_to_a_month() {
        val window = DayWindow()
        assertNull(window.scrolled("2026-08-03", days = 2, lastVisible = 0))
        assertEquals(SchedulingIntent.ShowDays("2026-08-03", 3u), window.scrolled("2026-08-03", 2, 1))
        assertNull(window.scrolled("2026-08-03", MAX_SHOWN_DAYS, MAX_SHOWN_DAYS - 1))
    }

    @Test
    fun the_event_moving_to_another_day_asks_for_that_day_and_the_next() {
        val window = DayWindow()
        assertNull(window.eventDayChanged("2026-08-03"))
        assertNull(window.eventDayChanged("2026-08-03"))
        assertEquals(SchedulingIntent.ShowDays("2026-08-05", 2u), window.eventDayChanged("2026-08-05"))
    }

    @Test
    fun a_strip_is_opened_only_on_a_calendar_that_can_be_asked_and_invites() {
        assertNotNull(schedulingEditor().schedulingOpen())
        assertNull(schedulingEditor(canCheck = false).schedulingOpen())
        assertNull(schedulingEditor(canInvite = false).schedulingOpen())
    }

    @Test
    fun open_carries_the_account_calendar_and_zone() {
        val open = requireNotNull(schedulingEditor().schedulingOpen())
        assertEquals("acct", open.account)
        assertEquals("work", open.calendar)
        assertEquals("Europe/Amsterdam", open.zone)
        assertNull(open.originalStart)
        assertNull(open.originalEnd)
    }

    @Test
    fun update_carries_the_span_as_it_would_be_saved_and_everyone_invited_rooms_included() {
        val editor = schedulingEditor()
        editor.roster.fieldChanged("grace@example.org")
        editor.roster.takeTyped()
        editor.roster.roomFieldChanged("room1@example.org")
        assertTrue(editor.roster.takeTypedRoom())

        val update = editor.schedulingUpdate()
        assertEquals("2026-08-03T10:00:00", update.start)
        assertEquals("2026-08-03T11:00:00", update.end)
        assertFalse(update.allDay)
        assertEquals(
            listOf(
                MeetingInvitee(null, "grace@example.org", MeetingInviteeRole.REQUIRED),
                MeetingInvitee(null, "room1@example.org", MeetingInviteeRole.REQUIRED, MeetingInviteeKind.ROOM),
            ),
            update.people,
        )
    }

    @Test
    fun an_all_day_update_sends_the_days_with_an_exclusive_end() {
        val editor = schedulingEditor()
        editor.allDay = true
        val update = editor.schedulingUpdate()
        assertEquals("2026-08-03", update.start)
        assertEquals("2026-08-04", update.end)
        assertTrue(update.allDay)
    }

    @Test
    fun a_suggestion_moves_start_and_end_together_and_keeps_the_duration() {
        val editor = schedulingEditor()
        editor.applySuggestion(suggestion("2026-08-05T13:30:00", "2026-08-05T14:30:00"))
        val update = editor.schedulingUpdate()
        assertEquals("2026-08-05T13:30:00", update.start)
        assertEquals("2026-08-05T14:30:00", update.end)
    }

    @Test
    fun a_room_joins_the_roster_as_a_room_and_is_refused_like_a_person() {
        val roster = schedulingEditor().roster
        assertTrue(roster.addRoom("room1@example.org", "Boardroom"))
        assertEquals(
            MeetingInvitee("Boardroom", "room1@example.org", MeetingInviteeRole.REQUIRED, MeetingInviteeKind.ROOM),
            roster.invitees.single(),
        )
        assertFalse(roster.addRoom("ROOM1@example.org"))
        assertEquals(InviteeCheck.AlreadyInvited, roster.roomRefusal)
        assertNull(roster.refusal)
        roster.roomFieldChanged("nowhere")
        assertFalse(roster.takeTypedRoom())
        assertEquals(InviteeCheck.NotAnAddress, roster.roomRefusal)
        assertEquals("nowhere", roster.roomField)
        roster.roomFieldChanged("")
        assertTrue(roster.takeTypedRoom())
    }

    @Test
    fun rows_are_grouped_under_a_heading_each_in_the_cores_order() {
        val rows = listOf(
            schedulingRow("me@example.org", "Me", SchedulingGroup.ORGANISER, answered()),
            schedulingRow("a@example.org", "Ada", SchedulingGroup.REQUIRED, answered()),
            schedulingRow("b@example.org", "Bob", SchedulingGroup.REQUIRED, loading),
            schedulingRow("r@example.org", "Room", SchedulingGroup.ROOMS, answered()),
        )
        val items = stripItems(rows)
        assertEquals(
            listOf(
                StripItem.Heading(SchedulingGroup.ORGANISER), StripItem.Person(rows[0]),
                StripItem.Heading(SchedulingGroup.REQUIRED), StripItem.Person(rows[1]), StripItem.Person(rows[2]),
                StripItem.Heading(SchedulingGroup.ROOMS), StripItem.Person(rows[3]),
            ),
            items,
        )
    }

    @Test
    fun the_listing_offers_rooms_that_suit_what_is_typed_and_are_not_invited() {
        val rooms = listOf(
            SchedulingRoom("board@example.org", "Boardroom", 12u),
            SchedulingRoom("blue@example.org", "Blue room", null),
            SchedulingRoom("lab@example.org", null, null),
        )
        assertEquals(3, roomMatches(rooms, "", emptyList()).size)
        assertEquals(listOf("blue@example.org"), roomMatches(rooms, "BLUE", emptyList()).map { it.address })
        assertEquals(listOf("lab@example.org"), roomMatches(rooms, "lab@", emptyList()).map { it.address })
        assertEquals(
            listOf("blue@example.org", "lab@example.org"),
            roomMatches(rooms, "", listOf("BOARD@example.org")).map { it.address },
        )
    }

    @Test
    fun the_listing_says_how_complete_it_is() {
        fun note(state: SchedulingRoomsState, coverage: SchedulingRoomsCoverage) =
            roomsNote(SchedulingRooms(state, emptyList(), coverage))
        assertNull(note(SchedulingRoomsState.NOT_ASKED, SchedulingRoomsCoverage.COMPLETE))
        assertEquals(RoomsNote.LOADING, note(SchedulingRoomsState.LOADING, SchedulingRoomsCoverage.COMPLETE))
        assertEquals(RoomsNote.FAILED, note(SchedulingRoomsState.FAILED, SchedulingRoomsCoverage.COMPLETE))
        assertEquals(RoomsNote.NOT_LISTED, note(SchedulingRoomsState.NOT_OFFERED, SchedulingRoomsCoverage.NOT_LISTED))
        assertEquals(RoomsNote.VISIBLE_ONLY, note(SchedulingRoomsState.LISTED, SchedulingRoomsCoverage.VISIBLE_ONLY))
        assertEquals(RoomsNote.NONE, note(SchedulingRoomsState.NOT_OFFERED, SchedulingRoomsCoverage.COMPLETE))
        assertNull(note(SchedulingRoomsState.LISTED, SchedulingRoomsCoverage.COMPLETE))
    }

    @Test
    fun a_pull_after_the_editor_closed_is_dropped() {
        val state = SchedulingState()
        state.apply(state.session, snapshotOf(emptyList()), NO_ROOMS)
        assertNull(state.snapshot)
        state.send(SchedulingIntent.Open("a", "c", "UTC"))
        state.apply(state.session, snapshotOf(emptyList()), NO_ROOMS)
        assertNotNull(state.snapshot)
        state.send(SchedulingIntent.Close)
        assertNull(state.snapshot)
        state.apply(state.session, snapshotOf(emptyList()), NO_ROOMS)
        assertNull(state.snapshot)
    }

    @Test
    fun an_unknown_row_is_hatched_as_no_information_and_a_loading_row_faintly_so() {
        assertEquals(RowFill.NO_INFORMATION, rowFill(SchedulingRowState.Unknown(SchedulingUnknownReason.NOT_FOUND)))
        assertEquals(RowFill.NO_INFORMATION, rowFill(SchedulingRowState.Unknown(SchedulingUnknownReason.NOT_ANSWERED)))
        assertEquals(RowFill.NO_INFORMATION_FAINT, rowFill(loading))
        assertEquals(RowFill.NONE, rowFill(answered()))
        assertTrue(RowFill.NO_INFORMATION_FAINT.alpha < RowFill.NO_INFORMATION.alpha)
    }

    @Test
    fun a_room_shows_a_room_glyph_and_a_person_shows_initials() {
        val room = schedulingRow("board@example.org", "Boardroom", SchedulingGroup.ROOMS, answered())
        val person = schedulingRow("bob@example.org", "Bob", SchedulingGroup.OPTIONAL, answered())
        assertTrue(room.showsRoomGlyph())
        assertFalse(person.showsRoomGlyph())
    }

    @Test
    fun the_chosen_time_is_followed_once_per_change_and_never_after_the_user_scrolled() {
        val follow = ChosenFollow(geometry)
        val chosen = SchedulingChosen(0, 600u, 0, 660u)
        assertNull(follow.target(chosen, scroll = 0, viewport = 0))
        assertEquals(510, follow.target(chosen, scroll = 0, viewport = 300))
        // The window grew or the user scrolled: the same chosen time pulls nobody back.
        assertNull(follow.target(chosen, scroll = 2000, viewport = 300))
        // A span wider than the viewport is followed once, not on every key change.
        val wide = SchedulingChosen(0, 600u, 0, 1000u)
        assertEquals(510, follow.target(wide, scroll = 0, viewport = 300))
        assertNull(follow.target(wide, scroll = 0, viewport = 300))
        // A new time already in view is left alone.
        assertNull(follow.target(SchedulingChosen(0, 600u, 0, 660u), scroll = 510, viewport = 300))
    }

    @Test
    fun the_strip_heights_grow_with_the_font_and_never_shrink_below_the_base() {
        assertEquals(48f, StripSizes(1f).row.value, 0f)
        assertEquals(96f, StripSizes(2f).row.value, 0f)
        assertEquals(24f, StripSizes(0.85f).heading.value, 0f)
        assertEquals(72f, StripSizes(2f).header.value, 0f)
    }

    @Test
    fun a_pull_queued_for_an_earlier_session_is_dropped_by_the_next_editor() {
        val state = SchedulingState()
        state.send(SchedulingIntent.Open("a", "c", "UTC"))
        val earlier = state.session
        state.send(SchedulingIntent.Close)
        state.send(SchedulingIntent.Open("a", "c", "UTC"))
        state.apply(earlier, snapshotOf(emptyList()), NO_ROOMS)
        assertNull(state.snapshot)
        state.apply(state.session, snapshotOf(emptyList()), NO_ROOMS)
        assertNotNull(state.snapshot)
    }

    @Test
    fun people_on_the_meeting_with_no_role_still_get_a_row() {
        val detail = uniffi.mailcal_bindings.EventDetail(
            account = "acct", key = "k", calendar = "work", title = "Planning", allDay = false,
            timezone = "Europe/Amsterdam", start = "2026-08-03T10:00:00", end = "2026-08-03T11:00:00",
            location = null, notes = null, reminderMinutes = null, recurrence = null, repeatSummary = null,
            repeatDraft = null, isRecurring = false, canWrite = true, canEditInvitees = true, myAnswer = null,
            occurrenceStart = "",
            attendees = listOf(
                attendee("me@example.org", null, organizer = true),
                attendee("grace@example.org", MeetingInviteeRole.REQUIRED),
                attendee("chair@example.org", null),
            ),
        )
        val editor = EventEditorState.edit(detail, "Work", canCheckAvailability = true,
            inviteePatchOf = { _, _ -> null }, inviteeCheckOf = schedulingCheck)
        assertEquals(
            listOf("grace@example.org", "chair@example.org"),
            editor.schedulingUpdate().people.map { it.email },
        )
        assertEquals("2026-08-03T10:00:00", editor.schedulingOpen()?.originalStart)
    }

    private fun attendee(email: String, role: MeetingInviteeRole?, organizer: Boolean = false) =
        uniffi.mailcal_bindings.EventAttendee(
            name = "", email = email, isOrganizer = organizer, role = role,
            response = uniffi.mailcal_bindings.ResponseStatus.NEEDS_ACTION,
        )
}
