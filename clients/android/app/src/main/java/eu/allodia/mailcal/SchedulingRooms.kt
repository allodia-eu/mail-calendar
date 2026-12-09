// Rooms in the event editor (docs/scheduling-assistant.md rule 13): the account's listing offered
// as the person types, and any address accepted, since a server may list no rooms at all. A room
// joins the roster as a room, so its busy times are asked for and the invitation says it is one.
package eu.allodia.mailcal

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.SchedulingIntent
import uniffi.mailcal_bindings.SchedulingRoom
import uniffi.mailcal_bindings.SchedulingRooms
import uniffi.mailcal_bindings.SchedulingRoomsCoverage
import uniffi.mailcal_bindings.SchedulingRoomsState

private const val MAX_OFFERED_ROOMS = 8

/** The listed rooms that suit what is typed and are not invited yet, in the server's order. */
internal fun roomMatches(rooms: List<SchedulingRoom>, typed: String, invited: List<String>): List<SchedulingRoom> {
    val needle = typed.trim().lowercase()
    return rooms.filter { room ->
        invited.none { it.equals(room.address, ignoreCase = true) } &&
            (needle.isEmpty() || room.address.lowercase().contains(needle) ||
                room.name.orEmpty().lowercase().contains(needle))
    }.take(MAX_OFFERED_ROOMS)
}

/** What the listing says about itself, which a client words; `null` when there is nothing to say. */
internal enum class RoomsNote { LOADING, FAILED, NOT_LISTED, VISIBLE_ONLY, NONE }

internal fun roomsNote(rooms: SchedulingRooms): RoomsNote? = when {
    rooms.state == SchedulingRoomsState.LOADING -> RoomsNote.LOADING
    rooms.state == SchedulingRoomsState.FAILED -> RoomsNote.FAILED
    rooms.state == SchedulingRoomsState.NOT_ASKED -> null
    rooms.coverage == SchedulingRoomsCoverage.NOT_LISTED -> RoomsNote.NOT_LISTED
    rooms.coverage == SchedulingRoomsCoverage.VISIBLE_ONLY -> RoomsNote.VISIBLE_ONLY
    rooms.state == SchedulingRoomsState.NOT_OFFERED -> RoomsNote.NONE
    else -> null
}

/** The Add room field, the listing it offers and what the listing says about itself. */
@Composable
internal fun RoomAdd(editor: EventEditorState, host: SchedulingHost) {
    val ctx = LocalContext.current
    val roster = editor.roster
    val rooms = host.rooms
    var asked by remember { mutableStateOf(false) }
    var focused by remember { mutableStateOf(false) }
    Row(verticalAlignment = Alignment.Top) {
        OutlinedTextField(
            value = roster.roomField,
            onValueChange = roster::roomFieldChanged,
            label = { Text(L10n.scheduling_rooms_title(ctx)) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { roster.takeTypedRoom() }),
            modifier = Modifier
                .weight(1f)
                .testTag("room-input")
                .onFocusChanged {
                    focused = it.isFocused
                    // The listing is read once per session, on the first wish to see it.
                    if (it.isFocused && !asked) {
                        asked = true
                        host.send(SchedulingIntent.ListRooms)
                    }
                },
        )
        TextButton(
            onClick = { roster.takeTypedRoom() },
            modifier = Modifier.padding(top = 8.dp).heightIn(min = 48.dp),
        ) { Text(L10n.event_invitee_add(ctx)) }
    }
    roster.roomRefusal?.let { refused ->
        Text(
            text = inviteeRefusal(ctx, refused).orEmpty(),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.error,
            modifier = Modifier.padding(top = 4.dp),
        )
    }
    roomsNote(rooms)?.let { note ->
        Text(
            text = when (note) {
                RoomsNote.LOADING -> L10n.scheduling_rooms_loading(ctx)
                RoomsNote.FAILED -> L10n.scheduling_rooms_failed(ctx)
                RoomsNote.NOT_LISTED -> L10n.scheduling_rooms_not_listed(ctx)
                RoomsNote.VISIBLE_ONLY -> L10n.scheduling_rooms_visible_only(ctx)
                RoomsNote.NONE -> L10n.scheduling_rooms_none(ctx)
            },
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 4.dp).testTag("rooms-note"),
        )
    }
    if (focused || roster.roomField.isNotBlank()) {
        roomMatches(rooms.rooms, roster.roomField, roster.invitees.map { it.email }).forEach { room ->
            RoomOption(room) { roster.addRoom(room.address, room.name) }
        }
    }
}

@Composable
private fun RoomOption(room: SchedulingRoom, onPick: () -> Unit) {
    val ctx = LocalContext.current
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clickable(onClick = onPick)
            .testTag("room-option-${room.address}"),
        verticalArrangement = androidx.compose.foundation.layout.Arrangement.Center,
    ) {
        Text(room.name?.ifEmpty { null } ?: room.address, style = MaterialTheme.typography.bodyMedium)
        val detail = listOfNotNull(
            room.address.takeIf { room.name?.isNotEmpty() == true },
            room.capacity?.let { L10n.scheduling_room_capacity(ctx, it.toInt()) },
        ).joinToString(", ")
        if (detail.isNotEmpty()) {
            Text(detail, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}
