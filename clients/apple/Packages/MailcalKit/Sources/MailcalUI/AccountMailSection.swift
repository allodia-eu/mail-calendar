// An account's mail settings, on its page: fetch depth, message size, live delivery and watched
// folders, as the core's page record says them. Drawn only while the account is used for mail.

import MailcalBindings
import SwiftUI

struct AccountMailSection: View {
    var model: MailboxModel
    let entry: AccountEntry
    let mail: AccountMailSettings

    var body: some View {
        SettingsGroup(
            heading: L10n.nav_mail(),
            description: L10n.settings_sync_description()
        ) {
            VStack(alignment: .leading, spacing: 14) {
                count(
                    L10n.settings_sync_depth_heading(), L10n.settings_sync_depth_description(),
                    mail.depth,
                    label: { $0 == 0 ? L10n.sync_depth_all() : L10n.sync_depth_months(count: Int($0)) }
                ) { .setSyncDepth(account: entry.id, months: $0) }
                count(
                    L10n.settings_message_size_heading(), L10n.settings_message_size_description(),
                    mail.size,
                    label: {
                        $0 == 0
                            ? L10n.message_size_unlimited()
                            : L10n.message_size_megabytes(count: Int($0))
                    }
                ) { .setMessageSizeLimit(account: entry.id, megabytes: $0) }
                Divider()
                arrival
            }
        }
    }

    /// The most folders the page lets the user watch, when it draws a folder list at all: while
    /// mail arrives as it comes and push is switched on per folder. Under any other scope the
    /// switch above is the whole of it.
    static func watchLimit(_ mail: AccountMailSettings) -> Int? {
        guard case .perFolder(let limit) = mail.pushScope, mail.push?.on == true else { return nil }
        return Int(limit)
    }

    /// A picker over `choice`'s counts, worded by `label`, asking for the count picked.
    private func count(
        _ heading: String, _ note: String?, _ choice: AccountCountChoice,
        label: (UInt16) -> String, intent: @escaping (UInt16) -> AccountPageIntent
    ) -> some View {
        ControlPicker(
            title: heading, note: note, labels: choice.options.map(label),
            selected: Int(choice.selected), control: choice.control
        ) { at in
            model.changeAccount(intent(choice.options[at]))
        }
    }

    /// How mail arrives: as it comes (IMAP IDLE, where the server offers it) or on a timer, and
    /// then the folders watched or the interval.
    @ViewBuilder
    private var arrival: some View {
        if let push = mail.push {
            ControlPicker(
                title: L10n.settings_sync_strategy_label(),
                labels: [L10n.settings_sync_strategy_push(), L10n.settings_sync_strategy_poll()],
                selected: push.on ? 0 : 1, control: push.control
            ) { at in
                model.changeAccount(.setPush(account: entry.id, on: at == 0))
            }
        } else {
            Text(L10n.settings_sync_idle_unsupported())
                .font(.callout)
                .foregroundStyle(.secondary)
        }
        if let interval = mail.interval {
            count(
                L10n.settings_sync_interval_label(), nil, interval,
                label: { L10n.settings_sync_interval_minutes(count: Int($0)) }
            ) { .setPollInterval(account: entry.id, minutes: $0) }
        }
        if let limit = AccountMailSection.watchLimit(mail) {
            VStack(alignment: .leading, spacing: 6) {
                Text(L10n.settings_sync_folders_heading()).font(.subheadline).bold()
                Text(L10n.settings_sync_folders_note(count: limit))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                ForEach(mail.folders, id: \.key) { folder in
                    // The same word the folder pane uses (docs/folder-pane.md rule 13).
                    ControlToggle(
                        title: folderLabel(role: folder.role, name: folder.name), note: nil,
                        on: folder.on, control: folder.control
                    ) { on in
                        model.changeAccount(
                            .setWatchedFolder(account: entry.id, key: folder.key, on: on))
                    }
                }
            }
        }
    }
}
