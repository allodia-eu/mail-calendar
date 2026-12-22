// What a launch shows when the Keychain does not answer (docs/boot-sequence.md). The model has no
// observer here, so nothing opens an engine: what is tested is which screen it settles on.

import Foundation
import MailcalBindings
import Synchronization
import Testing

@testable import MailcalUI

@MainActor
struct LaunchWithoutAccountsTests {
    private let keychain = FakeKeychain()

    private func model(storing ids: String...) throws -> MailboxModel {
        let model = MailboxModel()
        model.accountStore = KeychainStore(items: keychain)
        for id in ids { try model.accountStore.save(id: id, config: config(id)) }
        keychain.state.withLock { $0.askedOnMain = false }
        return model
    }

    /// Reads the accounts and waits for the screen that follows.
    private func launch(_ model: MailboxModel, retry: Bool = false) async throws {
        if retry { model.retryLaunch() } else { model.connectStoredAccounts() }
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

    @Test func aRefusedSignInThatIsNoMailAccountIsAFirstRun() async throws {
        let model = try model(storing: "allodia-account")
        keychain.refuse(.read(KeychainStore.itemName("allodia-account")))
        try await launch(model)
        #expect(model.launchFailure == nil)
        #expect(model.needsSetup)
    }

    @Test func aRefusedIndexAloneIsAFirstRun() async throws {
        let model = try model()
        keychain.put(KeychainStore.indexName, "[]")
        keychain.refuse(.read(KeychainStore.indexName))
        try await launch(model)
        #expect(model.launchFailure == nil)
        #expect(model.needsSetup)
    }

    /// The Mac shows Retry in two windows, and a second core over the same store is one too many.
    @Test func aSecondRetryWhileTheAccountsAreReadStartsNothing() async throws {
        let model = try model(storing: "a")
        let before = keychain.state.withLock { $0.listings }
        model.connectStoredAccounts()
        try await launch(model)
        // Long enough for a second read that was started to have been seen.
        try await Task.sleep(for: .milliseconds(100))
        #expect(keychain.state.withLock { $0.listings } == before + 1)
    }

    @Test func accountsThatCanNoneBeReadCanBeTriedAgain() async throws {
        let model = try model(storing: "a")
        keychain.refuse(.read(KeychainStore.itemName("a")))
        try await launch(model)
        #expect(model.launchFailure != nil)
        #expect(!model.needsSetup)
    }

    @Test func aDamagedAccountAloneIsAFirstRun() async throws {
        let model = try model()
        keychain.put(KeychainStore.itemName("a"), "not a config")
        try await launch(model)
        #expect(model.launchFailure == nil)
        #expect(model.needsSetup)
        #expect(
            try keychain.read(KeychainStore.itemName("a")) == Data("not a config".utf8),
            "the entry was not kept")
    }

    /// What a person can do is said once a Retry has failed too, and until one succeeds.
    @Test func theWayOutComesWithTheFirstRetryThatFails() async throws {
        let model = try model(storing: "a")
        func wayOut() throws -> [String] {
            LaunchFailureView.wayOut(of: try #require(model.launchFailure), retried: model.launchRetried)
        }
        keychain.refuse(.names)
        try await launch(model)
        #expect(try wayOut() == [])
        // As the app does by itself on an iPhone that is unlocked.
        try await launch(model)
        #expect(try wayOut() == [])
        try await launch(model, retry: true)
        #expect(try wayOut().first == L10n.status_accounts_unreadable_kept())
        #expect(try wayOut().count == 2)
        try await launch(model)
        #expect(try wayOut().count == 2)
    }

    /// Waits for the screen that follows a confirmed removal.
    private func remove(_ model: MailboxModel) async throws {
        model.removeStoredAccounts()
        let deadline = ContinuousClock.now + .seconds(10)
        while model.isOpening, ContinuousClock.now < deadline {
            try await Task.sleep(for: .milliseconds(5))
        }
        #expect(!model.isOpening)
        #expect(!keychain.state.withLock { $0.askedOnMain }, "the Keychain can hold up the window")
    }

    @Test func removingTheStoredAccountsIsAFirstRun() async throws {
        let model = try model(storing: "a", "allodia-account")
        keychain.refuse(.names, .read(KeychainStore.itemName("a")))
        try await launch(model)
        try await launch(model, retry: true)
        // The list answers again once there is nothing it has to open.
        keychain.refuse(.read(KeychainStore.itemName("a")))
        try await remove(model)
        #expect(model.launchFailure == nil)
        #expect(model.needsSetup)
        #expect(keychain.state.withLock { $0.items.isEmpty })
        // A background pass may store one before the core has let go of the accounts.
        #expect(keychain.state.withLock { $0.removals } == 2)
    }

    @Test func aRefusedRemovalStaysAndSaysSo() async throws {
        let model = try model(storing: "a")
        keychain.refuse(.names, .deleteAll)
        try await launch(model, retry: true)
        #expect(!model.launchRemovalRefused)
        try await remove(model)
        #expect(model.launchFailure == .accountsUnreadable)
        #expect(model.launchRemovalRefused)
        #expect(!model.needsSetup)

        try await launch(model, retry: true)
        #expect(!model.launchRemovalRefused, "said of an attempt that removed nothing")
        keychain.refuse()
        try await launch(model, retry: true)
        #expect(!model.needsSetup, "the account was not kept")
    }

    @Test func onlyADeviceWithoutKeychainAccessOffersToRemoveThem() {
        func offers(_ failure: LaunchFailure, retried: Bool) -> Bool {
            LaunchFailureView.offersRemoval(from: failure, retried: retried)
        }
        #if os(macOS)
        #expect(!offers(.accountsUnreadable, retried: true))
        #else
        #expect(offers(.accountsUnreadable, retried: true))
        #endif
        #expect(!offers(.accountsUnreadable, retried: false))
        #expect(!offers(.coreFailed("why"), retried: true))
    }

    @Test func aCoreThatDoesNotOpenHasNoWayOutToState() {
        #expect(LaunchFailureView.wayOut(of: .coreFailed("why"), retried: true) == [])
    }

    @Test func theHelpLinkOpensThePageTheCoreNames() {
        #expect(
            LaunchFailureView.helpPage?.absoluteString
                == helpPageUrl(page: .storedAccountsUnreadable))
    }
}
