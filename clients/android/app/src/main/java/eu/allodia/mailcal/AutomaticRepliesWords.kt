// Settings → Automatic replies in words: every kind, reason and outcome the core's page carries,
// worded from the catalog (docs/automatic-replies.md). The core decides what each one is; this file
// only says it.
package eu.allodia.mailcal

import android.content.Context
import java.util.Locale
import uniffi.mailcal_bindings.AutomaticRepliesAccount
import uniffi.mailcal_bindings.AutomaticRepliesChangeKind
import uniffi.mailcal_bindings.AutomaticRepliesFailure
import uniffi.mailcal_bindings.AutomaticRepliesOffer
import uniffi.mailcal_bindings.AutomaticRepliesOutcome
import uniffi.mailcal_bindings.AutomaticReplyAudience
import uniffi.mailcal_bindings.AutomaticReplyDay
import uniffi.mailcal_bindings.AutomaticReplyFormatting
import uniffi.mailcal_bindings.AutomaticReplyRefusal
import uniffi.mailcal_bindings.AutomaticReplyResult
import uniffi.mailcal_bindings.AutomaticReplyRulesEffect

internal object AutomaticRepliesWords {
    /** Between an account and its offer, as the Rules picker joins them. */
    private const val BETWEEN = " · "

    /** What the picker says beside an account that offers no reply; nothing for one that does. */
    fun offer(ctx: Context, offer: AutomaticRepliesOffer): String? = when (offer) {
        AutomaticRepliesOffer.OFFERED -> null
        AutomaticRepliesOffer.NOT_OFFERED -> L10n.automatic_replies_offer_not_offered(ctx)
        AutomaticRepliesOffer.NOT_CONNECTED -> L10n.automatic_replies_offer_not_connected(ctx)
        AutomaticRepliesOffer.NOT_KNOWN_YET -> L10n.automatic_replies_offer_not_known_yet(ctx)
    }

    /** An account as the picker lists it: its address, and what it offers where that is not a reply. */
    fun account(ctx: Context, account: AutomaticRepliesAccount): String =
        offer(ctx, account.offer)?.let { "${account.email}$BETWEEN$it" } ?: account.email

    fun failure(ctx: Context, failure: AutomaticRepliesFailure): String = when (failure) {
        AutomaticRepliesFailure.UNREACHABLE -> L10n.automatic_replies_failure_unreachable(ctx)
        AutomaticRepliesFailure.SIGN_IN -> L10n.automatic_replies_failure_sign_in(ctx)
        AutomaticRepliesFailure.NOT_PERMITTED -> L10n.automatic_replies_failure_not_permitted(ctx)
        AutomaticRepliesFailure.STORAGE_FULL -> L10n.automatic_replies_failure_storage_full(ctx)
        AutomaticRepliesFailure.NOT_ACCEPTED -> L10n.automatic_replies_failure_not_accepted(ctx)
        AutomaticRepliesFailure.FAILED -> L10n.automatic_replies_failure_failed(ctx)
    }

    fun audience(ctx: Context, audience: AutomaticReplyAudience): String = when (audience) {
        AutomaticReplyAudience.EVERYONE -> L10n.automatic_replies_audience_everyone(ctx)
        AutomaticReplyAudience.CONTACTS -> L10n.automatic_replies_audience_contacts(ctx)
        AutomaticReplyAudience.ORGANIZATION -> L10n.automatic_replies_audience_organization(ctx)
        AutomaticReplyAudience.ORGANIZATION_AND_CONTACTS -> L10n.automatic_replies_audience_organization_and_contacts(ctx)
        AutomaticReplyAudience.CONTACTS_IN_ORGANIZATION -> L10n.automatic_replies_audience_contacts_in_organization(ctx)
    }

    fun refusal(ctx: Context, refusal: AutomaticReplyRefusal): String = when (refusal) {
        AutomaticReplyRefusal.NO_MESSAGE -> L10n.automatic_replies_refusal_no_message(ctx)
        AutomaticReplyRefusal.ENDS_BEFORE_START -> L10n.automatic_replies_refusal_ends_before_start(ctx)
        AutomaticReplyRefusal.NEEDS_BOTH_DAYS -> L10n.automatic_replies_refusal_needs_both_days(ctx)
        AutomaticReplyRefusal.NOT_HELD -> L10n.automatic_replies_refusal_not_held(ctx)
    }

