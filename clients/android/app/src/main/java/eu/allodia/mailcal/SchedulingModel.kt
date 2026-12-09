// What the scheduling assistant strip needs that is not drawing (docs/scheduling-assistant.md):
// the host the editor talks to, the geometry that turns the core's unit-free (day, minute) blocks
// into pixels, the days the strip asks about, and the intents built from the editor's fields. Plain
// classes, so the JVM suite drives them without composing a screen.
//
// The core decides every row, block and suggestion; nothing here judges whether anyone is free.
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import uniffi.mailcal_bindings.SchedulingChosen
import uniffi.mailcal_bindings.SchedulingIntent
import uniffi.mailcal_bindings.SchedulingRooms
import uniffi.mailcal_bindings.SchedulingRoomsCoverage
import uniffi.mailcal_bindings.SchedulingRoomsState
import uniffi.mailcal_bindings.SchedulingSnapshot
import uniffi.mailcal_bindings.SchedulingSuggestion

/** What the editor reads and sends. The core debounces, so [send] is called on every change. */
internal interface SchedulingHost {
    val snapshot: SchedulingSnapshot?
    val rooms: SchedulingRooms

    /** `held_look_after_ms()`: how long a running row keeps its usual look; `null` shows it at once. */
    val heldLookAfterMs: Long?

    fun send(intent: SchedulingIntent)
}

internal val NO_ROOMS = SchedulingRooms(SchedulingRoomsState.NOT_ASKED, emptyList(), SchedulingRoomsCoverage.COMPLETE)

/** The snapshot and the rooms as last pulled, held by the activity; [dispatch] is the core's door. */
internal class SchedulingState : SchedulingHost {
    override var snapshot by mutableStateOf<SchedulingSnapshot?>(null)
    override var rooms by mutableStateOf(NO_ROOMS)
    override var heldLookAfterMs: Long? = null
    var dispatch: (SchedulingIntent) -> Unit = {}

    private var open = false

    override fun send(intent: SchedulingIntent) {
        if (intent is SchedulingIntent.Open) open = true
        // What a closed editor held is gone, so the next one never draws the last one's rows.
        if (intent is SchedulingIntent.Close) {
            open = false
            snapshot = null
            rooms = NO_ROOMS
        }
        dispatch(intent)
    }

    /** A pull's result; one that arrives after the editor closed is dropped. */
    fun apply(snapshot: SchedulingSnapshot?, rooms: SchedulingRooms) {
        if (!open) return
        this.snapshot = snapshot
        this.rooms = rooms
    }
}

private const val MINUTES_PER_DAY = 1440
private const val MINUTES_PER_HOUR = 60

/** The most days the core takes in one `ShowDays`. */
internal const val MAX_SHOWN_DAYS = 31

/** Pixels from wall-clock time: day columns laid end to end, [pxPerHour] to the hour. */
internal class SchedulingGeometry(val pxPerHour: Float) {
    val dayWidth: Float get() = 24 * pxPerHour

    /** Where a (day, minute) falls along the timeline; a day before the first clamps to its start. */
    fun x(day: Int, minutes: Int): Float =
        (day * MINUTES_PER_DAY + minutes).coerceAtLeast(0) * pxPerHour / MINUTES_PER_HOUR

    fun width(days: Int): Float = days * dayWidth

    /** The scroll that shows the chosen time with an hour and a half of lead before it. */
    fun scrollFor(chosen: SchedulingChosen): Int =
        (x(chosen.startDay, chosen.startMinutes.toInt()) - 1.5f * pxPerHour).coerceAtLeast(0f).toInt()

    /** Whether the whole chosen span lies inside the viewport scrolled to [scroll]. */
    fun isVisible(chosen: SchedulingChosen, scroll: Int, viewport: Int): Boolean =
        x(chosen.startDay, chosen.startMinutes.toInt()) >= scroll &&
            x(chosen.endDay, chosen.endMinutes.toInt()) <= scroll + viewport

    /** The day column at the viewport's right edge. */
    fun lastVisibleDay(scroll: Int, viewport: Int): Int =
        ((scroll + viewport - 1).coerceAtLeast(0) / dayWidth).toInt()
}

/**
 * The days the strip asks about. The core shows the event's day and the next until told otherwise
 * (`ShowDays`): reaching the last day shown asks for one more, and the event moving to another day
 * asks for that day and the next.
 */
internal class DayWindow {
    private var eventDay: String? = null

    /** The event's start day is [day]; an intent only when it is not the one seen before. */
    fun eventDayChanged(day: String): SchedulingIntent.ShowDays? {
        val before = eventDay
        eventDay = day
        return if (before != null && before != day) SchedulingIntent.ShowDays(day, 2u) else null
    }

    /** The strip scrolled so [lastVisible] is its right edge's day, over [days] shown days. */
    fun scrolled(first: String, days: Int, lastVisible: Int): SchedulingIntent.ShowDays? =
        if (lastVisible >= days - 1 && days < MAX_SHOWN_DAYS) {
            SchedulingIntent.ShowDays(first, (days + 1).toUInt())
        } else {
            null
        }
}

private val WALL: DateTimeFormatter = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ss")

/** The `Open` for this editor, or `null` where no strip is offered (rule 15). */
internal fun EventEditorState.schedulingOpen(): SchedulingIntent.Open? {
    val choice = calendar?.takeIf { canInvite && it.canCheckAvailability } ?: return null
    val original = editing?.originalSpan
    return SchedulingIntent.Open(
        account = choice.account,
        calendar = choice.id,
        zone = zone.ifBlank { ZoneId.systemDefault().id },
        originalStart = original?.first,
        originalEnd = original?.second,
    )
}

/** What the editor holds now: the span as it would be saved, and everyone invited. */
internal fun EventEditorState.schedulingUpdate(): SchedulingIntent.Update =
    if (allDay) {
        SchedulingIntent.Update(startDate.toString(), endDate.plusDays(1).toString(), true, roster.invitees)
    } else {
        SchedulingIntent.Update(
            LocalDateTime.of(startDate, startTime).format(WALL),
            LocalDateTime.of(endDate, endTime).format(WALL),
            false,
            roster.invitees,
        )
    }

/** A suggestion chosen: start and end move together, so the duration is the one it was made for. */
internal fun EventEditorState.applySuggestion(suggestion: SchedulingSuggestion) {
    val start = parseWall(suggestion.start)
    val end = parseWall(suggestion.end)
    startDate = start.toLocalDate()
    startTime = start.toLocalTime()
    endDate = end.toLocalDate()
    endTime = end.toLocalTime()
}
