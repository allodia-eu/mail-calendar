// The people in the reading header: who is a target of a menu, and what the core offers each.
//
// The menu's entries are the core's (`participantActions`), so what is pinned here is that the
// bindings carry them through and that the header's own words are built from the structured
// people, never from the joined strings.

import Foundation
import MailcalBindings
import Testing

@testable import MailcalUI

@Suite struct ReadingPeopleTests {
    private let nobody = Avatar(
        initials: "",
        light: Swatch(background: "#8A8A8E", text: "#FFFFFF", border: "#8A8A8E"),
        dark: Swatch(background: "#8A8A8E", text: "#FFFFFF", border: "#8A8A8E"),
        imagePath: nil
    )

    private func snapshot(sentByName: String = "", sentByAddress: String = "") -> ReadingSnapshot {
        ReadingSnapshot(
            key: "m1",
            from: "joined-from",
            avatar: nobody,
            to: "joined-to",
            cc: "",
            bcc: "",
            html: nil,
            plain: "Body",
            hasRemoteImages: false,
            loadError: false,
            attachments: [],
            invitation: nil,
            pending: false,
            fromName: "Shared Team",
            fromAddress: "team@example.test",
            sentByName: sentByName,
            sentByAddress: sentByAddress
        )
    }

    @Test func aMessageNobodySentOnBehalfOfNamesNoDelegate() {
        #expect(snapshot().sentByPerson == nil)
        #expect(snapshot().fromPerson.address == "team@example.test")
    }

    @Test func aDelegateIsAPersonAndTheLineNamesThemFirst() throws {
        let body = snapshot(sentByName: "Dee", sentByAddress: "dee@example.test")
        let delegate = try #require(body.sentByPerson)
        #expect(delegate.address == "dee@example.test")
        #expect(
            onBehalfLine(sentBy: delegate, author: "Shared Team")
                == "Dee \(L10n.reading_on_behalf_of()) Shared Team"
        )
    }

    @Test func aDelegateWithoutANameIsNamedByAddress() {
        let delegate = MailPerson(name: "", address: "dee@example.test")
        #expect(personCalledBy(delegate) == "dee@example.test")
        #expect(
            onBehalfLine(sentBy: delegate, author: "Shared Team")
                == "dee@example.test \(L10n.reading_on_behalf_of()) Shared Team"
        )
    }

    @Test func theMenuIsTheCoresAndEmptyForAnAddressItCannotActOn() {
        #expect(participantActions(address: "ada@example.test") == [.copyAddress, .newMessage])
        #expect(participantActions(address: "").isEmpty)
        #expect(participantNewMessage(address: "ada@example.test")?.to == "ada@example.test")
        #expect(participantNewMessage(address: "a@b.test, c@d.test") == nil)
    }

    @Test func theCoreFoldsAfterTenAndAnExpandedLineFoldsNothing() {
        #expect(foldedCount(3, expanded: false) == 0)
        #expect(foldedCount(11, expanded: false) == 0)
        #expect(foldedCount(40, expanded: false) == 30)
        #expect(foldedCount(40, expanded: true) == 0)
    }

    @Test func anAddressTheComposerRefusesIsDrawnAsText() {
        #expect(participantActions(address: "foo").isEmpty)
        #expect(participantNewMessage(address: "a@b@c") == nil)
    }
}
