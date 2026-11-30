// The remove button on a composer file tile is announced by what it removes: with the same
// label on every tile, VoiceOver reads the third of three buttons as the first.

import MailcalBindings
import Testing

@testable import MailcalUI

@Suite("Composer attachment remove label")
struct ComposerAttachmentRemoveLabelTests {
    @Test("The label names the file it removes")
    func namesTheFile() {
        let label = composerRemoveAttachmentLabel(fileName: "report.pdf")
        #expect(label.contains("report.pdf"))
        #expect(label != L10n.action_remove())
    }

    @Test("Two files give two different labels")
    func tellsFilesApart() {
        #expect(
            composerRemoveAttachmentLabel(fileName: "a.png")
                != composerRemoveAttachmentLabel(fileName: "b.png")
        )
    }
}
