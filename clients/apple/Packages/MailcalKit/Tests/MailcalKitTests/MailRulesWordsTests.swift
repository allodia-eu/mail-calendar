// How Settings → Rules words the core's records (docs/mail-rules.md rules 5, 14, 15 and 21): a
// summary, a rule's title and what a change came to, said as the Linux and Android clients say them.

import MailcalBindings
import Testing

@testable import MailcalUI

private func condition(
    _ kind: RuleConditionKind?, _ op: RuleTextOperator? = .contains, _ values: [String] = [],
    header: String? = nil, size: UInt64? = nil, unit: RuleSizeUnit = .kb
) -> RuleConditionSummary {
    RuleConditionSummary(
        kind: kind, operator: op, header: header, values: values,
        sizeUnit: size == nil ? nil : unit, sizeAmount: size)
}

private func action(
    _ kind: RuleActionKind?, folder: RuleFolder? = nil, path: String? = nil, role: FolderRole? = nil,
    addresses: [String] = [], labels: [RuleLabel] = []
) -> RuleActionSummary {
    let files = kind == .moveToFolder || kind == .copyToFolder
    return RuleActionSummary(
        kind: kind, takesFolder: files, folder: folder, folderPath: path, folderRole: role,
        addresses: addresses, labels: labels)
}

private func ruleLabel(_ name: String, known: Bool = true, chosen: Bool = true) -> RuleLabel {
    let swatch = Swatch(background: "#eeeeee", text: "#111111", border: "#cccccc")
    return RuleLabel(
        id: chosen ? "category:\(name)" : "", name: name, known: known, chosen: chosen,
        coloured: false, colour: nil, light: swatch, dark: swatch)
}

private func summary(
    _ conditions: [RuleConditionSummary], _ actions: [RuleActionSummary], any: Bool = false,
    exceptions: [RuleConditionSummary] = [], stop: Bool = false
) -> RuleSummary {
    RuleSummary(matchAny: any, conditions: conditions, exceptions: exceptions, actions: actions, stop: stop)
}

private let archive2025 = RuleFolder(key: "k", name: "2025", path: "Archive / 2025", role: nil, depth: 1)

