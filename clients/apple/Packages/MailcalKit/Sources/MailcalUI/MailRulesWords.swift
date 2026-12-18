// Settings → Rules in words: every kind, reason and outcome the core's records carry, worded from
// the catalog (docs/mail-rules.md). The core decides what each one is; this file only says it, and
// says it as the Linux and Android clients do, so a support answer quotes one summary on all.

import MailcalBindings

enum MailRulesWords {
    /// Between parts of one line: the conditions of a summary, an account and its offer.
    private static let between = " · "

    /// What the picker says beside an account that does not offer rules; nothing for one that does.
    static func offer(_ offer: RulesOffer) -> String? {
        switch offer {
        case .offered: nil
        case .notOffered: L10n.rules_offer_not_offered()
        case .notConnected: L10n.rules_offer_not_connected()
        case .notKnownYet: L10n.rules_offer_not_known_yet()
        }
    }

    /// An account as the picker lists it: its address, and what it offers where that is not rules.
    static func account(_ account: RulesAccount) -> String {
        offer(account.offer).map { "\(account.email)\(between)\($0)" } ?? account.email
    }

    static func failure(_ failure: RulesFailure) -> String {
        switch failure {
        case .unreachable: L10n.rules_failure_unreachable()
        case .signIn: L10n.rules_failure_sign_in()
        case .notPermitted: L10n.rules_failure_not_permitted()
        case .storageFull: L10n.rules_failure_storage_full()
        case .notAccepted: L10n.rules_failure_not_accepted()
        case .failed: L10n.rules_failure_failed()
        }
    }

    static func conditionKind(_ kind: RuleConditionKind) -> String {
        switch kind {
        case .from: L10n.rules_condition_from()
        case .to: L10n.rules_condition_to()
        case .cc: L10n.rules_condition_cc()
        case .toOrCc: L10n.rules_condition_to_or_cc()
        case .subject: L10n.rules_condition_subject()
        case .body: L10n.rules_condition_body()
        case .header: L10n.rules_condition_header()
        case .sentToMe: L10n.rules_condition_sent_to_me()
        case .hasAttachment: L10n.rules_condition_has_attachment()
        case .largerThan: L10n.rules_condition_larger_than()
        case .smallerThan: L10n.rules_condition_smaller_than()
        case .importanceHigh: L10n.rules_condition_importance_high()
        case .importanceLow: L10n.rules_condition_importance_low()
        }
    }

    static func `operator`(_ op: RuleTextOperator) -> String {
        switch op {
        case .contains: L10n.rules_operator_contains()
        case .is: L10n.rules_operator_is()
        case .words: L10n.rules_operator_words()
        }
    }

    static func actionKind(_ kind: RuleActionKind) -> String {
        switch kind {
        case .moveToFolder: L10n.rules_action_move_to_folder()
        case .copyToFolder: L10n.rules_action_copy_to_folder()
        case .moveToTrash: L10n.rules_action_move_to_trash()
        case .markRead: L10n.rules_action_mark_read()
        case .flag: L10n.rules_action_flag()
        case .applyLabel: L10n.rules_action_apply_label()
        case .markImportanceHigh: L10n.rules_action_mark_importance_high()
        case .markImportanceLow: L10n.rules_action_mark_importance_low()
        case .forward: L10n.rules_action_forward()
        case .redirect: L10n.rules_action_redirect()
        case .delete: L10n.rules_action_delete()
        }
    }

    static func refusal(_ refusal: RuleValueRefusal) -> String {
        switch refusal {
        case .empty: L10n.rules_refusal_empty()
        case .lineBreak: L10n.rules_refusal_line_break()
        case .notAnAddress: L10n.rules_refusal_not_an_address()
        case .notANumber: L10n.rules_refusal_not_a_number()
        case .notAHeaderName: L10n.rules_refusal_not_a_header_name()
        }
    }

    static func lossReason(_ reason: RuleLossReason) -> String {
        switch reason {
        case .notExpressible: L10n.rules_loss_not_expressible()
        case .approximated: L10n.rules_loss_approximated()
        case .missingFolder: L10n.rules_loss_missing_folder()
        case .forwardNotAllowed: L10n.rules_loss_forward_not_allowed()
        case .limitExceeded: L10n.rules_loss_limit_exceeded()
        case .labelBesideArchive: L10n.rules_loss_label_beside_archive()
        case .inError: L10n.rules_loss_in_error()
        case .otherServer: L10n.rules_loss_other_server()
        case .notWritten: L10n.rules_loss_not_written()
        case .leftBeside: L10n.rules_loss_left_beside()
        }
    }

