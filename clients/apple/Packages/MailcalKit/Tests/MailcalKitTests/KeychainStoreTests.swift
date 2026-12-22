// What the account store does when the Keychain does not answer. The items are the accounts and the
// index is only their order, so no failed read and no damaged index may cost an account.

import Foundation
import Security
import Synchronization
import Testing

@testable import MailcalUI

/// A Keychain in memory, with calls that can be made to fail as a locked one does.
final class FakeKeychain: KeychainItems {
    enum Call: Hashable {
        case read(String)
        case write(String)
        case names
    }

    struct State {
        var items: [(name: String, value: Data)] = []
        var refused: Set<Call> = []
    }

    static let locked = KeychainError(status: errSecInteractionNotAllowed)

    let state = Mutex(State())

    func refuse(_ calls: Call...) { state.withLock { $0.refused = Set(calls) } }

    func put(_ name: String, _ value: String) {
        state.withLock { state in
            state.items.removeAll { $0.name == name }
            state.items.append((name, Data(value.utf8)))
        }
    }

    /// Drops an item behind the store's back, as a lost index is lost.
    func lose(_ name: String) { state.withLock { $0.items.removeAll { $0.name == name } } }

    var index: [String]? {
        state.withLock { state in
            state.items.first { $0.name == KeychainStore.indexName }
                .flatMap { try? JSONDecoder().decode([String].self, from: $0.value) }
        }
    }

    private func answer<T>(_ call: Call, _ body: (inout State) -> T) throws -> T {
        try state.withLock { state in
            if state.refused.contains(call) { throw Self.locked }
            return body(&state)
        }
    }

    func read(_ name: String) throws -> Data? {
        try answer(.read(name)) { $0.items.first { $0.name == name }?.value }
    }

    func write(_ name: String, _ value: Data) throws -> Bool {
        try answer(.write(name)) { state in
            if let at = state.items.firstIndex(where: { $0.name == name }) {
                state.items[at].value = value
                return false
            }
            state.items.append((name, value))
            return true
        }
    }

    func delete(_ name: String) throws { lose(name) }

    func names() throws -> [String] { try answer(.names) { $0.items.map(\.name) } }
}

struct KeychainStoreTests {
    private let keychain = FakeKeychain()
    private var store: KeychainStore { KeychainStore(items: keychain) }

    /// Three accounts, added in the order `a`, `b`, `c`.
    private func storeThree() throws {
        for id in ["a", "b", "c"] { try store.save(id: id, config: "config-\(id)") }
    }

    private let all = ["config-a", "config-b", "config-c"]

    @Test func nothingStoredIsAnEmptyList() throws {
        #expect(try store.configs() == [])
    }

    @Test func accountsComeBackInTheOrderTheyWereAdded() throws {
        try storeThree()
        try store.save(id: "a", config: "config-a2")
        #expect(try store.configs() == ["config-a2", "config-b", "config-c"])
        #expect(keychain.index == ["a", "b", "c"])
    }

    @Test func anIndexThatCannotBeReadIsAnErrorAndNotAnEmptyList() throws {
        try storeThree()
        keychain.refuse(.read(KeychainStore.indexName))
        #expect(throws: FakeKeychain.locked) { try store.configs() }
    }

    /// A rotated token must land whatever the index does: the one it replaces is already spent.
    @Test func aRotationDuringAFailedIndexReadKeepsTheTokenAndEveryAccount() throws {
        try storeThree()
        keychain.refuse(.read(KeychainStore.indexName))
        try store.save(id: "b", config: "config-b2")
        keychain.refuse()
        #expect(keychain.index == ["a", "b", "c"])
        #expect(try store.configs() == ["config-a", "config-b2", "config-c"])
    }

    @Test func anAddDuringAFailedIndexReadIsRefusedAndLeavesNothingBehind() throws {
        try storeThree()
        keychain.refuse(.read(KeychainStore.indexName))
        #expect(throws: FakeKeychain.locked) { try store.save(id: "d", config: "config-d") }
        keychain.refuse()
        #expect(keychain.index == ["a", "b", "c"])
        #expect(try store.configs() == all)
    }

    @Test func anAddWhoseIndexCannotBeWrittenIsRefusedAndLeavesNothingBehind() throws {
        try storeThree()
        keychain.refuse(.write(KeychainStore.indexName))
        #expect(throws: FakeKeychain.locked) { try store.save(id: "d", config: "config-d") }
        keychain.refuse()
        #expect(try store.configs() == all)
    }

    @Test func aRemovalDuringAFailedIndexReadRemovesThatAccountAlone() throws {
        try storeThree()
        keychain.refuse(.read(KeychainStore.indexName))
        try store.remove(id: "b")
        keychain.refuse()
        #expect(keychain.index == ["a", "b", "c"], "written from a read that failed")
        #expect(try store.configs() == ["config-a", "config-c"])
    }

