// Stand-ins for the scheduling assistant's records, and a host that remembers what it was sent.
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.time.LocalDateTime
import uniffi.mailcal_bindings.ControlState
import uniffi.mailcal_bindings.GridDay
import uniffi.mailcal_bindings.InviteeCheck
import uniffi.mailcal_bindings.SchedulingBlock
import uniffi.mailcal_bindings.SchedulingBlockKind
import uniffi.mailcal_bindings.SchedulingChosen
import uniffi.mailcal_bindings.SchedulingGroup
import uniffi.mailcal_bindings.SchedulingIntent
import uniffi.mailcal_bindings.SchedulingRooms
import uniffi.mailcal_bindings.SchedulingRow
import uniffi.mailcal_bindings.SchedulingRowState
import uniffi.mailcal_bindings.SchedulingSnapshot
import uniffi.mailcal_bindings.SchedulingSuggestion

internal class FakeSchedulingHost : SchedulingHost {
    override var snapshot by mutableStateOf<SchedulingSnapshot?>(null)
    override var rooms by mutableStateOf(NO_ROOMS)
    override val heldLookAfterMs: Long? = null
    val sent = mutableListOf<SchedulingIntent>()

    override fun send(intent: SchedulingIntent) {
        sent += intent
    }
}

internal val schedulingNow: LocalDateTime = LocalDateTime.of(2026, 8, 3, 9, 15, 0)

internal val schedulingCheck: InviteeCheckOf = { typed, invited, organiser ->
    val address = typed.trim()
    when {
        !address.contains('@') -> InviteeCheck.NotAnAddress
        address.equals(organiser, ignoreCase = true) -> InviteeCheck.Organiser
        invited.any { it.equals(address, ignoreCase = true) } -> InviteeCheck.AlreadyInvited
        else -> InviteeCheck.Valid(address)
    }
}

/** A create editor on a calendar that can (or cannot) be asked, opening on 10:00 to 11:00. */
internal fun schedulingEditor(canCheck: Boolean = true, canInvite: Boolean = true): EventEditorState =
    EventEditorState.create(
        CalendarChoice("acct", "work", "Work", "me@example.org", canInvite, canCheckAvailability = canCheck),
        "Europe/Amsterdam",
        schedulingNow,
        inviteePatchOf = { _, _ -> null },
        inviteeCheckOf = schedulingCheck,
    )

internal fun block(day: Int, from: Int, to: Int, kind: SchedulingBlockKind = SchedulingBlockKind.BUSY) =
    SchedulingBlock(day.toUInt(), from.toUInt(), to.toUInt(), kind)

internal fun schedulingRow(
    address: String,
    name: String?,
    group: SchedulingGroup,
    state: SchedulingRowState,
) = SchedulingRow(address, name, stubAvatar(name?.take(2)?.uppercase().orEmpty()), group, state)

internal fun answered(vararg blocks: SchedulingBlock) = SchedulingRowState.Answered(blocks.toList())

internal val loading = SchedulingRowState.Loading(ControlState(enabled = false, running = true))

internal fun snapshotOf(
    rows: List<SchedulingRow>,
    everyoneFree: Boolean? = true,
    suggestions: List<SchedulingSuggestion> = emptyList(),
    noTimeFound: Boolean = false,
) = SchedulingSnapshot(
    notOffered = null,
    days = listOf(GridDay("2026-08-03"), GridDay("2026-08-04")),
    rows = rows,
    chosen = SchedulingChosen(0, 600u, 0, 660u),
    opensAtMinutes = 480u,
    everyoneFree = everyoneFree,
    suggestions = suggestions,
    noTimeFound = noTimeFound,
    timezone = "Europe/Amsterdam",
)

internal fun suggestion(start: String, end: String, optionalBusy: Int = 0, notChecked: Int = 0) =
    SchedulingSuggestion(
        start, end, 0, 0u, 0u, optionalBusy.toUInt(), notChecked.toUInt(),
    )
