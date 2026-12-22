// A background pass that read the accounts before a person removed them (docs/boot-sequence.md,
// rule 4), and what the core is told about a write that failed.

import Foundation
import MailcalBindings
import Security
import Testing

@testable import MailcalUI

struct AccountRemovalsTests {
    private let keychain = FakeKeychain()
    private let removals = AccountRemovals()
    private var store: KeychainStore { KeychainStore(items: keychain) }

    private func writer(readAt: Int? = nil) -> KeychainCredentialStore {
        KeychainCredentialStore(store: store, removals: removals, readAt: readAt)
    }

    @Test func aPassStoresItsAccountsUntilTheyAreRemoved() throws {
        let pass = writer(readAt: removals.count)
        try pass.persist(accountId: "a", configToml: config("a"))
        #expect(try store.configs() == [config("a")])

        try removals.removing { try store.removeEverything() }
        // No error either: the core would offer it again, through the app's own store too.
        try pass.persist(accountId: "a", configToml: config("a"))
        #expect(try store.configs() == [])
    }

    @Test func anAccountSetUpAfterTheRemovalIsStored() throws {
        try removals.removing { try store.removeEverything() }
        try writer().persist(accountId: "a", configToml: config("a"))
        try writer(readAt: removals.count).persist(accountId: "b", configToml: config("b"))
        #expect(try store.configs() == [config("a"), config("b")])
    }

    /// The accounts are still there, and only the renewed sign-in still works.
    @Test func aPassGoesOnStoringAfterARemovalThatWasRefused() throws {
        let pass = writer(readAt: removals.count)
        keychain.refuse(.deleteAll)
        #expect(throws: FakeKeychain.locked) {
            try removals.removing { try store.removeEverything() }
        }
        keychain.refuse()
        try pass.persist(accountId: "a", configToml: config("a"))
        #expect(try store.configs() == [config("a")])
    }

    @Test func onlyAQuestionAPersonDismissedIsDeclined() throws {
        let item = KeychainStore.itemName("a")
        for (status, declined) in [(errSecUserCanceled, true), (errSecInteractionNotAllowed, false)] {
            keychain.refuse([.write(item), .delete(item)], with: status)
            let failures = [
                #expect(throws: CredentialStoreError.self) {
                    try writer().persist(accountId: "a", configToml: config("a"))
                },
                #expect(throws: CredentialStoreError.self) { try writer().delete(accountId: "a") },
            ]
            for failure in failures {
                guard case .Declined = failure else {
                    #expect(!declined, "\(status) was passed on as a refusal of the store")
                    continue
                }
                #expect(declined, "\(status) was passed on as a person's answer")
            }
        }
    }
}
