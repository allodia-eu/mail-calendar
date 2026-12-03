// What Settings → Accounts' list says about an account, decided from its snapshot entry alone
// (docs/accounts.md rules 11 to 13), so each rule is tested without a view, and the catalog's words
// for what the core decides on an account's page (`account_page`), which carries no rule here.

import MailcalBindings

enum AccountSettingsRules {
    private static let primary: [AccountCapability] = [.mail, .calendar, .contacts]

    /// The uses the account is used for, working or waiting on a permission, in the snapshot's
    /// order.
    static func inUse(_ entry: AccountEntry) -> [AccountCapability] {
        entry.uses.filter { works($0.state) }.map(\.capability)
    }

    /// Whether the account is used for a use in `state`: on, or waiting on the provider's
    /// permission. A use the server does not offer is not one, whatever was chosen.
    private static func works(_ state: CapabilityState) -> Bool {
        state == .on || state == .needsPermission
    }

    /// The links the account holds, in the order the list row names them.
    static func linked(
        _ entry: AccountEntry
    ) -> [(use: AccountCapability, account: LinkedAccount)] {
        [
            (AccountCapability.calendar, entry.links.calendar),
            (.contacts, entry.links.contacts),
            (.mail, entry.links.mail),
        ].compactMap { use, link in link.map { (use, $0) } }
    }

    /// Whether a use the account is used for waits on the provider's permission.
    static func needsPermission(_ entry: AccountEntry) -> Bool {
        entry.uses.contains { $0.state == .needsPermission }
    }

    /// The uses waiting on the provider's permission, for what a sign-in that withheld some of
    /// them ends with.
    static func withheld(_ entry: AccountEntry) -> [AccountCapability] {
        entry.uses.filter { $0.state == .needsPermission }.map(\.capability)
    }

    /// The accounts that lose their link when this one is removed, joined for the confirmation;
    /// `nil` when none does.
    static func unlinked(_ entry: AccountEntry) -> String? {
        entry.linkedFrom.isEmpty
            ? nil : entry.linkedFrom.map { AccountSettingsLabels.name($0) }.joined(separator: ", ")
    }
}

/// The catalog's words for the decisions above.
enum AccountSettingsLabels {
    /// An account's kind, as the setup screen names the same choice.
    static func kind(_ kind: AccountKind) -> String {
        switch kind {
        case .imap: L10n.setup_account_type_password()
        case .dav: L10n.account_kind_dav()
        case .jmap: L10n.setup_account_type_jmap()
        case .microsoft: L10n.setup_account_type_microsoft()
        case .google: L10n.setup_account_type_google()
        }
    }

    /// What a person reads an account by: its address, with what tells it apart from another
    /// account with the same address (docs/accounts.md rule 8).
    static func name(address: String, distinction: AccountDistinction?) -> String {
        switch distinction {
        case nil: address
        case let .kind(accountKind):
            L10n.settings_account_distinguished(address: address, detail: kind(accountKind))
        case let .server(host):
            L10n.settings_account_distinguished(address: address, detail: host)
        }
    }

    static func name(_ account: LinkedAccount) -> String {
        name(address: account.address, distinction: account.distinction)
    }

    static func name(_ entry: AccountEntry) -> String {
        name(address: entry.address, distinction: entry.distinction)
    }

    /// The account's kind, as its row and its page say it under the address. Where another account
    /// shares its address and its kind, the server's host follows: the kind alone would not tell
    /// the two apart.
    static func kindLine(_ entry: AccountEntry) -> String {
        guard case let .server(host) = entry.distinction else { return kind(entry.kind) }
        return "\(kind(entry.kind)) · \(host)"
    }

    /// A use's name, as the main window's sections name it.
    static func use(_ capability: AccountCapability) -> String {
        switch capability {
        case .mail: L10n.nav_mail()
        case .calendar: L10n.nav_calendar()
        case .contacts: L10n.nav_contacts()
        case .colleagues: L10n.account_use_colleagues()
        case .sharedMailboxes: L10n.account_use_shared_mailboxes()
        case .meetings: L10n.account_use_meetings()
        }
    }

