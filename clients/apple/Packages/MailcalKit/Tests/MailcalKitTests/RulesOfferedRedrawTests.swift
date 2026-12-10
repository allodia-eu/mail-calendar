// Whether an account offers rules arrives after the reading view first asks
// (`docs/mail-rules.md`, rule 24): the core answers `false`, asks the account on its own task and
// raises `Surface::Reading` with the answer. A view that asked must draw again on that signal, or
// Create rule stays off its menus until the view is rebuilt for another message.

import Foundation
import MailcalBindings
import Observation
import Testing

@testable import MailcalUI

@Suite @MainActor struct RulesOfferedRedrawTests {
    @Test func aViewThatAskedDrawsAgainWhenTheReadingSignalBringsTheAnswer() {
        let model = MailboxModel()
        let redrawn = Redrawn()
        withObservationTracking {
            _ = model.rulesOffered("alice")
        } onChange: {
            redrawn.mark()
        }
        model.reload(.reading)
        #expect(redrawn.happened)
    }
}

/// Whether the tracked view was told to draw again, from whichever thread tells it.
private final class Redrawn: @unchecked Sendable {
    private let lock = NSLock()
    private var marked = false

    func mark() { lock.withLock { marked = true } }
    var happened: Bool { lock.withLock { marked } }
}
