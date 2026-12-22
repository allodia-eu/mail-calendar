// The reading pane's attachment bar and the open/save actions behind it. Split out of
// ReadingView.swift to keep it under 500 lines.

#if os(macOS)
import AppKit
#endif
import MailcalBindings
import SwiftUI

extension ReadingView {
    @ViewBuilder
    var attachmentBar: some View {
        if let body = bodySnapshot, !body.attachments.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text(L10n.attachments_title())
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    Spacer()
                    if let attachmentError {
                        Text(attachmentError)
                            .font(.caption)
                            .foregroundStyle(.red)
                    }
                    if attachmentsOfferSaveAll(attachmentCount: UInt32(clamping: body.attachments.count)) {
                        Button {
                            saveAll()
                        } label: {
                            if savingAll {
                                ProgressView().controlSize(.small)
                            } else {
                                Label(L10n.action_save_all(), systemImage: "square.and.arrow.down.on.square")
                            }
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                        .disabled(savingAll)
                    }
                }
                attachmentRows(body.attachments)
            }
            .padding(.horizontal, readingInset)
            .padding(.bottom, 8)
        }
    }

    /// The attachment rows, hugging their content until they would crowd the message out, and
    /// scrolling from there.
    ///
    /// A message really can carry twenty files, and the bar sits **above** the body, so left to
    /// grow it pushes the message itself off the bottom of the screen: on macOS out of reach
    /// entirely, the column there not scrolling, and on iOS and iPadOS a long scroll away. The cap
    /// is what keeps the mail readable; the scroll is what keeps every attachment reachable.
    @ViewBuilder
    private func attachmentRows(_ attachments: [AttachmentRow]) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(attachments, id: \.id) { attachment in
                    attachmentRow(attachment)
                }
            }
            // Measured rather than capped by `maxHeight` alone: a `ScrollView` takes every point it
            // is offered, so two attachments would reserve the whole cap and leave a blank strip
            // over the message.
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { attachmentsHeight = $0 }
        }
        .frame(height: min(attachmentsHeight, attachmentBarCap))
        .scrollBounceBehavior(.basedOnSize)
    }

    @ViewBuilder
    private func attachmentRow(_ attachment: AttachmentRow) -> some View {
        HStack(spacing: 8) {
                        Image(systemName: "paperclip").foregroundStyle(.secondary)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(attachment.fileName)
                                .lineLimit(1)
                                .truncationMode(.middle)
                            Text("\(attachment.mediaType) · \(formatBytes(attachment.size))")
                                .font(.caption2)
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                        // Open hands the file to the OS default handler (which runs the
                        // OS's own scan); we never render/execute an attachment in-app. A message
                        // is the one exception: it opens as a message, through every rendering
                        // layer a mailbox message takes.
                        Button {
                            open(attachment)
                        } label: {
                            if openingIDs.contains(attachment.id) {
                                ProgressView().controlSize(.small)
                            } else {
                                Label(L10n.action_open(), systemImage: "arrow.up.forward.app")
                            }
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                        .disabled(openingIDs.contains(attachment.id))
                        Button {
                            save(attachment)
                        } label: {
                            if savingIDs.contains(attachment.id) {
                                ProgressView().controlSize(.small)
                            } else {
                                Label(L10n.action_save(), systemImage: "square.and.arrow.down")
                            }
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                        .disabled(savingIDs.contains(attachment.id))
                    }
        .contentShape(Rectangle())
        // Double-click is a shortcut for the Open button above.
        .onTapGesture(count: 2) {
            open(attachment)
        }
    }

    private func save(_ attachment: AttachmentRow) {
        guard !savingIDs.contains(attachment.id) else { return }
        attachmentError = nil
        #if os(macOS)
        let panel = NSSavePanel()
        panel.nameFieldStringValue = attachment.fileName.isEmpty ? "attachment" : attachment.fileName
        panel.begin { response in
            guard response == .OK, let url = panel.url else { return }
            // The core decodes + writes the whole part off the main actor (see the model), so a
            // large attachment doesn't beachball the app; the result comes back on the main actor.
            Task { @MainActor in
                // Spin only once a destination is chosen, the write, not the panel, is the wait.
                savingIDs.insert(attachment.id)
                defer { savingIDs.remove(attachment.id) }
                if !(await saveAttachment(attachment, to: url)) {
                    attachmentError = L10n.attachment_save_failed()
                }
            }
        }
        #else
        // iOS has no save panel: decode to a temp file, then present the share sheet (which
        // offers "Save to Files" and every other destination).
        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("mailcal-attachments", isDirectory: true)
            .appendingPathComponent(UUID().uuidString, isDirectory: true)
        try? FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let url = directory.appendingPathComponent(
            attachmentFileName(name: attachment.fileName, mediaType: attachment.mediaType)
        )
        Task { @MainActor in
            savingIDs.insert(attachment.id)
            defer { savingIDs.remove(attachment.id) }
            if await saveAttachment(attachment, to: url) {
                PlatformShare.present(url)
            } else {
                attachmentError = L10n.attachment_save_failed()
            }
        }
        #endif
    }

    /// Every attachment at once: into a folder the reader picks on the Mac, and through one share
    /// sheet on iPhone and iPad, where "Save to Files" takes them all to one folder.
    private func saveAll() {
        guard !savingAll else { return }
        attachmentError = nil
        #if os(macOS)
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.canCreateDirectories = true
        panel.allowsMultipleSelection = false
        panel.prompt = L10n.action_save_all()
        panel.begin { response in
            guard response == .OK, let directory = panel.url else { return }
            Task { @MainActor in
                savingAll = true
                defer { savingAll = false }
                if await saveAllAttachments(to: directory) == nil {
                    attachmentError = L10n.attachments_save_failed()
                }
            }
        }
        #else
        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("mailcal-attachments", isDirectory: true)
            .appendingPathComponent(UUID().uuidString, isDirectory: true)
        try? FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        Task { @MainActor in
            savingAll = true
            defer { savingAll = false }
            if let urls = await saveAllAttachments(to: directory) {
                PlatformShare.present(urls)
            } else {
                attachmentError = L10n.attachments_save_failed()
            }
        }
        #endif
    }

    private func open(_ attachment: AttachmentRow) {
        if attachment.opensAsMessage {
            openAsMessage(attachment)
            return
        }
        guard !openingIDs.contains(attachment.id) else { return }
        attachmentError = nil
        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("mailcal-attachments", isDirectory: true)
            .appendingPathComponent(UUID().uuidString, isDirectory: true)
        let url = directory.appendingPathComponent(
            attachmentFileName(name: attachment.fileName, mediaType: attachment.mediaType)
        )
        do {
            try FileManager.default.createDirectory(
                at: directory,
                withIntermediateDirectories: true
            )
        } catch {
            attachmentError = L10n.attachment_open_failed()
            return
        }
        openingIDs.insert(attachment.id)
        // Decode off the main actor (see the model), then hand the file to the OS: the default
        // handler on macOS, Quick Look, the system viewer, rendering in its own out-of-process
        // preview extension, on iOS/iPadOS. Either way the OS's own file scanning applies and we
        // never render or execute attachment content ourselves.
        Task { @MainActor in
            defer { openingIDs.remove(attachment.id) }
            let saved = await saveAttachment(attachment, to: url)
            guard saved else {
                attachmentError = L10n.attachment_open_failed()
                return
            }
            #if os(macOS)
            guard NSWorkspace.shared.open(url) else {
                attachmentError = L10n.attachment_open_failed()
                return
            }
            #else
            // Quick Look declines some types outright (an installer, an unknown binary); those
            // fall back to the share sheet, which offers the apps that can open them.
            if !PlatformQuickLook.present(url) {
                PlatformShare.present(url)
            }
            #endif
        }
    }

    private func formatBytes(_ bytes: UInt64) -> String {
        fileSizeText(Int64(clamping: bytes))
    }
}
