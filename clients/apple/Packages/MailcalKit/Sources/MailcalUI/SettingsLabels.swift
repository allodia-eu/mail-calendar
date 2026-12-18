// Settings → Labels (docs/labels.md rules 13 to 20), drawn from the core's `LabelsPage`: the
// account picker, the selected account's labels with their colour and what may be done to each,
// what waits for the account, and what the last change came to. Every control is the record's,
// drawn through the control components (docs/waiting.md); one the record leaves out is not drawn.
// A name is written in a sheet (SettingsLabelsSheets.swift), and a delete is asked first.

import MailcalBindings
import SwiftUI

struct SettingsLabels: View {
    var model: MailboxModel

    @State private var naming: LabelNameRequest?
    @State private var colouring: LabelColourRequest?
    @State private var deleting: LabelRow?

    private var page: LabelsPage? { model.labels.page }

    var body: some View {
        SettingsForm {
            if let page { content(page) }
        }
        // Quick work draws nothing disabled on this page (docs/waiting.md rule 8).
        .heldQuietly(while: page?.runs ?? false, for: SettingsMailRules.heldLookAfter)
        .onAppear { model.labelsPageOpened() }
        .onDisappear { model.labelsPageClosed() }
        .labelsOutcomes(page?.outcome)
        .sheet(item: $naming) { request in
            LabelNameSheet(
                request: request,
                check: { model.labelNameCheck(request.account, $0, renaming: request.renaming?.id) },
                submit: { name, colour in
                    if let label = request.renaming {
                        model.labelsPage(.rename(label: label.id, name: name))
                    } else {
                        model.labelsPage(.create(name: name, colour: colour))
                    }
                }
            )
        }
        .sheet(item: $colouring) { request in
            LabelColourSheet(request: request) { colour in
                model.labelsPage(.recolour(label: request.label.id, colour: colour))
            }
        }
        .confirmAlert(
            $deleting, action: L10n.labels_delete_confirm(),
            title: { L10n.labels_delete_title(name: $0.look.name) },
            message: { _ in LabelsWords.deleteMessage(page?.deleteNote ?? .plain) },
            confirm: { model.labelsPage(.delete(label: $0.look.id)) })
    }

    @ViewBuilder
    private func content(_ page: LabelsPage) -> some View {
        if page.state == .noAccounts {
            Section { MailRulesNote(L10n.labels_no_accounts(), id: "labels-no-accounts") }
        } else {
            Section {
                ControlPicker(
                    title: L10n.labels_account(),
                    labels: page.accounts.map(LabelsWords.account),
                    selected: page.accounts.firstIndex { $0.accountId == page.selected } ?? -1,
                    control: page.picker
                ) { index in
                    if page.accounts.indices.contains(index) {
                        model.labelsPage(.selectAccount(account: page.accounts[index].accountId))
                    }
                }
                .accessibilityIdentifier("labels-account")
                if page.state == .listed {
                    ControlButton(title: L10n.labels_refresh(), control: page.refreshControl) {
                        model.labelsPage(.refresh)
                    }
                    .accessibilityIdentifier("labels-refresh")
                }
                if let lasting = page.outcome, !lasting.transient {
                    Text(LabelsWords.outcome(lasting))
                        .font(.callout)
                        .foregroundStyle(LabelsWords.isFailure(lasting) ? Color.red : Color.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("labels-outcome")
                }
            }
            state(page)
        }
    }

    @ViewBuilder
    private func state(_ page: LabelsPage) -> some View {
        switch page.state {
        case .noAccounts: EmptyView()
        case .loading:
            Section {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text(L10n.labels_loading()).font(.callout)
                }
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("labels-loading")
            }
        case .notConnected:
            Section { MailRulesNote(L10n.labels_not_connected(), id: "labels-not-connected") }
        case .notOffered:
            Section { MailRulesNote(L10n.labels_not_offered(), id: "labels-not-offered") }
        case .failed:
            Section {
                Text(L10n.labels_read_failed()).font(.callout).foregroundStyle(.red)
                ControlButton(title: L10n.labels_try_again(), control: page.refreshControl) {
                    model.labelsPage(.refresh)
                }
                .accessibilityIdentifier("labels-try-again")
            }
        case .listed:
            listed(page)
        }
    }

