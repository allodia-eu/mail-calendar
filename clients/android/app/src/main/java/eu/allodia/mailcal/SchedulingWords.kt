// The scheduling assistant's words (docs/scheduling-assistant.md): every kind, group, reason and
// summary the core names is worded from the catalog here, and every row is described for a screen
// reader. Plain functions of the core's records, so the JVM suite checks them without a screen.
package eu.allodia.mailcal

import android.content.Context
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale
import uniffi.mailcal_bindings.SchedulingBlock
import uniffi.mailcal_bindings.SchedulingBlockKind
import uniffi.mailcal_bindings.SchedulingGroup
import uniffi.mailcal_bindings.SchedulingNotOffered
import uniffi.mailcal_bindings.SchedulingRow
import uniffi.mailcal_bindings.SchedulingRowState
import uniffi.mailcal_bindings.SchedulingSnapshot
import uniffi.mailcal_bindings.SchedulingSuggestion
import uniffi.mailcal_bindings.SchedulingUnknownReason

internal fun schedulingKindLabel(ctx: Context, kind: SchedulingBlockKind): String = when (kind) {
    SchedulingBlockKind.BUSY -> L10n.scheduling_block_busy(ctx)
    SchedulingBlockKind.TENTATIVE -> L10n.scheduling_block_tentative(ctx)
    SchedulingBlockKind.OUT_OF_OFFICE -> L10n.scheduling_block_out_of_office(ctx)
    SchedulingBlockKind.WORKING_ELSEWHERE -> L10n.scheduling_block_working_elsewhere(ctx)
    SchedulingBlockKind.UNAVAILABLE -> L10n.scheduling_block_unavailable(ctx)
    SchedulingBlockKind.THIS_MEETING -> L10n.scheduling_block_this_meeting(ctx)
    SchedulingBlockKind.NO_INFORMATION -> L10n.scheduling_block_no_information(ctx)
}

internal fun schedulingGroupLabel(ctx: Context, group: SchedulingGroup): String = when (group) {
    SchedulingGroup.ORGANISER -> L10n.scheduling_group_organiser(ctx)
    SchedulingGroup.REQUIRED -> L10n.scheduling_group_required(ctx)
    SchedulingGroup.OPTIONAL -> L10n.scheduling_group_optional(ctx)
    SchedulingGroup.ROOMS -> L10n.scheduling_group_rooms(ctx)
}

internal fun schedulingUnknownLabel(ctx: Context, reason: SchedulingUnknownReason): String = when (reason) {
    SchedulingUnknownReason.NOT_FOUND -> L10n.scheduling_unknown_not_found(ctx)
    SchedulingUnknownReason.NOT_PERMITTED -> L10n.scheduling_unknown_not_permitted(ctx)
    SchedulingUnknownReason.RANGE_TOO_LARGE -> L10n.scheduling_unknown_range_too_large(ctx)
    SchedulingUnknownReason.NOT_ANSWERED -> L10n.scheduling_unknown_not_answered(ctx)
}

internal fun schedulingNotOfferedLabel(ctx: Context, why: SchedulingNotOffered): String = when (why) {
    SchedulingNotOffered.SERVER_CANNOT -> L10n.scheduling_not_offered_server(ctx)
    SchedulingNotOffered.ACCOUNT_CANNOT -> L10n.scheduling_not_offered_account(ctx)
}

/** The summary line: `Some(true)` is the only way to say everyone is free (rule 11). */
internal fun schedulingSummary(ctx: Context, everyoneFree: Boolean?): String = when (everyoneFree) {
    true -> L10n.scheduling_everyone_free(ctx)
    false -> L10n.scheduling_someone_busy(ctx)
    null -> L10n.scheduling_not_everyone_checked(ctx)
}

/** Whether anyone besides the organiser is there to ask (rule 15's condition for the summary line). */
internal fun SchedulingSnapshot.hasOthers(): Boolean = rows.any { it.group != SchedulingGroup.ORGANISER }

