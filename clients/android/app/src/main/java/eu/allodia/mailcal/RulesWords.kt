// Settings → Rules in words: every kind, reason and outcome the core's records carry, worded from
// the catalog (docs/mail-rules.md). The core decides what each one is; this file only says it, and
// says it as the Linux client does, so a support answer quotes one summary on both.
package eu.allodia.mailcal

import android.content.Context
import uniffi.mailcal_bindings.FolderRole
import uniffi.mailcal_bindings.RuleActionKind
import uniffi.mailcal_bindings.RuleActionSummary
import uniffi.mailcal_bindings.RuleConditionKind
import uniffi.mailcal_bindings.RuleConditionSummary
import uniffi.mailcal_bindings.RuleElsewhere
import uniffi.mailcal_bindings.RuleFolder
import uniffi.mailcal_bindings.RuleKept
import uniffi.mailcal_bindings.RuleLoss
import uniffi.mailcal_bindings.RuleLossReason
import uniffi.mailcal_bindings.RulePart
import uniffi.mailcal_bindings.RuleReceiptRow
import uniffi.mailcal_bindings.RuleSizeUnit
import uniffi.mailcal_bindings.RuleSummary
import uniffi.mailcal_bindings.RuleTextOperator
import uniffi.mailcal_bindings.RuleValueRefusal
import uniffi.mailcal_bindings.RulesAccount
import uniffi.mailcal_bindings.RulesFailure
import uniffi.mailcal_bindings.RulesOffer
import uniffi.mailcal_bindings.RulesOutcome
import uniffi.mailcal_bindings.RulesResult

internal object RulesWords {
    /** Between parts of one line: the conditions of a summary, an account and its offer. */
    private const val BETWEEN = " · "

    /** What the picker says beside an account that does not offer rules; nothing for one that does. */
    fun offer(ctx: Context, offer: RulesOffer): String? = when (offer) {
        RulesOffer.OFFERED -> null
        RulesOffer.NOT_OFFERED -> L10n.rules_offer_not_offered(ctx)
        RulesOffer.NOT_CONNECTED -> L10n.rules_offer_not_connected(ctx)
        RulesOffer.NOT_KNOWN_YET -> L10n.rules_offer_not_known_yet(ctx)
    }

    /** An account as the picker lists it: its address, and what it offers where that is not rules. */
    fun account(ctx: Context, account: RulesAccount): String =
        offer(ctx, account.offer)?.let { "${account.email}$BETWEEN$it" } ?: account.email

    fun failure(ctx: Context, failure: RulesFailure): String = when (failure) {
        RulesFailure.UNREACHABLE -> L10n.rules_failure_unreachable(ctx)
        RulesFailure.SIGN_IN -> L10n.rules_failure_sign_in(ctx)
        RulesFailure.NOT_PERMITTED -> L10n.rules_failure_not_permitted(ctx)
        RulesFailure.STORAGE_FULL -> L10n.rules_failure_storage_full(ctx)
        RulesFailure.NOT_ACCEPTED -> L10n.rules_failure_not_accepted(ctx)
        RulesFailure.FAILED -> L10n.rules_failure_failed(ctx)
    }

    fun conditionKind(ctx: Context, kind: RuleConditionKind): String = when (kind) {
        RuleConditionKind.FROM -> L10n.rules_condition_from(ctx)
        RuleConditionKind.TO -> L10n.rules_condition_to(ctx)
        RuleConditionKind.CC -> L10n.rules_condition_cc(ctx)
        RuleConditionKind.TO_OR_CC -> L10n.rules_condition_to_or_cc(ctx)
        RuleConditionKind.SUBJECT -> L10n.rules_condition_subject(ctx)
        RuleConditionKind.BODY -> L10n.rules_condition_body(ctx)
        RuleConditionKind.HEADER -> L10n.rules_condition_header(ctx)
        RuleConditionKind.SENT_TO_ME -> L10n.rules_condition_sent_to_me(ctx)
        RuleConditionKind.HAS_ATTACHMENT -> L10n.rules_condition_has_attachment(ctx)
        RuleConditionKind.LARGER_THAN -> L10n.rules_condition_larger_than(ctx)
        RuleConditionKind.SMALLER_THAN -> L10n.rules_condition_smaller_than(ctx)
        RuleConditionKind.IMPORTANCE_HIGH -> L10n.rules_condition_importance_high(ctx)
        RuleConditionKind.IMPORTANCE_LOW -> L10n.rules_condition_importance_low(ctx)
    }

