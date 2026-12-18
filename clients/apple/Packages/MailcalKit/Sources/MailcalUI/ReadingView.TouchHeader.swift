// The touch clients' reading header: the subject as the page's title, never cut short, then who
// sent it, when, and to whom, by name. Every address and the full date are one tap away, in the
// details, and the sender's own address is always shown, because it is what tells a real sender
// from one borrowing the name.
//
// iPhone and iPad only; the Mac keeps `identityHeader` and `recipientsHeader` (ReadingView.swift).

#if os(iOS)
import MailcalBindings
import SwiftUI

extension ReadingView {
    var touchHeader: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(message.subject.isEmpty ? L10n.mail_no_subject() : message.subject)
                .font(.title2.weight(.bold))
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
            HStack(alignment: .top, spacing: 12) {
                AvatarView(avatar: senderAvatar, diameter: 40)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        // The author is the person this line acts on; the delegate, when there
                        // is one, is a target in the details.
                        PersonMenu(person: authorPerson, onNewMessage: onNewMessage) {
                            Text(senderTitle).font(.headline)
                        }
                        Spacer(minLength: 0)
                        // The list's own label; the full date is in the details
                        // (`docs/timestamps.md`).
                        Text(relativeDate(message.date, in: model.activeZone, use24Hour: model.use24Hour))
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .layoutPriority(1)
                    }
                    if let address = senderAddress {
                        PersonMenu(person: authorPerson, onNewMessage: onNewMessage) {
                            Text(address)
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                    }
                    if loadedSnapshot != nil {
                        detailsToggle
                    }
                }
            }
            if showsMessageDetails, let body = loadedSnapshot {
                details(body)
            }
            readingLabels
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, readingInset)
        .padding(.top, 16)
        .padding(.bottom, 12)
    }

    /// The snapshot once it has resolved the message. A pending or failed one names nobody, so a
    /// details line drawn from it would be a chevron with nothing beside it.
    private var loadedSnapshot: ReadingSnapshot? {
        guard let body = bodySnapshot, !body.pending, !body.loadError else { return nil }
        return body
    }

    /// The sender by name: the loaded header's, else the list row's while the body is fetched.
    private var senderName: String {
        guard let body = bodySnapshot else { return message.from }
        if !body.fromName.isEmpty { return body.fromName }
        if !body.fromAddress.isEmpty { return body.fromAddress }
        return message.from
    }

    /// The name line: the sender, preceded by whoever sent it on their behalf when the header says
    /// so ("Dee on behalf of Shared Team").
    private var senderTitle: String {
        guard let body = loadedSnapshot, let sentBy = body.sentByPerson else { return senderName }
        return onBehalfLine(sentBy: sentBy, author: senderName)
    }

    /// The person the sender lines act on.
    private var authorPerson: MailPerson {
        bodySnapshot?.fromPerson ?? MailPerson(name: "", address: "")
    }

    /// The sender's address, when the name line is not already it.
    private var senderAddress: String? {
        guard let body = bodySnapshot, !body.fromName.isEmpty, !body.fromAddress.isEmpty else {
            return nil
        }
        return body.fromAddress
    }

    /// One line naming the recipients, which opens and closes the details. Drawn as one line and
    /// cut short when long: everything it leaves out is what it opens.
    private var detailsToggle: some View {
        Button {
            withAnimation(.snappy) { showsMessageDetails.toggle() }
        } label: {
            HStack(alignment: .firstTextBaseline, spacing: 4) {
                Text(detailsLine)
                    .font(.subheadline)
                    .lineLimit(1)
                Image(systemName: "chevron.down")
                    .font(.caption.weight(.semibold))
                    .rotationEffect(.degrees(showsMessageDetails ? 180 : 0))
            }
            .foregroundStyle(.secondary)
            .frame(maxWidth: .infinity, alignment: .leading)
            // A taller target without a taller line, grown downwards only: the sender's lines
            // above it are targets of their own.
            .padding(.bottom, 12)
            .contentShape(Rectangle())
            .padding(.bottom, -12)
        }
        .buttonStyle(.plain)
        // Who received it is what the line says, so it is what VoiceOver reads; what a press
        // does is the hint.
        .accessibilityLabel(Text(detailsLine))
        .accessibilityHint(detailsAction)
    }

    private var detailsAction: String {
        showsMessageDetails ? L10n.a11y_hide_message_details() : L10n.a11y_show_message_details()
    }

    /// The recipients, or for a message that names none (a Bcc, undisclosed recipients) what the
    /// line does, so it is never a chevron alone.
    private var detailsLine: AttributedString {
        let summary = recipientSummary
        return summary.characters.isEmpty ? AttributedString(detailsAction) : summary
    }

    /// "To: Ada, Bob  Cc: Carol": names only, each person's address when they have none.
    private var recipientSummary: AttributedString {
        guard let body = loadedSnapshot else { return AttributedString() }
        let groups = [
            (L10n.compose_to(), body.toPeople),
            (L10n.compose_cc(), body.ccPeople),
            (L10n.compose_bcc(), body.bccPeople),
        ].filter { !$0.1.isEmpty }
        var line = AttributedString()
        for (index, (label, people)) in groups.enumerated() {
            if index > 0 { line += AttributedString("   ") }
            line += AttributedString("\(label): ")
            line += AttributedString(
                people.map { $0.name.isEmpty ? $0.address : $0.name }.joined(separator: ", ")
            )
        }
        return line
    }

    /// Every person with their address, and the full date under the label a printout gives it.
    private func details(_ body: ReadingSnapshot) -> some View {
        Grid(alignment: .topLeading, horizontalSpacing: 12, verticalSpacing: 10) {
            detailRow(L10n.compose_from(), fromEntries(body))
            detailRow(L10n.compose_to(), body.toPeople.map(DetailEntry.who), folds: true)
            detailRow(L10n.compose_cc(), body.ccPeople.map(DetailEntry.who), folds: true)
            detailRow(L10n.compose_bcc(), body.bccPeople.map(DetailEntry.who), folds: true)
            GridRow {
                detailLabel(L10n.quote_sent())
                Text(headerDate).font(.subheadline).textSelection(.enabled)
            }
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 12))
        .transition(.opacity.combined(with: .move(edge: .top)))
    }

    /// A line of a details row: a person with a menu, or the words between two of them.
    enum DetailEntry {
        case who(MailPerson)
        case words(String)
    }

    /// The delegate first, then the connective, then the author, as the name line reads.
    private func fromEntries(_ body: ReadingSnapshot) -> [DetailEntry] {
        guard let sentBy = body.sentByPerson else { return [.who(body.fromPerson)] }
        return [.who(sentBy), .words(L10n.reading_on_behalf_of()), .who(body.fromPerson)]
    }

    @ViewBuilder
    private func detailRow(_ label: String, _ entries: [DetailEntry], folds: Bool = false) -> some View {
        let entries = entries.filter {
            if case .who(let person) = $0 { return !person.address.isEmpty || !person.name.isEmpty }
            return true
        }
        if !entries.isEmpty {
            let hidden = folds ? foldedCount(entries.count, expanded: expandedPeople.contains(label)) : 0
            GridRow {
                detailLabel(label)
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(Array(entries.prefix(entries.count - hidden).enumerated()), id: \.offset) { _, entry in
                        switch entry {
                        case .words(let text):
                            Text(text).font(.subheadline).foregroundStyle(.secondary)
                        case .who(let person):
                            PersonMenu(person: person, onNewMessage: onNewMessage) {
                                VStack(alignment: .leading, spacing: 0) {
                                    Text(personCalledBy(person)).font(.subheadline)
                                    if !person.name.isEmpty {
                                        Text(person.address)
                                            .font(.subheadline)
                                            .foregroundStyle(.secondary)
                                    }
                                }
                                .multilineTextAlignment(.leading)
                            }
                        }
                    }
                    if hidden > 0 {
                        PeopleMoreButton(hidden: hidden, font: .subheadline) {
                            withAnimation(.snappy) { _ = expandedPeople.insert(label) }
                        }
                        .frame(minHeight: 44, alignment: .leading)
                    }
                }
            }
        }
    }

    private func detailLabel(_ label: String) -> some View {
        Text(label)
            .font(.subheadline)
            .foregroundStyle(.secondary)
            .gridColumnAlignment(.trailing)
    }
}
#endif
