// The scheduling strip as drawn in the event editor: what it sends the core as the editor opens and
// changes, what it says for each row and state, and that a suggestion sets the time. The decisions
// behind it are in SchedulingModelTest; this holds that the screen shows them.
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertContentDescriptionContains
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.GridDay
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ApplicationProvider
import java.time.LocalTime
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import uniffi.mailcal_bindings.MeetingInviteeKind
import uniffi.mailcal_bindings.NewEventCalendars
import uniffi.mailcal_bindings.SchedulingBlockKind
import uniffi.mailcal_bindings.SchedulingGroup
import uniffi.mailcal_bindings.SchedulingIntent
import uniffi.mailcal_bindings.SchedulingNotOffered
import uniffi.mailcal_bindings.SchedulingRoom
import uniffi.mailcal_bindings.SchedulingRooms
import uniffi.mailcal_bindings.SchedulingRoomsCoverage
import uniffi.mailcal_bindings.SchedulingRoomsState
import uniffi.mailcal_bindings.SchedulingUnknownReason
import uniffi.mailcal_bindings.SchedulingRowState

@RunWith(RobolectricTestRunner::class)
@Config(qualifiers = "w360dp-h900dp")
class SchedulingStripScreenTest {
    @get:Rule val compose = createComposeRule()

    private val ctx: android.content.Context = ApplicationProvider.getApplicationContext()

    private fun screen(editor: EventEditorState, host: SchedulingHost?) {
        compose.setContent {
            EventEditorScreen(
                editor = editor,
                calendars = emptyList(),
                newEventCalendars = NewEventCalendars(emptyList(), named = false),
                onCancel = {},
                onCreate = {},
                onUpdate = {},
                warningFor = { null },
                scheduling = host,
            )
        }
        compose.waitForIdle()
    }

    private fun openSheet() {
        compose.onNodeWithTag("scheduling-summary").performScrollTo().performClick()
        compose.waitForIdle()
    }

    private val rows = listOf(
        schedulingRow("me@example.org", "Me", SchedulingGroup.ORGANISER, answered(block(0, 540, 600))),
        schedulingRow(
            "grace@example.org", "Grace", SchedulingGroup.REQUIRED,
            answered(block(0, 630, 690, SchedulingBlockKind.TENTATIVE), block(0, 0, 420, SchedulingBlockKind.NO_INFORMATION)),
        ),
        schedulingRow("ada@example.org", "Ada", SchedulingGroup.OPTIONAL, loading),
        schedulingRow(
            "ghost@example.org", "Ghost", SchedulingGroup.REQUIRED,
            SchedulingRowState.Unknown(SchedulingUnknownReason.NOT_FOUND),
        ),
    )

    @Test
    fun the_editor_opens_the_session_and_sends_what_it_holds_in_that_order() {
        val host = FakeSchedulingHost()
        val editor = schedulingEditor()
        screen(editor, host)

        val open = host.sent.first() as SchedulingIntent.Open
        assertEquals("acct", open.account)
        assertEquals("work", open.calendar)
        val update = host.sent[1] as SchedulingIntent.Update
        assertEquals("2026-08-03T10:00:00", update.start)

        editor.startTime = LocalTime.of(13, 0)
        compose.waitForIdle()
        assertEquals("2026-08-03T13:00:00", (host.sent.last() as SchedulingIntent.Update).start)
    }

    @Test
    fun a_calendar_that_cannot_be_asked_says_so_in_one_line_and_sends_nothing() {
        val host = FakeSchedulingHost()
        screen(schedulingEditor(canCheck = false), host)

        compose.onNodeWithText(L10n.scheduling_not_offered_server(ctx)).assertExists()
        compose.onAllNodesWithTag("scheduling-strip").assertCountEquals(0)
        assertTrue(host.sent.none { it is SchedulingIntent.Open || it is SchedulingIntent.Update })
    }

    @Test
    fun an_account_found_unable_to_answer_replaces_the_strip_with_its_line() {
        val host = FakeSchedulingHost()
        screen(schedulingEditor(), host)
        host.snapshot = snapshotOf(emptyList()).copy(notOffered = SchedulingNotOffered.ACCOUNT_CANNOT)
        compose.waitForIdle()

        compose.onNodeWithText(L10n.scheduling_not_offered_account(ctx)).assertExists()
        compose.onAllNodesWithTag("scheduling-strip").assertCountEquals(0)
    }