    /// The list row's lines under the address: the kind and what the account is used for, what it
    /// is linked to, and whether something needs the person.
    static func summary(_ entry: AccountEntry) -> [String] {
        let uses = AccountSettingsRules.inUse(entry).map(use).joined(separator: ", ")
        var lines = ["\(kindLine(entry)) · \(uses)"]
        lines += AccountSettingsRules.linked(entry).map {
            L10n.settings_account_linked_line(capability: use($0.use), address: name($0.account))
        }
        if AccountSettingsRules.needsPermission(entry) {
            lines.append(L10n.settings_account_needs_permission())
        }
        return lines
    }

    /// The line under a use's switch: what is wrong with the use, then why it cannot be pressed,
    /// so neither hides the other. `nil` when there is nothing to say.
    static func note(_ toggle: AccountUseSwitch) -> String? {
        let status: String? = switch toggle.status {
        case let .problem(problem): problemNote(problem, calendar: toggle.capability == .calendar)
        case .withheld: L10n.settings_account_use_withheld()
        case nil: nil
        }
        let blocked = toggle.blocked.map(blockNote)
        let lines = [status, blocked].compactMap { $0 }
        return lines.isEmpty ? nil : lines.joined(separator: "\n")
    }

    /// Why a use's switch cannot be pressed.
    static func blockNote(_ block: AccountUseBlock) -> String {
        switch block {
        case .lastUse: L10n.settings_account_use_last()
        case .needsContacts: L10n.settings_account_colleagues_needs_contacts()
        case .needsMailOrCalendar: L10n.settings_account_shared_needs_mail()
        case .notOffered: L10n.settings_account_use_not_offered()
        case .needsServer: L10n.settings_account_use_needs_endpoint()
        }
    }

    /// What a change on an account's page came to, when the core says it needs saying: what did
    /// not take, a sign-in that worked while its provider still withholds a use, or uses a
    /// separate sign-in moved to an account of their own.
    static func changeFailed(_ notice: AccountChangeNotice) -> AccountPageAlert {
        switch notice {
        case let .useFailed(_, _, refusal), let .linkFailed(_, refusal):
            AccountPageAlert(
                title: L10n.settings_account_change_failed_title(), detail: refused(refusal))
        case let .removeFailed(detail):
            AccountPageAlert(title: L10n.remove_account_failed(error: detail), detail: "")
        case let .serversFailed(refusal):
            AccountPageAlert(
                title: L10n.settings_account_servers_failed(), detail: refused(refusal))
        case let .sharedStoreFailed(refusal), let .passwordFailed(refusal),
             let .stopLinkingFailed(refusal):
            AccountPageAlert(
                title: L10n.settings_account_change_failed_title(), detail: refused(refusal))
        case .sharedStoreNotFound:
            AccountPageAlert(title: L10n.settings_account_shared_not_found(), detail: "")
        case let .signInFailed(switching, refusal):
            AccountPageAlert(
                title: switching
                    ? L10n.settings_account_switch_failed() : L10n.settings_account_signin_failed(),
                detail: refused(refusal))
        case let .signedInWithheld(uses):
            AccountPageAlert(
                title: L10n.setup_withheld_title(),
                detail: L10n.setup_withheld_detail(uses: uses.map(use).joined(separator: ", ")))
        // An explanation rather than a failure, but too long to show and take away again: it
        // stays until the person closes it.
        case let .signedInSeparately(uses):
            AccountPageAlert(
                title: L10n.settings_account_signed_in_separately_title(),
                detail: byUses(
                    uses,
                    calendar: L10n.settings_account_signed_in_separately_calendar(),
                    contacts: L10n.settings_account_signed_in_separately_contacts(),
                    both: L10n.settings_account_signed_in_separately_both()))
        }
    }

