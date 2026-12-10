// The composer's recipient-field string handling (RecipientTokens.swift).
//
// Everything here is a rule `docs/contacts.md` §4 binds every client to, and every one of them
// fails *silently* when it is wrong: a query that never matches, recipients quietly deleted, spaces
// eaten out of a name. None of those raise an error, they just produce a composer that seems not
// to work, or a message sent to the wrong people.

import Foundation
import Testing

@testable import MailcalUI

@Suite struct RecipientTokenTests {

    @Test func theQueryIsTheLastTokenNotTheWholeField() {
        // The field holds a LIST. Query the whole thing and, the moment a first recipient is
        // entered, nothing can ever match again, the failure looks like "autosuggest stopped
        // working" rather than like a bug in string handling.
        #expect(currentRecipientToken("gr") == "gr")
        #expect(currentRecipientToken("ada@example.test, gr") == "gr")
        #expect(currentRecipientToken("") == "")
        // Ends at a separator: nothing is being typed, so there is nothing to suggest.
        #expect(currentRecipientToken("ada@example.test, ") == "")
    }

    @Test func acceptingASuggestionKeepsTheRecipientsAlreadyEntered() {
        // Replacing the whole field on selection destroys every address already entered, and the
        // user finds out when the message reaches one person instead of three.
        let field = acceptRecipientSuggestion("ada@example.test, gr", "grace@example.test")
        #expect(committedRecipients(field) == ["ada@example.test", "grace@example.test"])
        // The token is empty afterwards, so the input clears and the caret has nowhere to be but
        // the end, the structural version of "put the caret at the end after a programmatic
        // change".
        #expect(currentRecipientToken(field).isEmpty)
    }

    @Test func acceptingIntoAnEmptyFieldStillEndsAtASeparator() {
        let field = acceptRecipientSuggestion("ad", "ada@example.test")
        #expect(committedRecipients(field) == ["ada@example.test"])
        #expect(currentRecipientToken(field).isEmpty)
    }

    @Test func pillsAndTheTypedTokenRoundTripToTheFieldTheyCameFrom() {
        // The property that keeps the pills from silently altering recipients: they are a VIEW of
        // the field's string, never a second source of truth, so re-assembling them must return
        // exactly what was there.
        for field in [
            "",
            "ada@example.test",
            "ada@example.test, ",
            "ada@example.test, grace@example.test, ",
            "ada@example.test, gr",
            "ada@example.test, grace@example.test, ba",
        ] {
            let rebuilt = recipientFieldText(committedRecipients(field), currentRecipientToken(field))
            #expect(rebuilt == field, "field \(field.debugDescription) did not round-trip")
        }
    }

    @Test func aTrailingSpaceSurvivesTheRoundTripThroughTheParent() {
        // The space-eating bug, as the pure invariant the view's guard depends on. The token is
        // TRIMMED, so a field ending in a space and the token derived from it are not equal as
        // strings, a guard comparing them raw would re-seed the input on every space and turn
        // "John Smith" into "JohnSmith", with a name query that can then never match.
        let typed = "John "
        let field = recipientFieldText(committedRecipients(""), typed)
        #expect(field == typed)                            // the space reaches the field
        #expect(currentRecipientToken(field) == "John")    // …but not the token
        #expect(typed.trimmingCharacters(in: .whitespaces) == currentRecipientToken(field))
    }

    @Test func aPrefilledFieldHasNothingInProgress() {
        // The reply-all bug: the field arrives from the core, so the trailing-token rule, which
        // guesses what the user is typing, had the last recipient rendered as raw text beside one
        // pill, and a single-address Cc drawn as no pill at all.
        let to = seededRecipientField("bestuur@example.test, tc@example.test")
        #expect(committedRecipients(to) == ["bestuur@example.test", "tc@example.test"])
        #expect(currentRecipientToken(to).isEmpty)

        let cc = seededRecipientField("rene@example.test")
        #expect(committedRecipients(cc) == ["rene@example.test"])
        #expect(currentRecipientToken(cc).isEmpty)
    }

    @Test func seedingAnEmptyFieldLeavesItEmpty() {
        // A new message and a forward open with nothing. Send is gated on a non-blank To, so a
        // lone separator here would enable it over a message addressed to nobody.
        #expect(seededRecipientField("") == "")
        #expect(seededRecipientField("  ") == "")
        // Already committed: seeding it again changes nothing, so the draft-dirty comparison the
        // composer makes against the opening value cannot drift.
        let once = seededRecipientField("ada@example.test, grace@example.test")
        #expect(seededRecipientField(once) == once)
    }

    @Test func removingAPillDropsOnlyThatRecipient() {
        let field = "ada@example.test, grace@example.test, ba"
        #expect(removeRecipient(field, at: 0) == "grace@example.test, ba")
        #expect(removeRecipient(field, at: 1) == "ada@example.test, ba")
    }