    @Test
    fun every_row_says_who_and_what_is_known_and_an_unknown_one_says_why_in_words() {
        val host = FakeSchedulingHost()
        screen(schedulingEditor(), host)
        host.snapshot = snapshotOf(rows, everyoneFree = null)
        compose.waitForIdle()
        openSheet()

        compose.onNodeWithTag("scheduling-row-grace@example.org").performScrollTo()
        compose.onNodeWithTag("scheduling-row-grace@example.org")
            .assertContentDescriptionContains("Grace", substring = true)
            .assertContentDescriptionContains(L10n.scheduling_block_tentative(ctx), substring = true)
            .assertContentDescriptionContains(L10n.scheduling_block_no_information(ctx), substring = true)
        compose.onNodeWithTag("scheduling-row-ghost@example.org")
            .assertContentDescriptionContains(L10n.scheduling_unknown_not_found(ctx), substring = true)
        compose.onNodeWithText(L10n.scheduling_unknown_not_found(ctx), useUnmergedTree = true).assertExists()
        compose.onNodeWithTag("scheduling-row-ada@example.org")
            .assertContentDescriptionContains(L10n.scheduling_loading(ctx), substring = true)
        compose.onNodeWithText(L10n.scheduling_group_organiser(ctx)).assertExists()
    }

    @Test
    fun an_unknown_row_draws_its_reason_in_its_lane_and_no_blocks() {
        val host = FakeSchedulingHost()
        screen(schedulingEditor(), host)
        host.snapshot = snapshotOf(
            listOf(
                schedulingRow("me@example.org", "Me", SchedulingGroup.ORGANISER, answered()),
                schedulingRow(
                    "ghost@example.org", "Ghost", SchedulingGroup.REQUIRED,
                    SchedulingRowState.Unknown(SchedulingUnknownReason.NOT_PERMITTED),
                ),
            ),
            everyoneFree = null,
        )
        compose.waitForIdle()
        openSheet()

        compose.onNodeWithTag("scheduling-unknown-lane", useUnmergedTree = true).assertExists()
        compose.onNodeWithText(L10n.scheduling_unknown_not_permitted(ctx), useUnmergedTree = true).assertExists()
        assertEquals(RowFill.NONE, rowFill(SchedulingRowState.Unknown(SchedulingUnknownReason.NOT_PERMITTED)))
        // The name column says who, with the address as a second line.
        compose.onNodeWithText("ghost@example.org", useUnmergedTree = true).assertExists()
    }

    @Test
    fun a_row_being_asked_shows_progress_through_the_control_components() {
        val host = FakeSchedulingHost()
        screen(schedulingEditor(), host)
        host.snapshot = snapshotOf(rows)
        compose.waitForIdle()
        openSheet()

        compose.onAllNodesWithTag("scheduling-row-ada@example.org-running", useUnmergedTree = true)
            .assertCountEquals(1)
        compose.onAllNodesWithTag("scheduling-row-grace@example.org-running", useUnmergedTree = true)
            .assertCountEquals(0)
    }

    @Test
    fun the_summary_line_shows_each_verdict() {
        val host = FakeSchedulingHost()
        screen(schedulingEditor(), host)
        val settled = rows.take(2)
        val cases = listOf(
            snapshotOf(settled, everyoneFree = true) to L10n.scheduling_everyone_free(ctx),
            snapshotOf(settled, everyoneFree = false) to L10n.scheduling_someone_busy(ctx),
            snapshotOf(settled, everyoneFree = null) to L10n.scheduling_not_everyone_checked(ctx),
            snapshotOf(rows, everyoneFree = null) to L10n.scheduling_loading(ctx),
        )
        cases.forEach { (snapshot, words) ->
            host.snapshot = snapshot
            compose.waitForIdle()
            compose.onNodeWithTag("scheduling-summary").assertTextEquals(L10n.scheduling_find_time(ctx), words)
        }
        compose.onAllNodesWithTag("scheduling-strip").assertCountEquals(0)
    }

