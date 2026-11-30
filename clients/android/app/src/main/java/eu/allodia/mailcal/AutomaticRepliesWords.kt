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
import uniffi.mailcal_bindings.AutomaticReplyBound
import uniffi.mailcal_bindings.AutomaticReplyMoment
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
        AutomaticReplyRefusal.END_NOT_AFTER_START -> L10n.automatic_replies_refusal_end_not_after_start(ctx)
        AutomaticReplyRefusal.NEEDS_BOTH_ENDS -> L10n.automatic_replies_refusal_needs_both_ends(ctx)
        AutomaticReplyRefusal.NOT_HELD -> L10n.automatic_replies_refusal_not_held(ctx)
    }

    /** The window's title for one end: Start or End. */
    fun bound(ctx: Context, bound: AutomaticReplyBound): String = when (bound) {
        AutomaticReplyBound.START -> L10n.automatic_replies_start(ctx)
        AutomaticReplyBound.END -> L10n.automatic_replies_end(ctx)
    }

    /** What assistive technology calls an end's day picker. */
    fun dayLabel(ctx: Context, bound: AutomaticReplyBound): String = when (bound) {
        AutomaticReplyBound.START -> L10n.automatic_replies_start_date(ctx)
        AutomaticReplyBound.END -> L10n.automatic_replies_end_date(ctx)
    }

    /** What assistive technology calls an end's time picker. */
    fun timeLabel(ctx: Context, bound: AutomaticReplyBound): String = when (bound) {
        AutomaticReplyBound.START -> L10n.automatic_replies_start_time(ctx)
        AutomaticReplyBound.END -> L10n.automatic_replies_end_time(ctx)
    }

    /** What an end left empty means: the reply runs from the moment it is on, or until it is off. */
    fun none(ctx: Context, bound: AutomaticReplyBound): String = when (bound) {
        AutomaticReplyBound.START -> L10n.automatic_replies_no_start(ctx)
        AutomaticReplyBound.END -> L10n.automatic_replies_no_end(ctx)
    }

    /** An end's day as its button says it, or what no day there means. */
    fun day(ctx: Context, bound: AutomaticReplyBound, moment: AutomaticReplyMoment, locale: Locale): String =
        moment.date?.let { dayText(it, locale) } ?: none(ctx, bound)

    /** An end's time on the person's clock ([use24Hour], docs/timestamps.md); none without a day. */
    fun time(moment: AutomaticReplyMoment, use24Hour: Boolean): String? =
        moment.time?.takeIf { moment.date != null }?.let { clock(it, use24Hour) }

    /** The core's `HH:MM` on the person's clock; as given where it is not one. */
    fun clock(time: String, use24Hour: Boolean): String =
        clockParts(time)?.let { (hour, minute) -> clockTime(hour * 60 + minute, use24Hour) } ?: time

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
