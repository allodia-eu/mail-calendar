// The reading header: the subject as the page's title, never cut short, then who sent it, when,
// and to whom, by name. Every address and the full date are one tap away, in the details, and the
// sender's own address is always shown, because it is what tells a real sender from one borrowing
// the name (docs/reading-actions.md, docs/timestamps.md, docs/avatars.md).
//
// Names and addresses come from the snapshot's structured fields; the joined `from`/`to` strings
// are never split here.
package eu.allodia.mailcal

import android.content.Context
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.MailPerson
import uniffi.mailcal_bindings.MailtoPrefill
import uniffi.mailcal_bindings.ReadingSnapshot

internal const val READING_DETAILS_TOGGLE_TAG = "reading-details-toggle"
internal const val READING_DETAILS_TAG = "reading-details"
internal const val PEOPLE_MORE_TAG = "people-more"
internal const val READING_SENDER_TAG = "reading-sender"

// The recipients line: a touch target tall, and kept at that height while the header loads.
private val DETAILS_TOGGLE_HEIGHT = 48.dp

// What a person or the "+N more" row gives a finger (Material's minimum touch target).
private val PERSON_TARGET_HEIGHT = 48.dp

/** The snapshot that describes `message`, once it carries a header: not a stale or pending one. */
internal fun loadedHeader(message: OpenedMessage, reading: ReadingSnapshot?): ReadingSnapshot? =
    reading?.takeIf { it.key == message.key && !it.pending && !it.loadError }

/** The sender by name: the loaded header's, else its address, else the row's while it loads. */
internal fun readingSenderName(message: OpenedMessage, header: ReadingSnapshot?): String =
    header?.fromName?.ifEmpty { null } ?: header?.fromAddress?.ifEmpty { null } ?: message.from

/**
 * The name line: the sender, preceded by whoever sent it on their behalf when the header says so
 * ("Dee on behalf of Shared Team").
 */
internal fun readingSenderLine(ctx: Context, message: OpenedMessage, header: ReadingSnapshot?): String {
    val name = readingSenderName(message, header)
    val delegate = header?.takeIf { it.sentByAddress.isNotEmpty() }
        ?: return name
    return "${delegate.sentByName.ifEmpty { delegate.sentByAddress }} ${L10n.reading_on_behalf_of(ctx)} $name"
}

/** The sender's address, when the name line is not already it. */
internal fun readingSenderAddress(header: ReadingSnapshot?): String? =
    header?.takeIf { it.fromName.isNotEmpty() && it.fromAddress.isNotEmpty() }?.fromAddress

/**
 * Whether `message`'s header is still on its way: nothing for it yet, or only the announcement that
 * it is taking a while. A load error is an answer, not a wait.
 */
internal fun headerLoading(message: OpenedMessage, reading: ReadingSnapshot?): Boolean =
    reading?.takeIf { it.key == message.key }?.pending ?: true

/**
 * Whether the header will have an address line under the name. The row names a sender by their
 * address only when they have no name, and such a sender's name line is that address already.
 */
internal fun expectsSenderAddress(message: OpenedMessage): Boolean = '@' !in message.from

/** "To: Ada, Bob   Cc: Carol": names only, a person's address where they have none. */
internal fun recipientSummary(ctx: Context, header: ReadingSnapshot): String =
    listOf(
        L10n.compose_to(ctx) to header.toPeople,
        L10n.compose_cc(ctx) to header.ccPeople,
        L10n.compose_bcc(ctx) to header.bccPeople,
    )
        .filter { (_, people) -> people.isNotEmpty() }
        .joinToString("   ") { (label, people) ->
            "$label: " + people.joinToString(", ") { it.name.ifEmpty { it.address } }
        }

/** The subject as the page's title, in full. */
@Composable
internal fun ReadingSubject(message: OpenedMessage, reading: ReadingSnapshot?) {
    val ctx = LocalContext.current
    SelectionContainer {
        Text(
            text = displayedSubject(message, reading).ifEmpty { L10n.mail_no_subject(ctx) },
            style = MaterialTheme.typography.headlineSmall,
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 12.dp)
                // The page's title, so TalkBack's heading navigation lands on it.
                .semantics { heading() }
                .testTag("reading-subject"),
        )
    }
}

/**
 * The sender's avatar, name and the list's relative date on one line, the address under it, and
 * the line naming the recipients that opens and closes the details.
 */
