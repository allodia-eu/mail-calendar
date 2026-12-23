// Labels in words (docs/labels.md): every state, refusal and outcome the core's records carry,
// worded from the catalog, and what a press in the picker sends. The core decides each one; this
// only says it and passes on what it decided.

import MailcalBindings

enum LabelsWords {
    /// Between an account and what it offers.
    private static let between = " · "

    /// What the picker says beside an account that offers no labels; nothing for one that does.
    static func offer(_ offer: LabelsOffer) -> String? {
        switch offer {
        case .offered: nil
        case .notOffered: L10n.labels_offer_not_offered()
        case .notConnected: L10n.labels_offer_not_connected()
        case .notKnownYet: L10n.labels_offer_not_known_yet()
        }
    }

    /// An account as the picker lists it: its address, and what it lacks where it offers none.
    static func account(_ account: LabelsAccount) -> String {
        offer(account.offer).map { "\(account.email)\(between)\($0)" } ?? account.email
    }

    /// Why a name cannot be given to a label (rule 16).
    static func problem(_ problem: LabelNameProblem) -> String {
        switch problem {
        case .blank: L10n.labels_name_blank()
        case .padded: L10n.labels_name_padded()
        case let .tooLong(max): L10n.labels_name_too_long(max: String(max))
        case .taken: L10n.labels_name_taken()
        case .caseOnly: L10n.labels_name_case_only()
        case .reserved: L10n.labels_name_reserved()
        case .unusable: L10n.labels_name_unusable()
        }
    }

    /// What a change came to (rule 20).
    static func outcome(_ outcome: LabelsOutcome) -> String {
        switch outcome.result {
        case .done:
            switch outcome.change {
            case .create: L10n.labels_outcome_created()
            case .rename: L10n.labels_outcome_renamed()
            case .recolour: L10n.labels_outcome_recoloured()
            case .delete: L10n.labels_outcome_deleted()
            }
        case .queued: L10n.labels_outcome_queued()
        case .mayHaveSaved: L10n.labels_outcome_may_have_saved()
        case let .refused(why): problem(why)
        case .nameTaken: L10n.labels_name_taken()
        case .changedElsewhere: L10n.labels_outcome_changed_elsewhere()
        case let .failed(failure):
            switch failure {
            case .unreachable: L10n.labels_outcome_unreachable()
            case .signIn: L10n.labels_outcome_sign_in()
            case .notPermitted: L10n.labels_outcome_not_permitted()
            case .failed: L10n.labels_outcome_failed()
            }
        case .accountGone: L10n.labels_outcome_account_gone()
        }
    }

    /// Whether an outcome did not go as asked, which is drawn as an error. A change that waits for
    /// the account is said as it is.
    static func isFailure(_ outcome: LabelsOutcome) -> Bool {
        switch outcome.result {
        case .done, .queued: false
        default: true
        }
    }

    /// The question confirming a delete: the mail stays, and what the account adds (rule 17).
    static func deleteMessage(_ note: LabelDeleteNote) -> String {
        let added: String? = switch note {
        case .plain: nil
        case .sublabelsStay: L10n.labels_delete_sublabels_stay()
        case .eventsAndContacts: L10n.labels_delete_events_contacts()
        case .forgetsDeviceName: L10n.labels_delete_device()
        }
        return [L10n.labels_delete_message(), added].compactMap { $0 }.joined(separator: " ")
    }

    /// A swatch as it is spoken: its place in the palette, never its value (rule 11).
    static func colour(index: Int, of count: Int) -> String {
        L10n.labels_colour_number(number: String(index + 1), count: count)
    }

    /// "+N" for the labels a row leaves out, or nothing when it leaves none out (rule 21).
    static func more(_ count: UInt32) -> String? {
        count > 0 ? L10n.labels_more(count: Int(count)) : nil
    }
}

/// What a press in the label picker sends, as the core decided it (docs/labels.md rules 25, 26).
enum LabelPress {
    /// A label pressed: put on where the core says it adds, taken off where it says it removes.
    static func intent(_ label: PickerLabel, rows: [SelectedRow]) -> MessageLabelsIntent {
        label.addsOnPress
            ? .set(rows: rows, add: [label.look.id], remove: [])
            : .set(rows: rows, add: [], remove: [label.look.id])
    }

    /// A name typed into New label…: made, an existing label applied, or nothing where refused.
    static func intent(_ new: NewLabel, rows: [SelectedRow]) -> MessageLabelsIntent? {
        switch new {
        case let .create(name): .newOn(rows: rows, name: name)
        case let .existing(id): .set(rows: rows, add: [id], remove: [])
        case .refused: nil
        }
    }
}
