// What a launch shows when the Keychain does not answer (docs/boot-sequence.md). The model has no
// observer here, so nothing opens an engine: what is tested is which screen it settles on.

import Foundation
import Synchronization
import Testing

@testable import MailcalUI

@MainActor
struct LaunchWithoutAccountsTests {
    private let keychain = FakeKeychain()

    private func model(storing ids: String...) throws -> MailboxModel {
        let model = MailboxModel()
        model.accountStore = KeychainStore(items: keychain)
        for id in ids { try model.accountStore.save(id: id, config: "config-\(id)") }
        keychain.state.withLock { $0.askedOnMain = false }
        return model
    }

    /// Reads the accounts and waits for the screen that follows.
    private func launch(_ model: MailboxModel) async throws {
        model.connectStoredAccounts()
        #expect(model.isOpening, "nothing shows that the accounts are being read")
        #expect(model.launchFailure == nil, "the last failure stands while it is tried again")
        let deadline = ContinuousClock.now + .seconds(10)
        while model.isOpening, ContinuousClock.now < deadline {
            try await Task.sleep(for: .milliseconds(5))
        }
        #expect(!model.isOpening)
        #expect(!keychain.state.withLock { $0.askedOnMain }, "the Keychain can hold up the window")
    }

    @Test func aFailedReadIsNotAFirstRun() async throws {
        let model = try model(storing: "a")
        keychain.refuse(.names)
        for _ in 1...2 {
            try await launch(model)
            #expect(model.launchFailure != nil)
            #expect(!model.needsSetup, "the add-an-account screen came up over a stored account")
        }

        keychain.refuse()
        try await launch(model)
        #expect(model.launchFailure == nil)
        #expect(!model.needsSetup)
    }

    @Test func nothingStoredIsAFirstRun() async throws {
        let model = try model()
        try await launch(model)
        #expect(model.launchFailure == nil)
        #expect(model.needsSetup)
    }

    @Test func accountsThatCanNoneBeReadCanBeTriedAgain() async throws {
        let model = try model(storing: "a")
        keychain.refuse(.read(KeychainStore.itemName("a")))
        try await launch(model)
        #expect(model.launchFailure != nil)
        #expect(!model.needsSetup)
    }
}