    /// A part of a rule by its name, counting rows from 1 as a person does.
    static func part(_ part: RulePart) -> String {
        switch part {
        case .rule: L10n.rules_part_rule()
        case .mode: L10n.rules_part_mode()
        case let .condition(index): L10n.rules_part_condition(number: counted(index))
        case let .exception(index): L10n.rules_part_exception(number: counted(index))
        case let .action(index): L10n.rules_part_action(number: counted(index))
        case .stop: L10n.rules_part_stop()
        case .enabled: L10n.rules_part_enabled()
        case .name: L10n.rules_part_name()
        case .order: L10n.rules_part_order()
        }
    }

    /// A part lost, and why: "Condition 2: This account’s rules cannot do this."
    static func loss(_ loss: RuleLoss) -> String {
        L10n.rules_loss_line(part: part(loss.part), reason: lossReason(loss.reason))
    }

    /// How much of a rule was kept; nothing for a rule kept whole.
    static func kept(_ kept: RuleKept) -> String? {
        switch kept {
        case .whole: nil
        case .reduced: L10n.rules_kept_reduced()
        case .disabled: L10n.rules_kept_disabled()
        case .notKept: L10n.rules_kept_not_kept()
        }
    }

    /// A folder as the picker lists it: the app's own word for a role, else its own name.
    static func folder(_ folder: RuleFolder) -> String {
        folderLabel(role: folder.role, name: folder.name)
    }

    /// A folder as a summary and the closed picker name it: the app's own word for a role, else its
    /// name with the folders it sits inside ("Archive / 2025"), so two of one name are told apart.
    static func folderPath(_ folder: RuleFolder) -> String {
        folderLabel(role: folder.role, name: folder.path)
    }

    /// A role a rule files into by, where no single folder holds it: as that role's folder is named.
    static func role(_ role: FolderRole) -> String? {
        let word = folderLabel(role: role, name: "")
        return word.isEmpty ? nil : word
    }

    /// The folder a rule names where the account does not list it: the path it names, else its
    /// role, else nothing.
    static func unlisted(path: String?, role: FolderRole?) -> String? {
        path ?? role.flatMap(Self.role)
    }

    /// Both units, smallest first: the order the picker draws them in.
    static let sizeUnits: [RuleSizeUnit] = [.kb, .mb]

    /// A size unit as a picker words it.
    static func sizeUnit(_ unit: RuleSizeUnit) -> String {
        switch unit {
        case .kb: return L10n.rules_kilobytes()
        case .mb: return L10n.rules_megabytes()
        }
    }

    /// One condition as a kind with its values, never a sentence: "From contains ada@test.local or
    /// grace@test.local".
    static func condition(_ condition: RuleConditionSummary) -> String {
        guard let kind = condition.kind else { return L10n.rules_summary_unknown_condition() }
        let values: String
        if let unit = condition.sizeUnit, let amount = condition.sizeAmount {
            switch unit {
            case .kb: values = L10n.rules_size_kb(count: Int(clamping: amount))
            case .mb: values = L10n.rules_size_mb(count: Int(clamping: amount))
            }
        } else {
            values = condition.values.joined(separator: " \(L10n.rules_summary_or()) ")
        }
        return [
            conditionKind(kind),
            condition.header,
            condition.operator.map(Self.operator),
            values.isEmpty ? nil : values,
        ].compactMap { $0 }.joined(separator: " ")
    }

    /// One action as a kind with what it names: "Move to folder Archive", "Forward to ada@test.local".
    static func action(_ action: RuleActionSummary) -> String {
        guard let kind = action.kind else { return L10n.rules_summary_unknown_action() }
        let named: String?
        if action.takesFolder {
            named = action.folder.map(folderPath)
                ?? unlisted(path: action.folderPath, role: action.folderRole)
                ?? L10n.rules_summary_unknown_folder()
        } else if !action.labels.isEmpty {
            named = action.labels.map(\.name).joined(separator: ", ")
        } else {
            let addresses = action.addresses.joined(separator: ", ")
            named = addresses.isEmpty ? nil : addresses
        }
        return named.map { "\(actionKind(kind)) \($0)" } ?? actionKind(kind)
    }

