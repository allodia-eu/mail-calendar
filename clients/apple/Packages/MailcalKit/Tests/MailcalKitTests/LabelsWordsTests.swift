// Labels in words (docs/labels.md): every state, refusal and outcome Settings → Labels and the
// picker carry, worded from the catalog, and the picker's press as the core decided it.

import MailcalBindings
import Testing

@testable import MailcalUI

private let swatch = Swatch(background: "#eeeeee", text: "#111111", border: "#cccccc")

private func look(_ id: String, _ name: String) -> LabelLook {
    LabelLook(id: id, name: name, coloured: false, colour: nil, light: swatch, dark: swatch)
}

private func outcome(_ change: LabelChangeKind, _ result: LabelsResult) -> LabelsOutcome {
    LabelsOutcome(serial: 1, change: change, result: result, transient: false, fromPicker: false)
}

@Suite struct LabelsWordsTests {
    @Test func everyRefusalIsWorded() {
        #expect(LabelsWords.problem(.blank) == L10n.labels_name_blank())
        #expect(LabelsWords.problem(.padded) == L10n.labels_name_padded())
        #expect(LabelsWords.problem(.tooLong(max: 40)) == L10n.labels_name_too_long(max: "40"))
        #expect(LabelsWords.problem(.taken) == L10n.labels_name_taken())
        #expect(LabelsWords.problem(.caseOnly) == L10n.labels_name_case_only())
        #expect(LabelsWords.problem(.reserved) == L10n.labels_name_reserved())
        #expect(LabelsWords.problem(.unusable) == L10n.labels_name_unusable())
    }

    @Test func anAccountIsItsAddressThenWhatItLacks() {
        let offered = LabelsAccount(accountId: "a", email: "me@test.local", offer: .offered)
        #expect(LabelsWords.account(offered) == "me@test.local")
        let none = LabelsAccount(accountId: "a", email: "me@test.local", offer: .notOffered)
        #expect(LabelsWords.account(none) == "me@test.local · \(L10n.labels_offer_not_offered())")
    }

    @Test func aDoneChangeSaysWhichAndIsNoFailure() {
        let made = outcome(.create, .done)
        #expect(LabelsWords.outcome(made) == L10n.labels_outcome_created())
        #expect(!LabelsWords.isFailure(made))
        #expect(LabelsWords.outcome(outcome(.rename, .done)) == L10n.labels_outcome_renamed())
        #expect(LabelsWords.outcome(outcome(.recolour, .done)) == L10n.labels_outcome_recoloured())
        #expect(LabelsWords.outcome(outcome(.delete, .done)) == L10n.labels_outcome_deleted())
        #expect(!LabelsWords.isFailure(outcome(.delete, .queued)), "waiting is not failing")
    }

    @Test func aRefusedChangeSaysWhy() {
        let refused = outcome(.rename, .refused(problem: .taken))
        #expect(LabelsWords.outcome(refused) == L10n.labels_name_taken())
        #expect(LabelsWords.isFailure(refused))
        #expect(LabelsWords.outcome(outcome(.create, .nameTaken)) == L10n.labels_name_taken())
        #expect(LabelsWords.outcome(outcome(.delete, .changedElsewhere))
            == L10n.labels_outcome_changed_elsewhere())
        #expect(LabelsWords.outcome(outcome(.delete, .failed(failure: .unreachable)))
            == L10n.labels_outcome_unreachable())
        #expect(LabelsWords.outcome(outcome(.delete, .failed(failure: .signIn)))
            == L10n.labels_outcome_sign_in())
        #expect(LabelsWords.outcome(outcome(.delete, .failed(failure: .notPermitted)))
            == L10n.labels_outcome_not_permitted())
        #expect(LabelsWords.outcome(outcome(.delete, .failed(failure: .failed)))
            == L10n.labels_outcome_failed())
        #expect(LabelsWords.outcome(outcome(.delete, .accountGone))
            == L10n.labels_outcome_account_gone())
        #expect(LabelsWords.outcome(outcome(.rename, .mayHaveSaved))
            == L10n.labels_outcome_may_have_saved())
    }

    @Test func aDeleteSaysTheMailStaysAndWhatTheAccountAdds() {
        #expect(LabelsWords.deleteMessage(.plain) == L10n.labels_delete_message())
        #expect(LabelsWords.deleteMessage(.sublabelsStay)
            == "\(L10n.labels_delete_message()) \(L10n.labels_delete_sublabels_stay())")
        #expect(LabelsWords.deleteMessage(.eventsAndContacts)
            == "\(L10n.labels_delete_message()) \(L10n.labels_delete_events_contacts())")
        #expect(LabelsWords.deleteMessage(.forgetsDeviceName)
            == "\(L10n.labels_delete_message()) \(L10n.labels_delete_device())")
    }

    @Test func aSwatchIsSpokenByItsPlace() {
        #expect(LabelsWords.colour(index: 2, of: 10) == L10n.labels_colour_number(number: "3", count: 10))
    }

    @Test func moreIsDrawnOnlyAboveZero() {
        #expect(LabelsWords.more(0) == nil)
        #expect(LabelsWords.more(2) == L10n.labels_more(count: 2))
    }

    @Test func aPressSendsWhatTheCoreDecided() {
        let rows = [SelectedRow.message(account: "a", key: "k")]
        let adds = PickerLabel(look: look("keyword:work", "Work"), state: .mixed, addsOnPress: true)
        #expect(LabelPress.intent(adds, rows: rows)
            == .set(rows: rows, add: ["keyword:work"], remove: []))
        let removes = PickerLabel(look: look("keyword:work", "Work"), state: .on, addsOnPress: false)
        #expect(LabelPress.intent(removes, rows: rows)
            == .set(rows: rows, add: [], remove: ["keyword:work"]))
    }

    @Test func aNewNameIsMadeAppliedOrRefusedAsTheCoreSays() {
        let rows = [SelectedRow.message(account: "a", key: "k")]
        #expect(LabelPress.intent(.create(name: "Trips"), rows: rows) == .newOn(rows: rows, name: "Trips"))
        #expect(LabelPress.intent(.existing(id: "keyword:trips"), rows: rows)
            == .set(rows: rows, add: ["keyword:trips"], remove: []))
        #expect(LabelPress.intent(.refused(problem: .blank), rows: rows) == nil)
    }
}
