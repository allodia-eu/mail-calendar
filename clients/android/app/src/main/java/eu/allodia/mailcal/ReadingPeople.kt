// A person named in the reading header as the target of a menu (docs/reading-actions.md, "People
// in the header"): a long press opens it, as does a tap, so a keyboard, a switch and TalkBack reach
// it by the same named action. What the menu holds is the core's (participantActions); this draws it.
package eu.allodia.mailcal

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.MailPerson
import uniffi.mailcal_bindings.MailtoPrefill
import uniffi.mailcal_bindings.ParticipantAction
import uniffi.mailcal_bindings.PeopleFold
import uniffi.mailcal_bindings.peopleFold
import uniffi.mailcal_bindings.participantActions
import uniffi.mailcal_bindings.participantNewMessage

internal const val PERSON_MENU_TAG = "person-menu"

/** What the menu on an address holds; the core's, except in a JVM test that has no native core. */
internal interface ParticipantMenu {
    fun actions(address: String): List<ParticipantAction>

    fun newMessage(address: String): MailtoPrefill?

    /** How many of a line of [count] people are shown before the rest fold into "+N more". */
    fun fold(count: Int): PeopleFold
}

internal object CoreParticipantMenu : ParticipantMenu {
    override fun actions(address: String) = participantActions(address)

    override fun newMessage(address: String) = participantNewMessage(address)

    override fun fold(count: Int) = peopleFold(count.toUInt())
}

/** The menu in force: the core's, which a JVM test replaces because it cannot load the library. */
internal object ParticipantMenus {
    @Volatile
    internal var current: ParticipantMenu = CoreParticipantMenu
}

/** The menu entry's words. */
internal fun participantActionLabel(ctx: Context, action: ParticipantAction): String = when (action) {
    ParticipantAction.COPY_ADDRESS -> L10n.action_copy_address(ctx)
    ParticipantAction.NEW_MESSAGE -> L10n.action_new_message(ctx)
}

/** What a person is called to a screen reader and in the menu's name: their name, else address. */
internal fun personCalledBy(person: MailPerson): String = person.name.ifEmpty { person.address }

/**
 * Makes [content] the target of [person]'s menu. A person with nothing to offer (no usable
 * address) is drawn as it is, with no target.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun PersonTarget(
    person: MailPerson,
    onNewMessage: (MailtoPrefill) -> Unit,
    modifier: Modifier = Modifier,
    minHeight: Dp = 0.dp,
    content: @Composable () -> Unit,
) {
    val ctx = LocalContext.current
    val actions = remember(person.address) { ParticipantMenus.current.actions(person.address) }
    if (actions.isEmpty()) {
        Box(modifier.heightIn(min = minHeight), contentAlignment = Alignment.CenterStart) { content() }
        return
    }
    var open by remember { mutableStateOf(false) }
    val name = L10n.a11y_person_actions(ctx, personCalledBy(person))
    Box(
        modifier
            .heightIn(min = minHeight)
            .combinedClickable(
                onClickLabel = name,
                onLongClickLabel = name,
                role = Role.Button,
                onLongClick = { open = true },
                onClick = { open = true },
            )
            .testTag(PERSON_MENU_TAG),
        contentAlignment = Alignment.CenterStart,
    ) {
        content()
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            actions.forEach { action ->
                DropdownMenuItem(
                    text = { Text(participantActionLabel(ctx, action)) },
                    onClick = {
                        open = false
                        when (action) {
                            ParticipantAction.COPY_ADDRESS -> copyAddress(ctx, person.address)
                            ParticipantAction.NEW_MESSAGE ->
                                ParticipantMenus.current.newMessage(person.address)?.let(onNewMessage)
                        }
                    },
                )
            }
        }
    }
}

private fun copyAddress(context: Context, address: String) {
    context.getSystemService(ClipboardManager::class.java)
        ?.setPrimaryClip(ClipData.newPlainText(null, address))
}
