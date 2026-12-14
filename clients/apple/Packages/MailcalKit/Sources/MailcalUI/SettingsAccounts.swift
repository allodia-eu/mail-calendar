// Settings → Accounts: every account, mail or not, from the core's one snapshot, each opening a
// page of its own (docs/accounts.md rule 11, docs/settings.md, Accounts). On macOS the page replaces
// the list inside the detail panel, with a way back; on iOS and iPadOS it is pushed onto the
// navigation stack the category already sits in.

import MailcalBindings
import SwiftUI

struct AccountsSettingsView: View {
    var model: MailboxModel
    let close: () -> Void
    /// The shell's removal, which also clears the scene's selection when it named this account.
    /// A failure to erase the stored sign-in arrives as `model.removalFailure`.
    let removeAccount: (String) -> Void

    var body: some View {
        content
            .modifier(RemovalFailureAlert(model: model))
            .onChange(of: model.accountPage, initial: true) { model.refreshAccountPage() }
    }

    @ViewBuilder
    private var content: some View {
        #if os(macOS)
        if let id = model.accountPage, let entry = model.accountEntry(id),
           let page = model.accountPageState.record, page.account == id
        {
            AccountPageView(model: model, entry: entry, page: page, remove: removeAccount)
                .id(entry.id)
        } else {
            list
        }
        #else
        list.navigationDestination(item: pageBinding) { id in
            AccountPageScreen(model: model, id: id, remove: removeAccount)
        }
        #endif
    }

    private var pageBinding: Binding<String?> {
        Binding(get: { model.accountPage }, set: { model.accountPage = $0 })
    }

    /// Opens the setup form. The Mac's Settings window presents it over itself. On iOS Settings is a
    /// modal the form cannot present over, so this asks for it and closes, and `ContentView` opens
    /// it once Settings is off screen.
    private func addAccount() {
        #if os(macOS)
        model.addingAccount = true
        #else
        model.addAccountWhenSettingsCloses = true
        close()
        #endif
    }

    private var list: some View {
        SettingsForm {
            // The only place a later account is added (docs/settings.md, Accounts).
            Section {
                Button(L10n.action_add_account()) {
                    model.setupError = nil
                    addAccount()
                }
                .accessibilityIdentifier("settings-add-account")
            }
            // What the person's other devices have to say, above their own accounts: an offer
            // becomes one of them.
            AllodiaSyncSettings(model: model) { offer in
                model.setupStartEmail = offer.email
                model.setupStartOffer = offer
                addAccount()
            }
            if model.accountsSnapshot.accounts.isEmpty {
                Section {
                    Text(L10n.settings_accounts_empty())
                        .foregroundStyle(.secondary)
                }
            } else {
                SettingsList(model.accountsSnapshot.accounts, id: \.id) { row($0) }
            }
        }
    }

    /// One account: its address, then its kind, uses and links, and an arrow to its page.
    private func row(_ entry: AccountEntry) -> some View {
        Button {
            model.accountPage = entry.id
        } label: {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(entry.address).font(.body)
                    ForEach(AccountSettingsLabels.summary(entry), id: \.self) { line in
                        Text(line)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.right")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.tertiary)
                    .accessibilityHidden(true)
            }
            .padding(.vertical, 8)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("settings-account-\(entry.address)")
    }
}

#if os(iOS)
/// The pushed page. Its own view, so the snapshot is read in a body SwiftUI observes: a
/// `navigationDestination` closure is not one, and a page built there never redraws.
private struct AccountPageScreen: View {
    var model: MailboxModel
    let id: String
    let remove: (String) -> Void

    var body: some View {
        if let entry = model.accountEntry(id), let page = model.accountPageState.record,
           page.account == id
        {
            AccountPageView(model: model, entry: entry, page: page, remove: remove)
                .id(entry.id)
                .settingsNotice(model, openAccount: id)
            .navigationTitle(entry.address)
            .navigationBarTitleDisplayMode(.inline)
        }
    }
}
#endif

/// Says that a removed account's stored sign-in could not be erased, so it would come back at the
/// next launch. On the account list, and on the shell for a removal from the sidebar or of the last
/// account, which takes Settings away with it.
struct RemovalFailureAlert: ViewModifier {
    var model: MailboxModel
    /// Whether this is where it is said now.
    var showing = true

    func body(content: Content) -> some View {
        content.alert(
            model.removalFailure ?? "",
            isPresented: Binding(
                get: { showing && model.removalFailure != nil },
                set: { if !$0 { model.removalFailure = nil } }
            )
        ) {
            Button(L10n.action_close(), role: .cancel) {}
        }
    }
}

/// A labelled section of a Settings page's `Form`: its heading over its controls, and the line
/// saying what it is for under them, where iOS and System Settings put a section's explanation.
struct SettingsGroup<Content: View>: View {
    let heading: String
    let description: String
    @ViewBuilder var content: () -> Content

    var body: some View {
        Section {
            content()
        } header: {
            if !heading.isEmpty { Text(heading) }
        } footer: {
            if !description.isEmpty { Text(description) }
        }
    }
}

/// How an account is shared with the person's other devices: one control in three positions, as
/// the page's `sharing` draws it.
///
/// A segmented picker rather than a switch and a button: the two questions underneath, is this
/// account on my other devices, and does this device exchange changes about it, are not independent
/// in any way somebody can act on, and splitting them produced a screen where turning the switch
/// off changed nothing the person could see.
///
/// One subtext, the shown position's: three at once is a paragraph nobody reads, and the one that
/// matters is the one in force. The position is the core's, which is where a change running is
/// moving it, so the control never snaps back while it runs.
struct AccountSharingControl: View {
    var model: MailboxModel
    let accountId: String
    let sharing: AccountSharing

    private static let modes: [AllodiaAccountSyncMode] = [.on, .paused, .off]

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ControlPicker(
                title: L10n.settings_account_sync_heading(),
                labels: [
                    L10n.settings_account_sync_on(),
                    L10n.settings_account_sync_paused(),
                    L10n.settings_account_sync_off(),
                ],
                selected: Self.modes.firstIndex(of: sharing.mode) ?? 0,
                segmented: true,
                control: sharing.control
            ) { at in
                model.changeAccount(.setSharing(account: accountId, mode: Self.modes[at]))
            }
            Text(AccountSettingsLabels.sharingHint(sharing.mode))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            if let failed = sharing.failed {
                SharingFailedLine(failure: failed)
            }
        }
    }
}