    @Test
    fun the_find_a_time_row_is_one_button_of_at_least_48dp_spoken_as_label_then_verdict() {
        val host = FakeSchedulingHost()
        screen(schedulingEditor(), host)
        host.snapshot = snapshotOf(rows.take(2))
        compose.waitForIdle()

        val line = compose.onNodeWithTag("scheduling-summary").performScrollTo().assertHeightIsAtLeast(48.dp)
        val config = line.fetchSemanticsNode().config
        assertEquals(
            listOf(L10n.scheduling_find_time(ctx), L10n.scheduling_everyone_free(ctx)),
            config[SemanticsProperties.Text].map { it.text },
        )
        assertTrue(SemanticsActions.OnClick in config)
        assertEquals(Role.Button, config[SemanticsProperties.Role])
        compose.onNodeWithTag("form-icon-find-time", useUnmergedTree = true).assertExists()
    }

    @Test
    fun every_section_of_the_editor_has_its_leading_icon_in_one_column() {
        screen(schedulingEditor(), FakeSchedulingHost())

        val tags = listOf("schedule", "calendar", "location", "notes", "reminder", "repeat", "invitees", "rooms")
        val lefts = tags.map { tag ->
            val icon = compose.onNodeWithTag("form-icon-$tag", useUnmergedTree = true).performScrollTo().assertExists()
            assertTrue(
                "$tag is decorative",
                SemanticsProperties.ContentDescription !in icon.fetchSemanticsNode().config,
            )
            icon.fetchSemanticsNode().positionInRoot.x
        }
        assertEquals("one icon column: $lefts", 1, lefts.toSet().size)
        compose.onAllNodesWithTag("form-icon-title", useUnmergedTree = true).assertCountEquals(0)
        // The content starts past the column, at the same place in every section.
        val contentLeft = compose.onNodeWithTag("event-title", useUnmergedTree = true).fetchSemanticsNode().positionInRoot.x
        assertTrue(contentLeft > lefts.first())
    }

    @Test
    fun a_calendar_that_cannot_invite_keeps_its_note_in_the_content_column() {
        screen(schedulingEditor(canInvite = false), FakeSchedulingHost())

        val note = compose.onNodeWithText(L10n.event_invitees_unavailable(ctx)).performScrollTo()
        val icon = compose.onNodeWithTag("form-icon-schedule", useUnmergedTree = true)
        assertTrue(note.fetchSemanticsNode().positionInRoot.x > icon.fetchSemanticsNode().positionInRoot.x)
    }

    @Test
    fun the_event_moving_to_another_day_asks_for_it_with_the_sheet_closed() {
        val host = FakeSchedulingHost()
        val editor = schedulingEditor()
        screen(editor, host)
        host.snapshot = snapshotOf(rows)
        compose.waitForIdle()

        editor.startDate = java.time.LocalDate.of(2026, 8, 5)
        compose.waitForIdle()
        assertEquals(SchedulingIntent.ShowDays("2026-08-05", 2u), host.sent.last { it is SchedulingIntent.ShowDays })
        compose.onAllNodesWithTag("scheduling-strip").assertCountEquals(0)

        host.snapshot = snapshotOf(rows).copy(days = listOf(GridDay("2026-08-05"), GridDay("2026-08-06")))
        compose.waitForIdle()
        val sent = host.sent.size
        openSheet()
        compose.onNodeWithTag("scheduling-strip").assertExists()
        // A sheet opened later asks for nothing more: the window already knows the day.
        assertEquals(sent, host.sent.size)
    }

    @Test
    fun the_summary_line_is_absent_with_only_the_organiser() {
        val host = FakeSchedulingHost()
        screen(schedulingEditor(), host)
        host.snapshot = snapshotOf(rows.take(1))
        compose.waitForIdle()

        compose.onAllNodesWithTag("scheduling-summary").assertCountEquals(0)
    }

    @Test
    fun a_press_opens_the_sheet_with_the_strip_and_the_legend_names_what_is_drawn() {
        val host = FakeSchedulingHost()
        screen(schedulingEditor(), host)
        host.snapshot = snapshotOf(rows, everyoneFree = false)
        compose.waitForIdle()
        compose.onAllNodesWithTag("scheduling-sheet").assertCountEquals(0)
        openSheet()

        compose.onNodeWithTag("scheduling-sheet").assertExists()
        compose.onNodeWithTag("scheduling-sheet-title").assertTextEquals(L10n.scheduling_find_time(ctx))
        compose.onNodeWithTag("scheduling-strip").assertExists()
        compose.onNodeWithTag("scheduling-legend").assertExists()
        compose.onNodeWithText(L10n.scheduling_block_busy(ctx)).assertExists()
        compose.onNodeWithText(L10n.scheduling_block_no_information(ctx)).assertExists()
    }