    fun operator(ctx: Context, operator: RuleTextOperator): String = when (operator) {
        RuleTextOperator.CONTAINS -> L10n.rules_operator_contains(ctx)
        RuleTextOperator.IS -> L10n.rules_operator_is(ctx)
        RuleTextOperator.WORDS -> L10n.rules_operator_words(ctx)
    }

    /** Both units, smallest first: the order the picker draws them in. */
    val sizeUnits = listOf(RuleSizeUnit.KB, RuleSizeUnit.MB)

    /** A size unit as a picker words it. */
    fun sizeUnit(ctx: Context, unit: RuleSizeUnit): String = when (unit) {
        RuleSizeUnit.KB -> L10n.rules_kilobytes(ctx)
        RuleSizeUnit.MB -> L10n.rules_megabytes(ctx)
    }

    fun actionKind(ctx: Context, kind: RuleActionKind): String = when (kind) {
        RuleActionKind.MOVE_TO_FOLDER -> L10n.rules_action_move_to_folder(ctx)
        RuleActionKind.COPY_TO_FOLDER -> L10n.rules_action_copy_to_folder(ctx)
        RuleActionKind.MOVE_TO_TRASH -> L10n.rules_action_move_to_trash(ctx)
        RuleActionKind.MARK_READ -> L10n.rules_action_mark_read(ctx)
        RuleActionKind.FLAG -> L10n.rules_action_flag(ctx)
        RuleActionKind.APPLY_LABEL -> L10n.rules_action_apply_label(ctx)
        RuleActionKind.MARK_IMPORTANCE_HIGH -> L10n.rules_action_mark_importance_high(ctx)
        RuleActionKind.MARK_IMPORTANCE_LOW -> L10n.rules_action_mark_importance_low(ctx)
        RuleActionKind.FORWARD -> L10n.rules_action_forward(ctx)
        RuleActionKind.REDIRECT -> L10n.rules_action_redirect(ctx)
        RuleActionKind.DELETE -> L10n.rules_action_delete(ctx)
    }

    fun refusal(ctx: Context, refusal: RuleValueRefusal): String = when (refusal) {
        RuleValueRefusal.EMPTY -> L10n.rules_refusal_empty(ctx)
        RuleValueRefusal.LINE_BREAK -> L10n.rules_refusal_line_break(ctx)
        RuleValueRefusal.NOT_AN_ADDRESS -> L10n.rules_refusal_not_an_address(ctx)
        RuleValueRefusal.NOT_A_NUMBER -> L10n.rules_refusal_not_a_number(ctx)
        RuleValueRefusal.NOT_A_HEADER_NAME -> L10n.rules_refusal_not_a_header_name(ctx)
    }

    fun lossReason(ctx: Context, reason: RuleLossReason): String = when (reason) {
        RuleLossReason.NOT_EXPRESSIBLE -> L10n.rules_loss_not_expressible(ctx)
        RuleLossReason.APPROXIMATED -> L10n.rules_loss_approximated(ctx)
        RuleLossReason.MISSING_FOLDER -> L10n.rules_loss_missing_folder(ctx)
        RuleLossReason.FORWARD_NOT_ALLOWED -> L10n.rules_loss_forward_not_allowed(ctx)
        RuleLossReason.LIMIT_EXCEEDED -> L10n.rules_loss_limit_exceeded(ctx)
        RuleLossReason.LABEL_BESIDE_ARCHIVE -> L10n.rules_loss_label_beside_archive(ctx)
        RuleLossReason.IN_ERROR -> L10n.rules_loss_in_error(ctx)
        RuleLossReason.OTHER_SERVER -> L10n.rules_loss_other_server(ctx)
        RuleLossReason.NOT_WRITTEN -> L10n.rules_loss_not_written(ctx)
        RuleLossReason.LEFT_BESIDE -> L10n.rules_loss_left_beside(ctx)
    }

