// Settings → Automatic replies in words: every kind, reason and outcome the core's records carry,
// worded from the catalog (docs/automatic-replies.md). The core decides what each one is; this file
// only says it, as the Linux and Android clients do, so a support answer quotes one line on all.

import MailcalBindings

enum AutomaticRepliesWords {
    /// Between an account and what it offers.
    private static let between = " · "

    /// What the picker says beside an account that offers no automatic reply; nothing for one that
    /// does.
    static func offer(_ offer: AutomaticRepliesOffer) -> String? {
        switch offer {
        case .offered: nil
        case .notOffered: L10n.automatic_replies_offer_not_offered()
        case .notConnected: L10n.automatic_replies_offer_not_connected()
        case .notKnownYet: L10n.automatic_replies_offer_not_known_yet()
        }
    }

    /// An account as the picker lists it: its address, and what it offers where that is not a reply.
    static func account(_ account: AutomaticRepliesAccount) -> String {
        offer(account.offer).map { "\(account.email)\(between)\($0)" } ?? account.email
    }

    static func failure(_ failure: AutomaticRepliesFailure) -> String {
        switch failure {
        case .unreachable: L10n.automatic_replies_failure_unreachable()
        case .signIn: L10n.automatic_replies_failure_sign_in()
        case .notPermitted: L10n.automatic_replies_failure_not_permitted()
        case .storageFull: L10n.automatic_replies_failure_storage_full()
        case .notAccepted: L10n.automatic_replies_failure_not_accepted()
        case .failed: L10n.automatic_replies_failure_failed()
        }
    }

    /// A read that failed once the reply was read: the page keeps it as last read, and says why.
    static func readAgainFailed(_ failure: AutomaticRepliesFailure) -> String {
        "\(L10n.automatic_replies_read_again_failed()) \(Self.failure(failure))"
    }

    static func audience(_ audience: AutomaticReplyAudience) -> String {
        switch audience {
        case .everyone: L10n.automatic_replies_audience_everyone()
        case .contacts: L10n.automatic_replies_audience_contacts()
        case .organization: L10n.automatic_replies_audience_organization()
        case .organizationAndContacts: L10n.automatic_replies_audience_organization_and_contacts()
        case .contactsInOrganization: L10n.automatic_replies_audience_contacts_in_organization()
        }
    }

    static func refusal(_ refusal: AutomaticReplyRefusal) -> String {
        switch refusal {
        case .noMessage: L10n.automatic_replies_refusal_no_message()
        case .endNotAfterStart: L10n.automatic_replies_refusal_end_not_after_start()
        case .needsBothEnds: L10n.automatic_replies_refusal_needs_both_ends()
        case .notHeld: L10n.automatic_replies_refusal_not_held()
        }
    }

    /// The names of one end of the window: the end itself, its day, its time, and what no day means.
    static func bound(_ bound: AutomaticReplyBound) -> MomentNames {
        switch bound {
        case .start:
            MomentNames(
                title: L10n.automatic_replies_start(),
                day: L10n.automatic_replies_start_date(),
                time: L10n.automatic_replies_start_time(),
                none: L10n.automatic_replies_no_start()
            )
        case .end:
            MomentNames(
                title: L10n.automatic_replies_end(),
                day: L10n.automatic_replies_end_date(),
                time: L10n.automatic_replies_end_time(),
                none: L10n.automatic_replies_no_end()
            )
        }
    }

    private static func rules(_ effect: AutomaticReplyRulesEffect) -> String {
        switch effect {
        case .switchedOff: L10n.automatic_replies_rules_switched_off()
        case .stillOff: L10n.automatic_replies_rules_still_off()
        case .unknown: L10n.automatic_replies_rules_unknown()
        }
    }

    /// What a change came to, a line each: the headline, then what it did to the account's rules or
    /// why it was not written.
    static func outcome(_ outcome: AutomaticRepliesOutcome) -> [String] {
        switch outcome.result {
        case let .saved(effect):
            let headline = switch outcome.change {
            case .save: L10n.automatic_replies_outcome_saved()
            case .turnOff: L10n.automatic_replies_outcome_turned_off()
            }
            return [headline] + [effect.map(rules)].compactMap { $0 }
        case .changedElsewhere: return [L10n.automatic_replies_outcome_changed_elsewhere()]
        case .mayHaveSaved: return [L10n.automatic_replies_outcome_may_have_saved()]
        case let .refused(why): return [L10n.automatic_replies_outcome_not_saved(), failure(why)]
        case .accountGone: return [L10n.automatic_replies_outcome_account_gone()]
        }
    }

    /// Whether an outcome reports something that did not go as asked, which is drawn as an error.
    /// The rules switched off are said as they are, not as a failure: the reply was written.
    static func isFailure(_ outcome: AutomaticRepliesOutcome) -> Bool {
        if case .saved = outcome.result { return false }
        return true
    }
}