    fun formatting(ctx: Context, formatting: AutomaticReplyFormatting): String = when (formatting) {
        AutomaticReplyFormatting.KEPT_UNTIL_EDITED -> L10n.automatic_replies_formatting_kept(ctx)
        AutomaticReplyFormatting.PLAIN_TEXT -> L10n.automatic_replies_formatting_plain(ctx)
    }

    /**
     * The first day as its button says it: the day, with the time it starts at where the reply was
     * set elsewhere with one, on the person's clock ([use24Hour], docs/timestamps.md), else what no
     * first day means.
     */
    fun firstDay(ctx: Context, day: AutomaticReplyDay, locale: Locale, use24Hour: Boolean): String =
        dayWithTime(day, locale, use24Hour) { L10n.automatic_replies_from_time(ctx, it) }
            ?: L10n.automatic_replies_no_first_day(ctx)

    /** The last day as its button says it, as [firstDay] does. */
    fun lastDay(ctx: Context, day: AutomaticReplyDay, locale: Locale, use24Hour: Boolean): String =
        dayWithTime(day, locale, use24Hour) { L10n.automatic_replies_until_time(ctx, it) }
            ?: L10n.automatic_replies_no_last_day(ctx)

    private fun dayWithTime(day: AutomaticReplyDay, locale: Locale, use24Hour: Boolean, time: (String) -> String): String? {
        val date = day.date ?: return null
        val shown = dayText(date, locale)
        return day.time?.let { "$shown ${time(clock(it, use24Hour))}" } ?: shown
    }

    /** The core's `HH:MM` on the person's clock; as given where it is not one. */
    private fun clock(time: String, use24Hour: Boolean): String {
        val parts = time.split(':').mapNotNull { it.toIntOrNull() }
        if (parts.size != 2) return time
        return clockTime(parts[0] * 60 + parts[1], use24Hour)
    }

    /** What the account's rules came to, where the write did something to them. */
    private fun rules(ctx: Context, effect: AutomaticReplyRulesEffect): String = when (effect) {
        AutomaticReplyRulesEffect.SWITCHED_OFF -> L10n.automatic_replies_rules_switched_off(ctx)
        AutomaticReplyRulesEffect.STILL_OFF -> L10n.automatic_replies_rules_still_off(ctx)
        AutomaticReplyRulesEffect.UNKNOWN -> L10n.automatic_replies_rules_unknown(ctx)
    }

    /** What a change came to, a line each: the headline, then what it did to the account's rules. */
    fun outcome(ctx: Context, outcome: AutomaticRepliesOutcome): List<String> = when (val result = outcome.result) {
        is AutomaticReplyResult.Saved -> listOfNotNull(
            when (outcome.change) {
                AutomaticRepliesChangeKind.SAVE -> L10n.automatic_replies_outcome_saved(ctx)
                AutomaticRepliesChangeKind.TURN_OFF -> L10n.automatic_replies_outcome_turned_off(ctx)
            },
            result.rules?.let { rules(ctx, it) },
        )
        AutomaticReplyResult.ChangedElsewhere -> listOf(L10n.automatic_replies_outcome_changed_elsewhere(ctx))
        AutomaticReplyResult.MayHaveSaved -> listOf(L10n.automatic_replies_outcome_may_have_saved(ctx))
        is AutomaticReplyResult.Refused -> listOf(L10n.automatic_replies_outcome_not_saved(ctx), failure(ctx, result.failure))
        AutomaticReplyResult.AccountGone -> listOf(L10n.automatic_replies_outcome_account_gone(ctx))
    }

    /** Whether an outcome reports something that did not go as asked, which is drawn as an error. */
    fun isFailure(outcome: AutomaticRepliesOutcome): Boolean = outcome.result !is AutomaticReplyResult.Saved

    /** An outcome as the page draws it. */
    fun said(ctx: Context, outcome: AutomaticRepliesOutcome) =
        SaidOutcome(outcome.serial, outcome(ctx, outcome), outcome.transient, isFailure(outcome))
}
