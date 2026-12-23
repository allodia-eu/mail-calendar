// The Outbox list: the messages that have not gone, and what a person can do about each.
//
// Its own list rather than a case inside the message list, because a queued message is not a
// stored one: it has no sender to show (it is the user), no read or flagged state, no date it
// arrived, and no provider key. What it has instead is a reason it is still here.

import MailcalBindings
import SwiftUI

extension ContentView {
    /// The **Outbox** row: every account's unsent messages, above the trees, and **only while
    /// there are some** (`docs/folder-pane.md`, rule 18).
    ///
    /// Not inside a tree, because it is not a folder on anybody's server, and not per account,
    /// because "did that go?" is not a question about a particular mailbox. It carries the
    /// count as its badge, which is the one place in this pane a number is drawn for something
    /// other than unread mail; at zero the row is absent rather than saying nothing.
    @ViewBuilder var outboxRow: some View {
        if !model.outbox.isEmpty {
            sidebarRow(
                title: L10n.folder_outbox(),
                icon: "tray.and.arrow.up",
                unread: UInt32(model.outbox.count),
                spokenCount: L10n.a11y_outbox_count(count: model.outbox.count)
            ) { selectOutbox() }
                .padding(.leading, paneRowShift)
                .sidebarRowHighlight(showingMail && model.showingOutbox)
        }
    }

    /// The queued sends, oldest first: the order they will go out in.
    var outboxList: some View {
        List {
            ForEach(model.outbox, id: \.rowID) { row in
                outboxRowView(row)
                    .contextMenu { outboxActions(row) }
            }
        }
        // Reachable without navigating: the last message can leave while its list is showing.
        .overlay {
            if model.outbox.isEmpty {
                ContentUnavailableView(
                    L10n.folder_outbox(),
                    systemImage: "tray.and.arrow.up",
                    description: Text(L10n.outbox_empty())
                )
            }
        }
        // An `alert`, not a `confirmationDialog`, for the reason the remove-account prompt
        // gives: an iPad popover drops the cancel button.
        .alert(
            L10n.outbox_send_again_title(),
            isPresented: Binding(
                get: { outboxToConfirm != nil },
                set: { if !$0 { outboxToConfirm = nil } }
            ),
            presenting: outboxToConfirm
        ) { pending in
            Button(L10n.action_send_again()) {
                model.performOutboxAction(pending.action, on: pending.row)
            }
            Button(L10n.action_cancel(), role: .cancel) {}
        } message: { _ in
            Text(L10n.outbox_send_again_message())
        }
    }

    /// One unsent message: who it is for, what it says, and why it has not gone.
    @ViewBuilder func outboxRowView(_ row: QueuedRow) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(row.recipientsLine(accountAddress: accountName(row.account)))
                .font(.body.weight(.semibold))
                .lineLimit(1)
            Text(row.subjectLine)
                .font(.body)
                .lineLimit(1)
            HStack(spacing: 6) {
                Image(systemName: outboxStateIcon(row.state))
                    .font(.caption)
                Text(outboxStateLabel(row.state))
                    .font(.caption)
            }
            .foregroundStyle(.secondary)
        }
        .padding(.vertical, 2)
        // Spoken as one row: three separate labels would be read as three items in a list of
        // messages, which is not what this is.
        .accessibilityElement(children: .combine)
    }

    /// The row's actions, as `OutboxRowAction.offered(for:)` decides them; a destructive one
    /// sits below a divider, and one that needs confirming asks first.
    @ViewBuilder func outboxActions(_ row: QueuedRow) -> some View {
        ForEach(OutboxRowAction.offered(for: row), id: \.self) { action in
            if action.isDestructive {
                Divider()
            }
            Button(outboxActionLabel(action), role: action.isDestructive ? .destructive : nil) {
                if action.needsConfirmation {
                    outboxToConfirm = PendingOutboxAction(action: action, row: row)
                } else {
                    model.performOutboxAction(action, on: row)
                }
            }
        }
    }

    func outboxActionLabel(_ action: OutboxRowAction) -> String {
        switch action {
        case .sendNow: L10n.action_send_now()
        case .edit: L10n.action_edit_queued()
        case .cancelSend: L10n.action_cancel_send()
        case .markSent: L10n.action_mark_sent()
        case .confirmNotSent, .sendAgain: L10n.action_send_again()
        case .discard: L10n.action_discard()
        case .saveAgain: L10n.action_save_again()
        }
    }

    /// What the row says about where the message has got to.
    func outboxStateLabel(_ state: QueuedState) -> String {
        switch state {
        case .waiting: L10n.outbox_waiting()
        case .sending: L10n.outbox_sending()
        case .unconfirmed: L10n.outbox_unconfirmed()
        case .notSent: L10n.outbox_not_sent()
        case .draftUnconfirmed: L10n.outbox_draft_unconfirmed()
        }
    }

    /// The glyph beside it. Unconfirmed earns the warning: it is the one state a person may
    /// need to check on another device. A refused message is marked as not having gone.
    func outboxStateIcon(_ state: QueuedState) -> String {
        switch state {
        case .waiting: "clock"
        case .sending: "arrow.up.circle"
        case .unconfirmed, .draftUnconfirmed: "exclamationmark.triangle"
        case .notSent: "xmark.circle"
        }
    }
}

extension QueuedRow {
    /// The row's identity in the list: an op id is unique only within its own account's queue.
    var rowID: String { "\(account):\(op)" }

    /// Who the message is for. A draft need not name anyone yet, and a message can go by Bcc
    /// alone; the address it is sent from then stands in, since an empty line reads as a fault.
    func recipientsLine(accountAddress: String) -> String {
        to.isEmpty ? accountAddress : to
    }

    /// The subject, or the words the message list has for mail without one.
    var subjectLine: String { subject.isEmpty ? L10n.mail_no_subject() : subject }
}

/// An Outbox action waiting on the user's confirmation, and the row it is for.
struct PendingOutboxAction {
    let action: OutboxRowAction
    let row: QueuedRow
}