/** The summary line's verdict: Checking while any row loads, else rule 11's answer. */
internal fun schedulingVerdict(ctx: Context, snapshot: SchedulingSnapshot): String =
    if (snapshot.rows.any { it.state is SchedulingRowState.Loading }) {
        L10n.scheduling_loading(ctx)
    } else {
        schedulingSummary(ctx, snapshot.everyoneFree)
    }

/** The name a row shows: the name the server or contacts give, else the address. */
internal fun SchedulingRow.shownName(): String = name?.ifEmpty { null } ?: address

/** The kinds the shown rows draw, in the legend's order, so the legend names only what is there. */
internal fun SchedulingSnapshot.legendKinds(): List<SchedulingBlockKind> {
    val present = rows.flatMap { (it.state as? SchedulingRowState.Answered)?.blocks.orEmpty() }
        .map { it.kind }.toSet()
    return SchedulingBlockKind.entries.filter { it in present }
}

private fun clock(minutes: Int, locale: Locale): String =
    LocalTime.of((minutes / 60) % 24, minutes % 60)
        .format(DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(locale))

/** One block as spoken: its kind and its times, with the day when more than one is shown. */
internal fun schedulingBlockSpoken(
    ctx: Context,
    block: SchedulingBlock,
    snapshot: SchedulingSnapshot,
    locale: Locale,
): String {
    val day = snapshot.days.takeIf { it.size > 1 }?.getOrNull(block.day.toInt())
        ?.let { weekdayShort(parseIsoDate(it.date), locale) + " " }.orEmpty()
    val end = if (block.endMinutes >= 1440u) 0 else block.endMinutes.toInt()
    return "${schedulingKindLabel(ctx, block.kind)} $day${clock(block.startMinutes.toInt(), locale)}–${clock(end, locale)}"
}

/** What a row says in one phrase, as drawn in its label and read by a screen reader. */
internal fun schedulingStateSpoken(
    ctx: Context,
    row: SchedulingRow,
    snapshot: SchedulingSnapshot,
    locale: Locale,
): String = when (val state = row.state) {
    is SchedulingRowState.Loading -> L10n.scheduling_loading(ctx)
    is SchedulingRowState.Unknown -> schedulingUnknownLabel(ctx, state.reason)
    is SchedulingRowState.Answered ->
        state.blocks.joinToString("; ") { schedulingBlockSpoken(ctx, it, snapshot, locale) }
}

/** The whole row for TalkBack: who, which group, then what is known of their time. */
internal fun schedulingRowSpoken(
    ctx: Context,
    row: SchedulingRow,
    snapshot: SchedulingSnapshot,
    locale: Locale,
): String = listOf(
    row.shownName(),
    schedulingGroupLabel(ctx, row.group),
    schedulingStateSpoken(ctx, row, snapshot, locale),
).filter { it.isNotEmpty() }.joinToString(". ")

/** A suggested time as the chip says it: "Tue 9 Mar, 10:00 – 11:00". */
internal fun schedulingSuggestionLabel(suggestion: SchedulingSuggestion, locale: Locale): String {
    val start = parseWall(suggestion.start)
    val end = parseWall(suggestion.end)
    val day = start.toLocalDate()
    val date = weekdayShort(day, locale) + " " + day.format(DateTimeFormatter.ofPattern("d MMM", locale))
    val time = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(locale)
    return "$date, ${start.toLocalTime().format(time)} – ${end.toLocalTime().format(time)}"
}

/** What a suggestion cannot promise: optional people busy, people not checked. Empty when neither. */
internal fun schedulingSuggestionNote(ctx: Context, suggestion: SchedulingSuggestion): String = listOfNotNull(
    suggestion.optionalBusy.takeIf { it > 0u }?.let { L10n.scheduling_suggestion_optional_busy(ctx, it.toInt()) },
    suggestion.notChecked.takeIf { it > 0u }?.let { L10n.scheduling_suggestion_not_checked(ctx, it.toInt()) },
).joinToString(", ")
