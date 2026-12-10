// A person named in the reading header as the target of a menu (`docs/reading-actions.md`,
// "People in the header"). What the menu holds is the core's (`participantActions`); this draws it.
//
// The person is a menu button, so a click or a tap opens it, Full Keyboard Access reaches it and
// VoiceOver names it "Actions for <person>". The Mac adds the right click; a touch screen's long
// press opens the same menu.

import MailcalBindings
import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

extension ReadingSnapshot {
    /// Who sent the message when its `Sender` is not its `From`, else nil.
    var sentByPerson: MailPerson? {
        sentByAddress.isEmpty ? nil : MailPerson(name: sentByName, address: sentByAddress)
    }

    /// The author, name and address apart.
    var fromPerson: MailPerson { MailPerson(name: fromName, address: fromAddress) }
}

/// "Dee on behalf of Shared Team": the name line of a message somebody sent for somebody else.
func onBehalfLine(sentBy: MailPerson, author: String) -> String {
    let delegate = sentBy.name.isEmpty ? sentBy.address : sentBy.name
    return "\(delegate) \(L10n.reading_on_behalf_of()) \(author)"
}

/// A person's name as the menu and VoiceOver call them.
func personCalledBy(_ person: MailPerson) -> String {
    person.name.isEmpty ? person.address : person.name
}

/// Makes `label` the target of `person`'s menu: Copy address and New message, as the core lists
/// them. A person with nothing to offer (no usable address) is drawn as it is.
struct PersonMenu<Label: View>: View {
    let person: MailPerson
    let onNewMessage: (MailtoPrefill) -> Void
    @ViewBuilder let label: () -> Label

    var body: some View {
        let actions = participantActions(address: person.address)
        if actions.isEmpty {
            label()
        } else {
            Menu {
                items(actions)
            } label: {
                label()
            }
            .menuIndicator(.hidden)
            // A plain button draws the label as it is, colour and all; a borderless menu button
            // would draw it in its own colour, unlike the header text around it.
            .menuStyle(.button)
            .buttonStyle(.plain)
            #if os(macOS)
            .contextMenu { items(actions) }
            #endif
            .accessibilityLabel(Text(L10n.a11y_person_actions(name: personCalledBy(person))))
        }
    }

    @ViewBuilder
    private func items(_ actions: [ParticipantAction]) -> some View {
        ForEach(Array(actions.enumerated()), id: \.offset) { _, action in
            switch action {
            case .copyAddress:
                Button(L10n.action_copy_address()) { copyAddress(person.address) }
            case .newMessage:
                Button(L10n.action_new_message()) {
                    if let prefill = participantNewMessage(address: person.address) {
                        onNewMessage(prefill)
                    }
                }
            }
        }
    }

    private func copyAddress(_ address: String) {
        #if os(macOS)
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(address, forType: .string)
        #else
        UIPasteboard.general.string = address
        #endif
    }
}

/// The "+N more" target a header line ends in when the core folded the rest of its people; it
/// expands the line in place.
struct PeopleMoreButton: View {
    let hidden: Int
    var font: Font = .caption
    let expand: () -> Void

    var body: some View {
        Button(action: expand) {
            Text(L10n.reading_people_more(count: hidden)).font(font)
        }
        .buttonStyle(.plain)
        .foregroundStyle(.tint)
        .accessibilityLabel(Text(L10n.a11y_people_more(count: hidden)))
    }
}

/// How many of a line of `count` people the core folds behind "+N more", none once the line is
/// expanded.
func foldedCount(_ count: Int, expanded: Bool) -> Int {
    expanded ? 0 : Int(peopleFold(count: UInt32(clamping: count)).hidden)
}

/// Lays its children out left to right, starting a new line when the next one does not fit: a
/// header's recipients, each its own target, wrapping as the single line of text did.
struct WrappingRow: Layout {
    var spacing: CGFloat = 4

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        arrange(width: proposal.width ?? .infinity, subviews: subviews).size
    }

    func placeSubviews(
        in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
    ) {
        let placed = arrange(width: bounds.width, subviews: subviews)
        for (subview, origin) in zip(subviews, placed.origins) {
            subview.place(
                at: CGPoint(x: bounds.minX + origin.x, y: bounds.minY + origin.y),
                proposal: ProposedViewSize(width: bounds.width, height: nil)
            )
        }
    }

    private func arrange(width: CGFloat, subviews: Subviews) -> (size: CGSize, origins: [CGPoint]) {
        var origins: [CGPoint] = []
        var x: CGFloat = 0
        var y: CGFloat = 0
        var lineHeight: CGFloat = 0
        var widest: CGFloat = 0
        for subview in subviews {
            // Offered the line's width, so one very long name wraps inside it rather than running
            // off the pane.
            let size = subview.sizeThatFits(ProposedViewSize(width: width.isFinite ? width : nil, height: nil))
            if x > 0, x + size.width > width {
                x = 0
                y += lineHeight + 1
                lineHeight = 0
            }
            origins.append(CGPoint(x: x, y: y))
            x += size.width + spacing
            widest = max(widest, x - spacing)
            lineHeight = max(lineHeight, size.height)
        }
        return (CGSize(width: widest, height: y + lineHeight), origins)
    }
}