@Composable
internal fun ReadingSender(
    message: OpenedMessage,
    reading: ReadingSnapshot?,
    activeZoneId: String?,
    onNewMessage: (MailtoPrefill) -> Unit = {},
) {
    val ctx = LocalContext.current
    val use24Hour = LocalUse24Hour.current
    val header = loadedHeader(message, reading)
    // Closed on each open, like the remote-images choice.
    var detailsOpen by rememberSaveable(message.key) { mutableStateOf(false) }
    Column(modifier = Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 12.dp)) {
        Row(verticalAlignment = Alignment.Top) {
            AvatarView(
                avatar = reading?.takeIf { it.key == message.key }?.avatar ?: message.avatar,
                modifier = Modifier.testTag("reading-avatar"),
            )
            Spacer(modifier = Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                // While the header loads, the lines it will fill are kept empty at their height, so
                // the page does not move down when it lands.
                val loading = headerLoading(message, reading)
                val address = readingSenderAddress(header)
                // The name and the address are one person, so one target holds both lines: a
                // finger gets the full height without a target's worth of space between them.
                val sender = @Composable {
                    Column {
                        Text(
                            text = readingSenderLine(ctx, message, header),
                            style = MaterialTheme.typography.titleSmall,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        if (header != null && address != null) {
                            Text(
                                text = address,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        } else if (loading && expectsSenderAddress(message)) {
                            // A space, as an empty text is no line tall.
                            Text(
                                text = " ",
                                style = MaterialTheme.typography.bodySmall,
                                modifier = Modifier.clearAndSetSemantics {},
                            )
                        }
                    }
                }
                Row {
                    // The author is the person this target acts on; the delegate, when there is
                    // one, is a target in the details.
                    if (header != null) {
                        PersonTarget(
                            MailPerson(header.fromName, header.fromAddress),
                            onNewMessage,
                            Modifier.weight(1f).alignByBaseline().testTag(READING_SENDER_TAG),
                            PERSON_TARGET_HEIGHT,
                            sender,
                        )
                    } else {
                        Box(
                            Modifier.weight(1f).alignByBaseline().heightIn(min = PERSON_TARGET_HEIGHT),
                            contentAlignment = Alignment.CenterStart,
                        ) { sender() }
                    }
                    Spacer(modifier = Modifier.width(8.dp))
                    // The list's own label; the full date is in the details (docs/timestamps.md).
                    Text(
                        text = relativeDate(message.date, activeZoneId, use24Hour),
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.alignByBaseline(),
                    )
                }
                if (header != null) {
                    DetailsToggle(
                        summary = recipientSummary(ctx, header),
                        open = detailsOpen,
                        onToggle = { detailsOpen = !detailsOpen },
                    )
                } else if (loading) {
                    Spacer(modifier = Modifier.height(DETAILS_TOGGLE_HEIGHT))
                }
            }
        }
        if (header != null) {
            AnimatedVisibility(visible = detailsOpen) {
                MessageDetails(header, localDateTime(message.date, activeZoneId, use24Hour), onNewMessage)
            }
        }
    }
}

/**
 * One line naming the recipients, cut short when long: everything it leaves out is what it opens.
 * Who received it is what TalkBack reads; what a press does is the click label.
 */
@Composable
private fun DetailsToggle(summary: String, open: Boolean, onToggle: () -> Unit) {
    val ctx = LocalContext.current
    val hint = if (open) L10n.a11y_hide_message_details(ctx) else L10n.a11y_show_message_details(ctx)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = DETAILS_TOGGLE_HEIGHT)
            .clickable(onClickLabel = hint, role = Role.Button, onClick = onToggle)
            .semantics { contentDescription = summary.ifEmpty { hint } }
            .testTag(READING_DETAILS_TOGGLE_TAG),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            // A message with no recipient the header names still has a sender and a date to show.
            text = summary.ifEmpty { hint },
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            // Said once, by the row's own description, rather than again as the text it holds.
            modifier = Modifier.weight(1f, fill = false).clearAndSetSemantics {},
        )
        Spacer(modifier = Modifier.width(4.dp))
        Icon(
            painter = painterResource(R.drawable.ic_keyboard_arrow_down),
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(18.dp).rotate(if (open) 180f else 0f),
        )
    }
}