@Suite struct MailRulesWordsTests {
    @Test func aConditionIsItsKindHeaderOperatorAndValuesJoinedByOr() {
        let from = condition(.from, .contains, ["ada@test.local", "grace@test.local"])
        #expect(MailRulesWords.condition(from) == [
            L10n.rules_condition_from(), L10n.rules_operator_contains(),
            "ada@test.local \(L10n.rules_summary_or()) grace@test.local",
        ].joined(separator: " "))
        let header = condition(.header, .is, ["yes"], header: "X-Spam")
        #expect(MailRulesWords.condition(header)
            == "\(L10n.rules_condition_header()) X-Spam \(L10n.rules_operator_is()) yes")
        let size = condition(.largerThan, nil, ["2048"], size: 2048)
        #expect(MailRulesWords.condition(size)
            == "\(L10n.rules_condition_larger_than()) \(L10n.rules_size_kb(count: 2048))")
        let megabytes = condition(.largerThan, nil, ["5"], size: 5, unit: .mb)
        #expect(MailRulesWords.condition(megabytes)
            == "\(L10n.rules_condition_larger_than()) \(L10n.rules_size_mb(count: 5))")
        #expect(MailRulesWords.sizeUnit(.kb) == L10n.rules_kilobytes())
        #expect(MailRulesWords.sizeUnit(.mb) == L10n.rules_megabytes())
        #expect(MailRulesWords.condition(condition(.hasAttachment, nil)) == L10n.rules_condition_has_attachment())
        #expect(MailRulesWords.condition(condition(nil)) == L10n.rules_summary_unknown_condition())
    }

    @Test func anActionNamesItsFolderByRoleOrPathElseThePathTheRuleNames() {
        #expect(MailRulesWords.action(action(.moveToFolder, folder: archive2025))
            == "\(L10n.rules_action_move_to_folder()) Archive / 2025")
        let trash = RuleFolder(key: "t", name: "Deleted", path: "Deleted", role: .trash, depth: 0)
        #expect(MailRulesWords.action(action(.copyToFolder, folder: trash))
            == "\(L10n.rules_action_copy_to_folder()) \(L10n.folder_trash())")
        #expect(MailRulesWords.action(action(.moveToFolder, path: "Old/Stuff"))
            == "\(L10n.rules_action_move_to_folder()) Old/Stuff")
        #expect(MailRulesWords.action(action(.moveToFolder, role: .archive))
            == "\(L10n.rules_action_move_to_folder()) \(L10n.folder_archive())")
        #expect(MailRulesWords.action(action(.moveToFolder))
            == "\(L10n.rules_action_move_to_folder()) \(L10n.rules_summary_unknown_folder())")
        #expect(MailRulesWords.action(action(.forward, addresses: ["a@test.local", "b@test.local"]))
            == "\(L10n.rules_action_forward()) a@test.local, b@test.local")
        #expect(MailRulesWords.action(action(.applyLabel, labels: [ruleLabel("Work"), ruleLabel("Receipts")]))
            == "\(L10n.rules_action_apply_label()) Work, Receipts")
        #expect(MailRulesWords.action(action(.markRead)) == L10n.rules_action_mark_read())
        #expect(MailRulesWords.action(action(nil)) == L10n.rules_summary_unknown_action())
    }

    @Test func aSummarySaysEveryMessageWhenAndThen() {
        let read = action(.markRead)
        #expect(MailRulesWords.summary(summary([], [read])) == [
            L10n.rules_summary_every_message(), L10n.rules_summary_then(list: L10n.rules_action_mark_read()),
        ])
        let from = condition(.from, .contains, ["bob"])
        #expect(MailRulesWords.summary(summary([from], [read], stop: true)) == [
            L10n.rules_summary_when(list: MailRulesWords.condition(from)),
            L10n.rules_summary_then_stop(list: L10n.rules_action_mark_read()),
        ])
    }

    @Test func aSummarySaysHowSeveralConditionsCombineAndTheExceptions() {
        let from = condition(.from, .contains, ["bob"])
        let subject = condition(.subject, .is, ["hi"])
        let both = "\(MailRulesWords.condition(from)) · \(MailRulesWords.condition(subject))"
        let any = MailRulesWords.summary(summary([from, subject], [action(.flag)], any: true, exceptions: [from]))
        #expect(any[0] == L10n.rules_summary_when_any(list: both))
        #expect(any[1] == L10n.rules_summary_except(list: MailRulesWords.condition(from)))
        let all = MailRulesWords.summary(summary([from, subject], [action(.flag)]))
        #expect(all[0] == L10n.rules_summary_when_all(list: both))
    }

    @Test func aPreviewNotFilledInLeavesTheActionsOut() {
        #expect(MailRulesWords.summary(summary([], [])) == [L10n.rules_summary_every_message()])
    }

    @Test func anUnnamedRuleIsTitledByItsFirstConditionAndFirstAction() {
        let from = condition(.from, .words, ["bob"])
        let copy = action(.copyToFolder, folder: archive2025)
        #expect(MailRulesWords.title(name: "Newsletters", summary: nil) == "Newsletters")
        #expect(MailRulesWords.title(name: "", summary: summary([from], [copy]))
            == L10n.rules_title_unnamed(when: MailRulesWords.condition(from), then: MailRulesWords.action(copy)))
        #expect(MailRulesWords.title(name: nil, summary: summary([], [copy]))
            == L10n.rules_title_unnamed(when: L10n.rules_summary_every_message(), then: MailRulesWords.action(copy)))
        // Kept as the server's own text: it says neither.
        #expect(MailRulesWords.title(name: nil, summary: nil) == L10n.rules_unnamed())
    }

    @Test func anAccountSaysWhatItOffersOnlyWhenItIsNotRules() {
        let offered = RulesAccount(accountId: "a", email: "ada@test.local", offer: .offered)
        #expect(MailRulesWords.account(offered) == "ada@test.local")
        let not = RulesAccount(accountId: "a", email: "ada@test.local", offer: .notOffered)
        #expect(MailRulesWords.account(not) == "ada@test.local · \(L10n.rules_offer_not_offered())")
    }

    @Test func partsCountFromOne() {
        #expect(MailRulesWords.part(.condition(index: 0)) == L10n.rules_part_condition(number: "1"))
        #expect(MailRulesWords.loss(RuleLoss(part: .action(index: 2), reason: .missingFolder))
            == L10n.rules_loss_line(part: L10n.rules_part_action(number: "3"), reason: L10n.rules_loss_missing_folder()))
    }

    @Test func aSaveKeptWholeSaysSavedAndIsNoFailure() {
        let outcome = RulesOutcome(serial: 1, change: .save, result: .saved(notKept: []), transient: true)
        #expect(MailRulesWords.outcome(outcome) == [L10n.rules_outcome_saved()])
        #expect(!MailRulesWords.isFailure(outcome))
    }

    @Test func aSaveNotKeptWholeNamesEachRuleByNameOrPlaceAndWhatItLost() {
        let rows = [
            RuleReceiptRow(position: 1, name: nil, kept: .reduced,
                           losses: [RuleLoss(part: .condition(index: 0), reason: .notExpressible)]),
            RuleReceiptRow(position: 0, name: "Bills", kept: .disabled, losses: []),
        ]
        let outcome = RulesOutcome(serial: 2, change: .save, result: .saved(notKept: rows), transient: false)
        #expect(MailRulesWords.outcome(outcome) == [
            L10n.rules_outcome_saved_with_losses(),
            L10n.rules_receipt_line(rule: L10n.rules_receipt_rule(number: "2"), kept: L10n.rules_kept_reduced()),
            L10n.rules_loss_line(part: L10n.rules_part_condition(number: "1"), reason: L10n.rules_loss_not_expressible()),
            L10n.rules_receipt_line(rule: "Bills", kept: L10n.rules_kept_disabled()),
        ])
        #expect(MailRulesWords.isFailure(outcome))
    }

    @Test func theOtherOutcomesSayWhatHappened() {
        func words(_ result: RulesResult) -> [String] {
            MailRulesWords.outcome(RulesOutcome(serial: 3, change: .save, result: result, transient: false))
        }
        #expect(words(.changedElsewhere(edited: .untouched)) == [L10n.rules_outcome_changed_elsewhere()])
        #expect(words(.changedElsewhere(edited: .changed))
            == [L10n.rules_outcome_changed_elsewhere(), L10n.rules_elsewhere_changed()])
        #expect(words(.changedElsewhere(edited: .removed))
            == [L10n.rules_outcome_changed_elsewhere(), L10n.rules_outcome_edited_gone()])
        #expect(words(.mayHaveSaved) == [L10n.rules_outcome_may_have_saved()])
        #expect(words(.refused(failure: .unreachable))
            == [L10n.rules_outcome_not_saved(), L10n.rules_failure_unreachable()])
        #expect(words(.accountGone) == [L10n.rules_outcome_account_gone()])
    }

    /// A summary names a label action by its kind; its labels are drawn as chips beside the lines
    /// (mail-rules.md rule 26), in the order the core gives them. A title is text, so it names them.
    @Test func aSummaryLeavesItsLabelsToTheChipsAndATitleNamesThem() {
        let apply = action(.applyLabel, labels: [ruleLabel("Work"), ruleLabel("Receipts")])
        let rule = summary([], [apply, action(.markRead)])
        let lines = MailRulesWords.summary(rule)
        #expect(lines.last == L10n.rules_summary_then(
            list: [L10n.rules_action_apply_label(), L10n.rules_action_mark_read()]
                .joined(separator: " · ")))
        #expect(!lines.joined().contains("Work"))
        #expect(MailRulesWords.labels(rule).map(\.name) == ["Work", "Receipts"])
        #expect(MailRulesWords.title(name: nil, summary: rule).contains("Work, Receipts"))
    }

    /// A rule's label is drawn from the look the core gives it, field for field.
    @Test func aRuleLabelIsDrawnFromTheCoresLook() {
        let light = Swatch(background: "#dbeafe", text: "#1e3a8a", border: "#93c5fd")
        let dark = Swatch(background: "#1e3a8a", text: "#dbeafe", border: "#3b82f6")
        let label = RuleLabel(
            id: "category:Work", name: "Work", known: true, chosen: true,
            coloured: true, colour: "#3b82f6", light: light, dark: dark)
        #expect(label.look == LabelLook(
            id: "category:Work", name: "Work", coloured: true, colour: "#3b82f6", light: light, dark: dark))
    }

    @Test func aLabelPickerShowsItsLabelByNameOrAsksForOne() {
        #expect(MailRulesWords.labelChoice(ruleLabel("Work")) == "Work")
        #expect(MailRulesWords.labelChoice(ruleLabel("Gone", known: false)) == "Gone")
        #expect(MailRulesWords.labelChoice(ruleLabel("", chosen: false)) == L10n.rules_choose_label())
    }

    @Test func aLabelPickerSelectsItsLabelAmongTheOfferedOnly() {
        let offered = [ruleLabel("Receipts"), ruleLabel("Work")]
        #expect(MailRuleLabelPickers.chosenIndex(ruleLabel("Work"), in: offered) == 1)
        #expect(MailRuleLabelPickers.chosenIndex(ruleLabel("Gone", known: false), in: offered) == -1)
        #expect(MailRuleLabelPickers.chosenIndex(ruleLabel("", chosen: false), in: offered) == -1)
    }

    @Test func aLabelAnotherPickerOfTheRowHoldsIsNoPick() {
        let row = [ruleLabel("Receipts"), ruleLabel("", chosen: false), ruleLabel("Work")]
        #expect(MailRuleLabelPickers.heldElsewhere(row, besides: 0) == ["category:Work"])
        #expect(MailRuleLabelPickers.heldElsewhere(row, besides: 1) == ["category:Receipts", "category:Work"])
    }
}