    @Test
    fun no_time_found_is_said_only_where_the_core_says_so() {
        val host = FakeSchedulingHost()
        screen(schedulingEditor(), host)
        host.snapshot = snapshotOf(rows, everyoneFree = false)
        compose.waitForIdle()
        openSheet()
        compose.onNodeWithTag("scheduling-suggestions-none").assertDoesNotExist()

        host.snapshot = snapshotOf(rows, everyoneFree = false, noTimeFound = true)
        compose.waitForIdle()
        compose.onNodeWithTag("scheduling-suggestions-none").assertExists()
    }

    @Test
    fun choosing_a_suggestion_sets_start_and_end_and_closes_the_sheet() {
        val host = FakeSchedulingHost()
        val editor = schedulingEditor()
        screen(editor, host)
        host.snapshot = snapshotOf(
            rows,
            suggestions = listOf(
                suggestion("2026-08-04T14:00:00", "2026-08-04T15:00:00", optionalBusy = 1, notChecked = 2),
            ),
        )
        compose.waitForIdle()
        openSheet()
        compose.onNodeWithText(L10n.scheduling_suggestion_optional_busy(ctx, 1) + ", " + L10n.scheduling_suggestion_not_checked(ctx, 2))
            .assertExists()

        compose.onNodeWithTag("scheduling-suggestion-0").performScrollTo().performClick()
        compose.waitForIdle()

        assertEquals(LocalTime.of(14, 0), editor.startTime)
        assertEquals(LocalTime.of(15, 0), editor.endTime)
        assertEquals("2026-08-04", editor.startDate.toString())
        compose.onAllNodesWithTag("scheduling-sheet").assertCountEquals(0)
    }

    @Test
    fun a_room_is_picked_from_the_listing_or_typed_and_joins_as_a_room() {
        val host = FakeSchedulingHost()
        val editor = schedulingEditor()
        screen(editor, host)
        host.rooms = SchedulingRooms(
            SchedulingRoomsState.LISTED,
            listOf(SchedulingRoom("board@example.org", "Boardroom", 12u)),
            SchedulingRoomsCoverage.VISIBLE_ONLY,
        )
        compose.waitForIdle()

        val field = compose.onNodeWithTag("room-input")
        field.performScrollTo()
        field.performTextInput("Board")
        compose.onNodeWithText(L10n.scheduling_room_capacity(ctx, 12), substring = true).assertExists()
        compose.onNodeWithTag("room-option-board@example.org").performScrollTo().performClick()
        compose.onNodeWithTag("room-input").performTextInput("lab@example.org")
        // The second Add is the room field's.
        compose.onAllNodesWithText(L10n.event_invitee_add(ctx))[1].performScrollTo().performClick()
        compose.waitForIdle()

        assertEquals(
            listOf("board@example.org", "lab@example.org"),
            editor.roster.invitees.filter { it.kind == MeetingInviteeKind.ROOM }.map { it.email },
        )
        compose.onNodeWithText(L10n.scheduling_rooms_visible_only(ctx)).assertExists()
        assertTrue(host.sent.any { it is SchedulingIntent.ListRooms })
        val last = host.sent.last() as SchedulingIntent.Update
        assertEquals(2, last.people.size)
    }

    @Test
    fun closing_the_editor_closes_the_session() {
        val host = FakeSchedulingHost()
        var shown by mutableStateOf(true)
        compose.setContent {
            if (shown) {
                EventEditorScreen(
                    editor = schedulingEditor(),
                    calendars = emptyList(),
                    newEventCalendars = NewEventCalendars(emptyList(), named = false),
                    onCancel = {},
                    onCreate = {},
                    onUpdate = {},
                    warningFor = { null },
                    scheduling = host,
                )
            }
        }
        compose.waitForIdle()
        shown = false
        compose.waitForIdle()

        assertTrue(host.sent.last() is SchedulingIntent.Close)
    }
}