    @ViewBuilder
    private func listed(_ page: LabelsPage) -> some View {
        SettingsGroup(
            heading: "",
            description: page.kept == .device ? L10n.labels_kept_on_device() : ""
        ) {
            if page.labels.isEmpty, page.creating.isEmpty {
                MailRulesNote(L10n.labels_empty(), id: "labels-empty")
            }
            ForEach(page.labels, id: \.look.id) { row in
                SettingsLabelRow(
                    row: row,
                    rename: { naming = LabelNameRequest(page: page, renaming: row.look) },
                    recolour: { colouring = LabelColourRequest(label: row.look, colours: page.colours) },
                    delete: { deleting = row }
                )
            }
            ForEach(page.creating, id: \.self) { name in
                LabelWaitingRow(name: name)
            }
            if let add = page.add, let account = page.selected {
                ControlButton(title: L10n.labels_new(), systemImage: "plus", control: add) {
                    naming = LabelNameRequest(account: account, page: page)
                }
                .accessibilityIdentifier("labels-new")
            }
        }
    }
}

/// One label of the page: its look, what waits on it, and Rename, Colour and Delete where the
/// account offers them, from a menu on the row and its context menu (a swipe on a touch screen).
private struct SettingsLabelRow: View {
    let row: LabelRow
    let rename: () -> Void
    let recolour: () -> Void
    let delete: () -> Void

    var body: some View {
        HStack(spacing: 8) {
            LabelChip(look: row.look, font: .body)
            Spacer(minLength: 8)
            if row.waiting {
                LabelWaitingMark()
            }
            ControlMenu(control: menuControl) { items } label: {
                Label(L10n.a11y_more_actions(), systemImage: "ellipsis.circle")
                    .labelStyle(.iconOnly)
                    #if os(iOS)
                    .frame(minWidth: 44, minHeight: 44)
                    .contentShape(Rectangle())
                    #endif
            }
            .menuStyle(.button)
            .buttonStyle(.borderless)
            .menuIndicator(.hidden)
            .fixedSize()
            .help(L10n.a11y_more_actions())
            .accessibilityIdentifier("labels-row-menu")
        }
        .contextMenu { items }
        #if os(iOS)
        .swipeActions(edge: .trailing) {
            if let control = row.delete, control.enabled {
                Button(L10n.labels_delete(), role: .destructive, action: delete)
            }
        }
        #endif
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("labels-row")
    }

    /// The row's menu: held while nothing in it may be pressed, running while a change to it does.
    private var menuControl: ControlState {
        let controls = [row.rename, row.recolour, row.delete].compactMap { $0 }
        return ControlState(
            enabled: controls.contains { $0.enabled },
            running: controls.contains { $0.running })
    }

    @ViewBuilder
    private var items: some View {
        if let control = row.rename {
            ControlButton(title: L10n.labels_rename(), systemImage: "pencil", control: control, action: rename)
        }
        if let control = row.recolour {
            ControlButton(title: L10n.labels_colour(), systemImage: "paintpalette", control: control,
                          action: recolour)
        }
        if let control = row.delete {
            Divider()
            ControlButton(title: L10n.labels_delete(), systemImage: "trash", role: .destructive,
                          control: control, action: delete)
        }
    }
}

/// A label asked for and not made yet: its name, waiting for the account.
private struct LabelWaitingRow: View {
    let name: String

    var body: some View {
        HStack {
            Text(name)
            Spacer(minLength: 8)
            LabelWaitingMark()
        }
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("labels-creating")
    }
}

/// The platform's spinner and the words for a change the account has not taken yet.
private struct LabelWaitingMark: View {
    var body: some View {
        HStack(spacing: 6) {
            ProgressView().controlSize(.small)
            Text(L10n.labels_waiting()).font(.caption).foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .combine)
    }
}

extension LabelsPage {
    /// Work runs on the page: a control on it running. Only then may a control that becomes held
    /// keep its look (docs/waiting.md rule 8).
    var runs: Bool {
        let controls = [picker, add].compactMap { $0 }
            + labels.flatMap { [$0.rename, $0.recolour, $0.delete].compactMap { $0 } }
        return work != nil || controls.contains { $0.running }
    }

    /// Refresh and Try again: held while anything runs on the page, spinning while it reads.
    var refreshControl: ControlState {
        let reading = if case .reading = work { true } else { false }
        return ControlState(enabled: work == nil, running: reading)
    }
}