    /** A part of a rule by its name, counting rows from 1 as a person does. */
    fun part(ctx: Context, part: RulePart): String = when (part) {
        RulePart.Rule -> L10n.rules_part_rule(ctx)
        RulePart.Mode -> L10n.rules_part_mode(ctx)
        is RulePart.Condition -> L10n.rules_part_condition(ctx, counted(part.index))
        is RulePart.Exception -> L10n.rules_part_exception(ctx, counted(part.index))
        is RulePart.Action -> L10n.rules_part_action(ctx, counted(part.index))
        RulePart.Stop -> L10n.rules_part_stop(ctx)
        RulePart.Enabled -> L10n.rules_part_enabled(ctx)
        RulePart.Name -> L10n.rules_part_name(ctx)
        RulePart.Order -> L10n.rules_part_order(ctx)
    }

    /** A part lost, and why: "Condition 2: This account’s rules cannot do this." */
    fun loss(ctx: Context, loss: RuleLoss): String =
        L10n.rules_loss_line(ctx, part(ctx, loss.part), lossReason(ctx, loss.reason))

    /** How much of a rule was kept; nothing for a rule kept whole. */
    fun kept(ctx: Context, kept: RuleKept): String? = when (kept) {
        RuleKept.WHOLE -> null
        RuleKept.REDUCED -> L10n.rules_kept_reduced(ctx)
        RuleKept.DISABLED -> L10n.rules_kept_disabled(ctx)
        RuleKept.NOT_KEPT -> L10n.rules_kept_not_kept(ctx)
    }

    /** A folder as the picker names it, indented by its depth: the app's own word for a role, else its name. */
    fun folder(ctx: Context, folder: RuleFolder): String = folderLabel(folder.role, folder.name, ctx)

    /**
     * A folder as a summary names it: the app's own word for a role, else its name with the folders
     * it sits inside ("Archive / 2025"), so two folders of one name are told apart.
     */
    fun folderPath(ctx: Context, folder: RuleFolder): String = folderLabel(folder.role, folder.path, ctx)

    /** A role a rule files into by, where no single folder holds it: as that role's folder is named. */
    fun role(ctx: Context, role: FolderRole): String? = folderLabel(role, "", ctx).ifEmpty { null }

    /**
     * The folder a rule names, where the account does not list it: the path it names, else its
     * role, else nothing.
     */
    fun unlisted(ctx: Context, path: String?, role: FolderRole?): String? = path ?: role?.let { role(ctx, it) }

    /**
     * One condition as a kind with its values, never a sentence: "From contains ada@test.local or
     * grace@test.local".
     */
    fun condition(ctx: Context, condition: RuleConditionSummary): String {
        val kind = condition.kind ?: return L10n.rules_summary_unknown_condition(ctx)
        val amount = condition.sizeAmount
        val unit = condition.sizeUnit
        val values = if (amount != null && unit != null) {
            val count = amount.coerceAtMost(Int.MAX_VALUE.toULong()).toInt()
            when (unit) {
                RuleSizeUnit.KB -> L10n.rules_size_kb(ctx, count)
                RuleSizeUnit.MB -> L10n.rules_size_mb(ctx, count)
            }
        } else {
            condition.values.joinToString(" ${L10n.rules_summary_or(ctx)} ")
        }
        return listOfNotNull(
            conditionKind(ctx, kind),
            condition.header,
            condition.operator?.let { operator(ctx, it) },
            values.ifEmpty { null },
        ).joinToString(" ")
    }

    /** One action as a kind with what it names: "Move to folder Archive", "Forward to ada@test.local". */
    fun action(ctx: Context, action: RuleActionSummary): String {
        val kind = action.kind ?: return L10n.rules_summary_unknown_action(ctx)
        val named = if (action.takesFolder) {
            action.folder?.let { folderPath(ctx, it) }
                ?: unlisted(ctx, action.folderPath, action.folderRole)
                ?: L10n.rules_summary_unknown_folder(ctx)
        } else if (action.labels.isNotEmpty()) {
            action.labels.joinToString(", ") { it.name }
        } else {
            action.addresses.joinToString(", ").ifEmpty { null }
        }
        return named?.let { "${actionKind(ctx, kind)} $it" } ?: actionKind(ctx, kind)
    }