    /// One of three wordings, as `uses` holds the calendar, the address book or both.
    static func byUses(
        _ uses: [AccountCapability], calendar: String, contacts: String, both: String
    ) -> String {
        switch (uses.contains(.calendar), uses.contains(.contacts)) {
        case (true, true): both
        case (false, true): contacts
        default: calendar
        }
    }

    /// Beneath a use a link fills: the account it comes from.
    static func linkedNote(_ linked: LinkedAccount) -> String {
        L10n.settings_account_use_linked(account: name(linked))
    }

    /// Beneath an account taking a use from this one: what it takes.
    static func linkedFromLine(_ linked: AccountLinkedFrom) -> String {
        byUses(
            linked.uses,
            calendar: L10n.settings_account_linked_from_calendar(),
            contacts: L10n.settings_account_linked_from_contacts(),
            both: L10n.settings_account_linked_from_both())
    }

    /// What stopping the links with `linked` does, said before it is confirmed.
    static func stopLinkingMessage(_ linked: AccountLinkedFrom) -> String {
        let message = byUses(
            linked.uses,
            calendar: L10n.settings_account_stop_linking_calendar(),
            contacts: L10n.settings_account_stop_linking_contacts(),
            both: L10n.settings_account_stop_linking_both())
        guard !linked.leavesWithout.isEmpty else { return message }
        return "\(message) \(L10n.settings_account_stop_linking_left_without())"
    }

    /// The line under an account's shared stores.
    static func sharedNote(_ note: SharedStoresNote) -> String {
        switch note {
        case .noneShared: L10n.settings_account_shared_none()
        case .byAddress: L10n.settings_account_shared_by_address()
        case .unreachable: L10n.settings_account_shared_unreachable()
        case .notConnected: L10n.settings_account_shared_not_connected()
        }
    }

    /// What a shared store holds, in words.
    static func sharedHolds(_ holds: SharedStoreHolds) -> String {
        switch holds {
        case .mail: L10n.settings_account_shared_holds_mail()
        case .calendar: L10n.settings_account_shared_holds_calendar()
        case .contacts: L10n.settings_account_shared_holds_contacts()
        case .mailAndCalendar: L10n.settings_account_shared_holds_mail_calendar()
        case .mailAndContacts: L10n.settings_account_shared_holds_mail_contacts()
        case .calendarAndContacts: L10n.settings_account_shared_holds_calendar_contacts()
        case .mailCalendarAndContacts: L10n.settings_account_shared_holds_all()
        }
    }

    /// What a store's switch says beneath its title: that the server no longer lists it, or its
    /// label beside what it holds.
    static func sharedStoreNote(_ store: AccountSharedStore) -> String {
        if store.withdrawn { return L10n.settings_account_shared_withdrawn() }
        let holds = sharedHolds(store.holds)
        guard let label = store.label else { return holds }
        return "\(label) · \(holds)"
    }

    /// Why a change did not take, in the person's language where the core names the reason, as
    /// `coreMessage` words a refusal; anything else as the core renders it.
    static func refused(_ refusal: AccountChangeRefusal) -> String {
        switch refusal {
        case .signInRefused: L10n.signin_refused()
        case let .insecureServer(cause): insecureMessage(cause)
        case .alreadySetUp: L10n.account_already_set_up()
        case .differentAccount: L10n.signin_different_account()
        case .staleSignIn: L10n.signin_stale()
        case let .useNotConnected(capability, problem):
            useNotConnectedMessage(capability, problem)
        case let .blocked(block): blockNote(block)
        case .withheld: L10n.settings_account_use_withheld()
        case .noLongerShared: L10n.settings_account_shared_withdrawn()
        case .browserNotOpened: L10n.account_signin_browser_failed()
        case .notFinished: L10n.account_signin_timeout()
        case let .other(detail): detail
        }
    }

    /// What the servers section says beneath its heading: a server reached only over plaintext
    /// and what clears it, else the expired sign-in, otherwise how saving works.
    static func serversDescription(_ servers: AccountServers, _ entry: AccountEntry) -> String {
        switch servers.insecureServer {
        case .plaintextAddress: L10n.settings_account_servers_plaintext_address()
        case .ledToPlaintext: L10n.settings_account_servers_led_to_plaintext()
        case nil:
            servers.signInRefused
                ? L10n.signin_expired_prompt(accounts: name(entry))
                : L10n.settings_account_servers_description()
        }
    }