/** Every person with their address, and the full date under the label a printout gives it. */
@Composable
private fun MessageDetails(header: ReadingSnapshot, date: String, onNewMessage: (MailtoPrefill) -> Unit) {
    val ctx = LocalContext.current
    val from = MailPerson(header.fromName, header.fromAddress)
    val sentBy = MailPerson(header.sentByName, header.sentByAddress).takeIf { header.sentByAddress.isNotEmpty() }
    // The delegate first, then the connective, then the author, as the name line reads.
    val fromEntries: List<DetailEntry> = if (sentBy == null) {
        listOf(DetailEntry.Who(from))
    } else {
        listOf(DetailEntry.Who(sentBy), DetailEntry.Words(L10n.reading_on_behalf_of(ctx)), DetailEntry.Who(from))
    }
    // The lines the user has expanded past the core's fold, by label; closed on each open.
    var expanded by remember(header.key) { mutableStateOf(emptySet<String>()) }
    val rows = listOf(
        L10n.compose_from(ctx) to fromEntries,
        L10n.compose_to(ctx) to header.toPeople.map { DetailEntry.Who(it) },
        L10n.compose_cc(ctx) to header.ccPeople.map { DetailEntry.Who(it) },
        L10n.compose_bcc(ctx) to header.bccPeople.map { DetailEntry.Who(it) },
    ).map { (label, entries) ->
        label to entries.filter { it !is DetailEntry.Who || it.person.name.isNotEmpty() || it.person.address.isNotEmpty() }
    }.filter { (_, entries) -> entries.isNotEmpty() }
    run {
        LabelledRows(
            modifier = Modifier
                .padding(top = 4.dp)
                .fillMaxWidth()
                .background(MaterialTheme.colorScheme.surfaceContainerHigh, RoundedCornerShape(12.dp))
                // A long Cc list scrolls inside the box rather than pushing the message off screen.
                .heightIn(max = 280.dp)
                .verticalScroll(rememberScrollState())
                .padding(12.dp)
                .testTag(READING_DETAILS_TAG),
        ) {
            rows.forEach { (label, entries) ->
                DetailLabel(label)
                // The core says how many people a line shows before the rest fold; the From line
                // holds the author, and the delegate beside them, and never folds.
                val folded = if (label == L10n.compose_from(ctx) || label in expanded) {
                    0
                } else {
                    ParticipantMenus.current.fold(entries.size).hidden.toInt()
                }
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    entries.take(entries.size - folded).forEach { entry ->
                        when (entry) {
                            is DetailEntry.Words -> Text(
                                entry.text,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            is DetailEntry.Who -> PersonTarget(
                                entry.person,
                                onNewMessage,
                                minHeight = PERSON_TARGET_HEIGHT,
                            ) {
                                Column {
                                    Text(personCalledBy(entry.person), style = MaterialTheme.typography.bodySmall)
                                    if (entry.person.name.isNotEmpty()) {
                                        Text(
                                            entry.person.address,
                                            style = MaterialTheme.typography.bodySmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                    }
                                }
                            }
                        }
                    }
                    if (folded > 0) {
                        val more = L10n.a11y_people_more(ctx, folded)
                        Box(
                            Modifier
                                .heightIn(min = PERSON_TARGET_HEIGHT)
                                .clickable(onClickLabel = more, role = Role.Button) { expanded = expanded + label }
                                .semantics { contentDescription = more }
                                .testTag(PEOPLE_MORE_TAG),
                            contentAlignment = Alignment.CenterStart,
                        ) {
                            Text(
                                L10n.reading_people_more(ctx, folded),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.clearAndSetSemantics {},
                            )
                        }
                    }
                }
            }
            DetailLabel(L10n.quote_sent(ctx))
            SelectionContainer { Text(date, style = MaterialTheme.typography.bodySmall) }
        }
    }
}

/** A line of the details' people column: a person with a menu, or the words between two of them. */
private sealed interface DetailEntry {
    data class Who(val person: MailPerson) : DetailEntry
    data class Words(val text: String) : DetailEntry
}

@Composable
private fun DetailLabel(label: String) {
    Text(label, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

/**
 * A two-column grid: the children alternate label and value, and every label takes the width of the
 * widest, so the values start in one column whichever language names the rows.
 */
@Composable
private fun LabelledRows(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Layout(content = content, modifier = modifier) { measurables, constraints ->
        val gap = 12.dp.roundToPx()
        val rowGap = 10.dp.roundToPx()
        val loose = Constraints(maxWidth = constraints.maxWidth)
        val labels = measurables.filterIndexed { i, _ -> i % 2 == 0 }.map { it.measure(loose) }
        val labelWidth = labels.maxOfOrNull { it.width } ?: 0
        val valueWidth = (constraints.maxWidth - labelWidth - gap).coerceAtLeast(0)
        val values = measurables.filterIndexed { i, _ -> i % 2 == 1 }
            .map { it.measure(Constraints(maxWidth = valueWidth)) }
        val heights = labels.indices.map { maxOf(labels[it].height, values.getOrNull(it)?.height ?: 0) }
        val height = heights.sum() + rowGap * (heights.size - 1).coerceAtLeast(0)
        layout(constraints.maxWidth, height) {
            var y = 0
            labels.forEachIndexed { i, label ->
                // End-aligned, so each label sits against the value it names.
                label.placeRelative(labelWidth - label.width, y)
                values.getOrNull(i)?.placeRelative(labelWidth + gap, y)
                y += heights[i] + rowGap
            }
        }
    }
}