    /**
     * What a rule does, a line per list: its conditions, its exceptions, its actions, and whether it
     * stops later rules.
     */
    fun summary(ctx: Context, summary: RuleSummary): List<String> {
        val conditions = summary.conditions.map { condition(ctx, it) }
        val lines = mutableListOf(
            when (conditions.size) {
                0 -> L10n.rules_summary_every_message(ctx)
                1 -> L10n.rules_summary_when(ctx, conditions[0])
                else -> {
                    val list = conditions.joinToString(BETWEEN)
                    if (summary.matchAny) L10n.rules_summary_when_any(ctx, list) else L10n.rules_summary_when_all(ctx, list)
                }
            },
        )
        if (summary.exceptions.isNotEmpty()) {
            lines += L10n.rules_summary_except(ctx, summary.exceptions.joinToString(BETWEEN) { condition(ctx, it) })
        }
        // An editor's preview leaves out what is not filled in yet, actions included.
        if (summary.actions.isNotEmpty()) {
            val actions = summary.actions.joinToString(BETWEEN) { action(ctx, it) }
            lines += if (summary.stop) L10n.rules_summary_then_stop(ctx, actions) else L10n.rules_summary_then(ctx, actions)
        }
        return lines
    }

    /**
     * A rule's title: its name, else what it does, its first condition and its first action as the
     * summary words them ("From has the words bob → Copy to folder Archive / 2026"). A rule kept
     * only as the server's text, which says neither, is a rule without a name.
     */
    fun title(ctx: Context, name: String?, summary: RuleSummary?): String {
        name?.takeIf { it.isNotEmpty() }?.let { return it }
        val then = summary?.actions?.firstOrNull() ?: return L10n.rules_unnamed(ctx)
        val first = summary.conditions.firstOrNull()?.let { condition(ctx, it) } ?: L10n.rules_summary_every_message(ctx)
        return L10n.rules_title_unnamed(ctx, first, action(ctx, then))
    }

    /** A rule a write did not keep whole: its name or its place, how much was kept, each part lost. */
    private fun receipt(ctx: Context, row: RuleReceiptRow): List<String> {
        val rule = row.name?.takeIf { it.isNotEmpty() } ?: L10n.rules_receipt_rule(ctx, counted(row.position))
        val head = kept(ctx, row.kept)?.let { L10n.rules_receipt_line(ctx, rule, it) } ?: rule
        return listOf(head) + row.losses.map { loss(ctx, it) }
    }

    /** What a change came to, a line each: the headline, then any rule not kept whole. */
    fun outcome(ctx: Context, outcome: RulesOutcome): List<String> = when (val result = outcome.result) {
        is RulesResult.Saved -> if (result.notKept.isEmpty()) {
            listOf(L10n.rules_outcome_saved(ctx))
        } else {
            listOf(L10n.rules_outcome_saved_with_losses(ctx)) + result.notKept.flatMap { receipt(ctx, it) }
        }
        is RulesResult.ChangedElsewhere -> listOfNotNull(
            L10n.rules_outcome_changed_elsewhere(ctx),
            when (result.edited) {
                RuleElsewhere.UNTOUCHED -> null
                RuleElsewhere.CHANGED -> L10n.rules_elsewhere_changed(ctx)
                RuleElsewhere.REMOVED -> L10n.rules_outcome_edited_gone(ctx)
            },
        )
        RulesResult.MayHaveSaved -> listOf(L10n.rules_outcome_may_have_saved(ctx))
        is RulesResult.Refused -> listOf(L10n.rules_outcome_not_saved(ctx), failure(ctx, result.failure))
        RulesResult.AccountGone -> listOf(L10n.rules_outcome_account_gone(ctx))
    }

    /** An outcome as the page draws it. */
    fun said(ctx: Context, outcome: RulesOutcome) =
        SaidOutcome(outcome.serial, outcome(ctx, outcome), outcome.transient, isFailure(outcome))

    /** Whether an outcome reports something that did not go as asked, which is drawn as an error. */
    fun isFailure(outcome: RulesOutcome): Boolean = when (val result = outcome.result) {
        is RulesResult.Saved -> result.notKept.isNotEmpty()
        is RulesResult.ChangedElsewhere, RulesResult.MayHaveSaved, is RulesResult.Refused, RulesResult.AccountGone -> true
    }

    /** A row or value at [index], counted from 1 as a person does. */
    fun counted(index: UInt): String = (index.toULong() + 1uL).toString()
}