    /// What Save says the server fields leave out, naming the field as the form labels it.
    static func endpointsGap(_ gap: AccountEndpointsGap) -> String {
        let field = switch gap {
        case .imap: L10n.settings_account_field_imap()
        case .smtp: L10n.setup_field_smtp()
        case .calDav: L10n.setup_field_caldav()
        case .cardDav: L10n.settings_account_field_carddav()
        case .username: L10n.settings_account_field_login()
        case .password: L10n.settings_account_field_new_password()
        }
        return L10n.settings_account_servers_gap(field: field)
    }

    /// The line under a calendar or an address book that did not connect, which its outage line
    /// above the week or the contacts list repeats.
    static func problemNote(_ problem: UseProblem, calendar: Bool) -> String {
        switch problem {
        case .unreachable:
            calendar
                ? L10n.settings_account_use_unreachable_calendar()
                : L10n.settings_account_use_unreachable_contacts()
        case .signInRefused:
            calendar
                ? L10n.settings_account_use_refused_calendar()
                : L10n.settings_account_use_refused_contacts()
        case .needsOwnSignIn:
            calendar
                ? L10n.settings_account_use_own_sign_in_calendar()
                : L10n.settings_account_use_own_sign_in_contacts()
        case .plaintextAddress:
            calendar
                ? L10n.settings_account_use_plaintext_address_calendar()
                : L10n.settings_account_use_plaintext_address_contacts()
        case .ledToPlaintext:
            calendar
                ? L10n.settings_account_use_led_to_plaintext_calendar()
                : L10n.settings_account_use_led_to_plaintext_contacts()
        case .serverChanged:
            calendar
                ? L10n.settings_account_use_server_changed_calendar()
                : L10n.settings_account_use_server_changed_contacts()
        case .noneOnServer:
            calendar
                ? L10n.settings_account_use_none_on_server_calendar()
                : L10n.settings_account_use_none_on_server_contacts()
        }
    }

    /// A link picker's heading.
    static func slot(_ slot: LinkSlot) -> String {
        switch slot {
        case .calendar: L10n.settings_account_link_calendar()
        case .contacts: L10n.settings_account_link_contacts()
        case .mail: L10n.settings_account_link_mail()
        }
    }

    /// What another device did to one of this device's accounts, as the card asks about it.
    static func elsewhere(_ question: AllodiaDevicesQuestion) -> String {
        switch question.elsewhere {
        case .changed: L10n.settings_allodia_changed_elsewhere(email: question.email)
        case .removed: L10n.settings_allodia_removed_elsewhere(email: question.email)
        }
    }

    /// Why a change to how an account is shared did not take, under its control or its question.
    static func sharingFailed(_ failure: AllodiaSyncFailure) -> String {
        switch failure {
        case .unavailable: L10n.settings_account_sync_failed()
        case .needsReauth: L10n.settings_allodia_reauth()
        case .signedOut: L10n.settings_allodia_signed_out_elsewhere()
        }
    }

    /// What each sharing position does, said under the control for the position in force.
    static func sharingHint(_ mode: AllodiaAccountSyncMode) -> String {
        switch mode {
        case .on: L10n.settings_account_sync_on_hint()
        case .paused: L10n.settings_account_sync_paused_hint()
        case .off: L10n.settings_account_sync_off_hint()
        }
    }

    /// What removing the account does, naming the accounts that lose their link to it.
    static func removal(_ entry: AccountEntry) -> String {
        removal(address: name(entry), unlinked: AccountSettingsRules.unlinked(entry))
    }

    static func removal(address: String, unlinked: String?) -> String {
        let message = L10n.remove_account_message(email: address)
        guard let unlinked else { return message }
        return "\(message) \(L10n.remove_account_unlinks(accounts: unlinked))"
    }
}