    @Test func removingAPillThatIsNoLongerThereChangesNothing() {
        // The pill list and a click on it are a frame apart; a re-render in between must not
        // crash the composer.
        let field = "ada@example.test, gr"
        #expect(removeRecipient(field, at: 5) == field)
        #expect(removeRecipient(field, at: -1) == field)
    }

    @Test func blankAndDuplicateSeparatorsNeverBecomePills() {
        #expect(committedRecipients("") == [])
        #expect(committedRecipients(",,") == [])
        #expect(committedRecipients("ada@example.test,,grace@example.test, x")
            == ["ada@example.test", "grace@example.test"])
    }

    @Test func aPreFilledCcOrBccOpensTheCollapsedRow() {
        // Cc/Bcc open collapsed, so a pre-filled one has to force them open: a recipient the sender
        // cannot see is one they cannot remove (docs/composer-security.md, Gate 12).
        #expect(revealsCcBcc(cc: "carol@example.test", bcc: ""))
        #expect(revealsCcBcc(cc: "", bcc: "snoop@evil.test"))
        #expect(revealsCcBcc(cc: "carol@example.test", bcc: "snoop@evil.test"))
        #expect(!revealsCcBcc(cc: "", bcc: ""))
        // Whitespace is not an address.
        #expect(!revealsCcBcc(cc: "  ", bcc: " "))
    }

    @MainActor @Test func theCaretFollowsTheCoresChoiceBetweenToAndTheBody() {
        let noFiles = ComposerFileVerbs(
            read: { _ in MailboxModel.noComposerFiles },
            begin: { _ in MailboxModel.noComposerFiles },
            finish: { @MainActor _, _ in MailboxModel.noComposerFiles },
            remove: { _, _ in MailboxModel.noComposerFiles }
        )
        // Exactly one of To and the body takes the caret; the core decides which
        // (`ComposeOpening.opensInBody`, docs/contacts.md §4).
        for opensInBody in [false, true] {
            let view = RichComposeView(
                title: "New Message", opensInBody: opensInBody, composition: "c-caret",
                files: noFiles, send: { _ in true }, cancel: {}
            )
            #expect(view.focusesTo == !opensInBody)
            #expect(view.editor.focusBodyOnLoad == opensInBody)
        }
    }

    @Test func theListClosesOnceTheTypedAddressIsTheSuggestion() {
        // Offering what is already typed covers the next field for nothing.
        #expect(shouldShowRecipientSuggestions("ad", ["ada@example.test"]))
        #expect(!shouldShowRecipientSuggestions("ada@example.test", ["ada@example.test"]))
        #expect(!shouldShowRecipientSuggestions("ADA@example.test", ["ada@example.test"]))
        // A blank token asks nothing, so there is nothing to show.
        #expect(!shouldShowRecipientSuggestions("ada@example.test, ", ["grace@example.test"]))
        #expect(!shouldShowRecipientSuggestions("ad", []))
    }

    @Test func downAndUpStepTheHighlightAndUpFromTheTopClearsIt() {
        #expect(steppedRecipientHighlight(nil, down: true, count: 3) == 0)
        #expect(steppedRecipientHighlight(0, down: true, count: 3) == 1)
        // Down stops at the last row rather than wrapping to the first.
        #expect(steppedRecipientHighlight(2, down: true, count: 3) == 2)
        #expect(steppedRecipientHighlight(2, down: false, count: 3) == 1)
        // Up from the first row goes back to the token as typed, and stays there.
        #expect(steppedRecipientHighlight(0, down: false, count: 3) == nil)
        #expect(steppedRecipientHighlight(nil, down: false, count: 3) == nil)
        // A highlight left over from a longer list starts again from the top.
        #expect(steppedRecipientHighlight(5, down: true, count: 2) == 0)
        #expect(steppedRecipientHighlight(nil, down: true, count: 0) == nil)
    }

    @Test func theCoreStartingHighlightIsTakenOnlyWhenItNamesARow() {
        #expect(startingRecipientHighlight(0, count: 2) == 0)
        #expect(startingRecipientHighlight(nil, count: 2) == nil)
        #expect(startingRecipientHighlight(2, count: 2) == nil)
    }

    @Test func onlyAPointerThatMovesTakesTheHighlight() {
        // The list opened under a pointer at rest: its first report is not a move.
        #expect(!recipientPointerMoved(from: nil, to: CGPoint(x: 10, y: 40)))
        // The rows changed under the same still pointer.
        #expect(!recipientPointerMoved(from: CGPoint(x: 10, y: 40), to: CGPoint(x: 10, y: 40)))
        #expect(recipientPointerMoved(from: CGPoint(x: 10, y: 40), to: CGPoint(x: 11, y: 40)))
    }
}
