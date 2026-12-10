// One of the three answer buttons, on the invitation card and in an event's detail.
//
// The core says which answer was already given (`chosenAnswer`, docs/invitations.md); that button
// is drawn prominent in the accent colour, with a check mark, and carries the selected trait. It
// stays enabled: answering again with the same answer is how a note reaches the organiser.

import MailcalBindings
import SwiftUI

struct InvitationAnswerButton: View {
    let title: String
    /// What the button acts on, for assistive technology.
    let spoken: String
    /// Whether this is the answer already given.
    let chosen: Bool
    let action: () -> Void

    var body: some View {
        Group {
            if chosen {
                Button(action: action) { Label(title, systemImage: "checkmark") }
                    .buttonStyle(.borderedProminent)
            } else {
                Button(title, action: action).buttonStyle(.bordered)
            }
        }
        .accessibilityLabel(spoken)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }
}