    /// One action in a summary line. A label action is its kind alone: its labels are drawn as
    /// chips beside the lines (`labels`), as a label is drawn elsewhere (mail-rules.md rule 26).
    private static func summaryAction(_ summary: RuleActionSummary) -> String {
        guard !summary.labels.isEmpty, let kind = summary.kind else { return action(summary) }
        return actionKind(kind)
    }

    /// The labels a rule applies, in the order the core gives them, for the chips beside its summary.
    static func labels(_ summary: RuleSummary) -> [RuleLabel] {
        summary.actions.flatMap(\.labels)
    }

    /// What a rule does, a line per list: its conditions, its exceptions, its actions, and whether it
    /// stops later rules.
    static func summary(_ summary: RuleSummary) -> [String] {
        let conditions = summary.conditions.map(condition)
        var lines: [String]
        switch conditions.count {
        case 0: lines = [L10n.rules_summary_every_message()]
        case 1: lines = [L10n.rules_summary_when(list: conditions[0])]
        default:
            let list = conditions.joined(separator: between)
            lines = [summary.matchAny
                ? L10n.rules_summary_when_any(list: list) : L10n.rules_summary_when_all(list: list)]
        }
        if !summary.exceptions.isEmpty {
            let list = summary.exceptions.map(condition).joined(separator: between)
            lines.append(L10n.rules_summary_except(list: list))
        }
        // An editor's preview leaves out what is not filled in yet, actions included.
        if !summary.actions.isEmpty {
            let list = summary.actions.map(summaryAction).joined(separator: between)
            lines.append(summary.stop
                ? L10n.rules_summary_then_stop(list: list) : L10n.rules_summary_then(list: list))
        }
        return lines
    }

    /// A rule's title: its name, else what it does, its first condition and its first action as the
    /// summary words them ("From has the words bob → Copy to folder Archive / 2026"). A rule kept
    /// only as the server's text, which says neither, is a rule without a name.
    static func title(name: String?, summary: RuleSummary?) -> String {
        if let name, !name.isEmpty { return name }
        guard let summary, let then = summary.actions.first else { return L10n.rules_unnamed() }
        let first = summary.conditions.first.map(condition) ?? L10n.rules_summary_every_message()
        return L10n.rules_title_unnamed(when: first, then: action(then))
    }

    /// A rule a write did not keep whole: its name or its place, how much was kept, each part lost.
    private static func receipt(_ row: RuleReceiptRow) -> [String] {
        let rule = row.name.flatMap { $0.isEmpty ? nil : $0 }
            ?? L10n.rules_receipt_rule(number: counted(row.position))
        let head = kept(row.kept).map { L10n.rules_receipt_line(rule: rule, kept: $0) } ?? rule
        return [head] + row.losses.map(loss)
    }

    /// What a change came to, a line each: the headline, then any rule not kept whole.
    static func outcome(_ outcome: RulesOutcome) -> [String] {
        switch outcome.result {
        case let .saved(notKept):
            notKept.isEmpty
                ? [L10n.rules_outcome_saved()]
                : [L10n.rules_outcome_saved_with_losses()] + notKept.flatMap(receipt)
        case let .changedElsewhere(edited):
            [L10n.rules_outcome_changed_elsewhere()] + {
                switch edited {
                case .untouched: []
                case .changed: [L10n.rules_elsewhere_changed()]
                case .removed: [L10n.rules_outcome_edited_gone()]
                }
            }()
        case .mayHaveSaved: [L10n.rules_outcome_may_have_saved()]
        case let .refused(failure): [L10n.rules_outcome_not_saved(), self.failure(failure)]
        case .accountGone: [L10n.rules_outcome_account_gone()]
        }
    }

    /// Whether an outcome reports something that did not go as asked, which is drawn as an error.
    static func isFailure(_ outcome: RulesOutcome) -> Bool {
        if case let .saved(notKept) = outcome.result { return !notKept.isEmpty }
        return true
    }

    /// What a label picker shows closed: the label's whole name, a label the account no longer
    /// lists included, or "Choose a label" while none is chosen.
    static func labelChoice(_ label: RuleLabel) -> String {
        label.chosen ? label.name : L10n.rules_choose_label()
    }

    /// A row or value at `index`, counted from 1 as a person does.
    static func counted(_ index: UInt32) -> String {
        String(UInt64(index) + 1)
    }
}