    @Test func aRemovedAccountLeavesTheIndex() throws {
        try storeThree()
        try store.remove(id: "b")
        #expect(keychain.index == ["a", "c"])
        #expect(try store.configs() == ["config-a", "config-c"])
    }

    @Test func aLostIndexLosesNoAccount() throws {
        try storeThree()
        keychain.lose(KeychainStore.indexName)
        #expect(try store.configs() == all)
    }

    @Test func anIndexThatIsNotAListLosesNoAccount() throws {
        try storeThree()
        keychain.put(KeychainStore.indexName, "not json")
        #expect(try store.configs() == all)
    }

    @Test func anIndexCutShortIsCompletedFromTheItems() throws {
        try storeThree()
        keychain.put(KeychainStore.indexName, #"["c"]"#)
        #expect(try store.configs() == ["config-c", "config-a", "config-b"])
        try store.save(id: "d", config: "config-d")
        #expect(keychain.index == ["c", "a", "b", "d"])
    }

    /// With no index and no list of items, "nothing stored" and "everything lost" look the same.
    @Test func aLostIndexWhoseItemsCannotBeListedIsAnError() throws {
        try storeThree()
        keychain.lose(KeychainStore.indexName)
        keychain.refuse(.names)
        #expect(throws: FakeKeychain.locked) { try store.configs() }
    }

    @Test func aReadableIndexDoesNotNeedTheItemsListed() throws {
        try storeThree()
        keychain.refuse(.names)
        #expect(try store.configs() == all)
    }

    /// The core leaves an empty config out and says that a stored account could not be read
    /// (docs/notices.md, `AccountsSkipped`), which a missing entry would never raise.
    @Test func oneAccountThatCannotBeReadIsHandedOnAsUnreadable() throws {
        try storeThree()
        keychain.refuse(.read(KeychainStore.itemName("b")))
        #expect(try store.configs() == ["config-a", "", "config-c"])
    }

    @Test func anIndexedAccountWithNoItemIsSkipped() throws {
        try storeThree()
        keychain.lose(KeychainStore.itemName("b"))
        #expect(try store.configs() == ["config-a", "config-c"])
    }

    /// The OS statuses themselves: a locked Keychain, a refused prompt and a cancelled one are each
    /// an error, and "not found" alone is an answer.
    @Test(arguments: [errSecInteractionNotAllowed, errSecAuthFailed, errSecUserCanceled])
    func aRefusedReadIsAnErrorAndNotAMissingItem(status: OSStatus) {
        let refusing = SystemKeychain(service: "tests", search: { _, _ in status })
        #expect(throws: KeychainError(status: status)) { try refusing.read("any") }
        #expect(throws: KeychainError(status: status)) { try refusing.names() }
        #expect(throws: KeychainError(status: status)) {
            try KeychainStore(items: refusing).configs()
        }
    }

    @Test func anItemTheSystemDoesNotFindIsMissing() throws {
        let empty = SystemKeychain(service: "tests", search: { _, _ in errSecItemNotFound })
        #expect(try empty.read("any") == nil)
        #expect(try empty.names() == [])
    }
}

/// What a launch shows when the Keychain does not answer (docs/boot-sequence.md). The model has no
/// observer here, so nothing opens an engine: what is tested is which screen it settles on.
@MainActor
struct LaunchWithoutAccountsTests {
    private let keychain = FakeKeychain()

    @Test func aFailedReadIsNotAFirstRun() throws {
        let store = KeychainStore(items: keychain)
        try store.save(id: "a", config: "config-a")
        let model = MailboxModel()
        model.accountStore = store

        keychain.refuse(.read(KeychainStore.indexName))
        model.connectStoredAccounts()
        #expect(model.launchFailure != nil)
        #expect(!model.needsSetup, "the add-an-account screen came up over a stored account")

        keychain.refuse()
        model.connectStoredAccounts()
        #expect(model.launchFailure == nil)
        #expect(!model.needsSetup)
    }

    @Test func nothingStoredIsAFirstRun() {
        let model = MailboxModel()
        model.accountStore = KeychainStore(items: keychain)
        model.connectStoredAccounts()
        #expect(model.launchFailure == nil)
        #expect(model.needsSetup)
    }

    @Test func onlyUnreadableAccountsAreNotAFirstRun() throws {
        let store = KeychainStore(items: keychain)
        try store.save(id: "a", config: "config-a")
        keychain.refuse(.read(KeychainStore.itemName("a")))
        let model = MailboxModel()
        model.accountStore = store
        model.connectStoredAccounts()
        #expect(!model.needsSetup)
    }
}
