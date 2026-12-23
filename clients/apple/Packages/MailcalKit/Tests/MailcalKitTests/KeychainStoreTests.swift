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
        case delete(String)
        case names
        case deleteAll
    }

    struct State {
        var items: [(name: String, value: Data)] = []
        var refused: Set<Call> = []
        var refusal = locked
        var askedOnMain = false
        var listings = 0
        var removals = 0
    }

    static let locked = KeychainError(status: errSecInteractionNotAllowed)

    let state = Mutex(State())

    func refuse(_ calls: Call...) { refuse(calls) }

    func refuse(_ calls: [Call], with status: OSStatus = locked.status) {
        state.withLock {
            $0.refused = Set(calls)
            $0.refusal = KeychainError(status: status)
        }
    }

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
            if Thread.isMainThread { state.askedOnMain = true }
            if state.refused.contains(call) { throw state.refusal }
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

    func delete(_ name: String) throws {
        try answer(.delete(name)) { state in state.items.removeAll { $0.name == name } }
    }

    func deleteAll() throws {
        try answer(.deleteAll) { state in
            state.items = []
            state.removals += 1
        }
    }

    func names() throws -> [String] {
        try answer(.names) { state in
            state.listings += 1
            return state.items.map(\.name)
        }
    }
}

/// A mail account the core can read, told apart by `name`.
func config(_ name: String) -> String {
    """
    [imap]
    addr = "127.0.0.1:12993"
    server_name = "localhost"
    username = "\(name)@test.local"
    password = "unused"
    """
}

struct KeychainStoreTests {
    private let keychain = FakeKeychain()
    private var store: KeychainStore { KeychainStore(items: keychain) }

    /// Three accounts, added in the order `a`, `b`, `c`.
    private func storeThree() throws {
        for id in ["a", "b", "c"] { try store.save(id: id, config: config(id)) }
    }

    private let all = [config("a"), config("b"), config("c")]

    @Test func nothingStoredIsAnEmptyList() throws {
        #expect(try store.configs() == [])
    }

    @Test func accountsComeBackInTheOrderTheyWereAdded() throws {
        try storeThree()
        try store.save(id: "a", config: config("a2"))
        #expect(try store.configs() == [config("a2"), config("b"), config("c")])
        #expect(keychain.index == ["a", "b", "c"])
    }

    private var everyItem: [FakeKeychain.Call] {
        ["a", "b", "c"].map { .read(KeychainStore.itemName($0)) }
    }

    /// The index is only the order: a Mac asks about each item, and the person may refuse this one
    /// alone.
    @Test func accountsThatCanBeReadDoNotWaitForTheIndex() throws {
        try storeThree()
        keychain.put(KeychainStore.indexName, #"["c","b","a"]"#)
        keychain.refuse(.read(KeychainStore.indexName))
        #expect(try store.configs() == all)
        #expect(keychain.index == ["c", "b", "a"], "written from a read that failed")

        keychain.refuse(.read(KeychainStore.indexName), .read(KeychainStore.itemName("b")))
        #expect(try store.configs() == [config("a"), "", config("c")])
    }

    @Test func aKeychainThatAnswersNothingIsAnErrorAndNotAnEmptyList() throws {
        try storeThree()
        keychain.refuse([.read(KeychainStore.indexName)] + everyItem)
        #expect(throws: FakeKeychain.locked) { try store.configs() }
        keychain.refuse(.read(KeychainStore.indexName), .names)
        #expect(throws: FakeKeychain.locked) { try store.configs() }
    }

    /// Opened with none of them, the app would be an empty mailbox with nothing to retry.
    @Test func accountsThatCanNoneBeReadAreAnError() throws {
        try storeThree()
        keychain.refuse(everyItem)
        #expect(throws: FakeKeychain.locked) { try store.configs() }
    }

    /// Asking again gives the same, so the launch goes on to account setup with the entry kept.
    @Test(arguments: ["", "not a config", "[imap]\nusername = 3"])
    func aDamagedAccountAloneIsHandedOnAndKept(value: String) throws {
        keychain.put(KeychainStore.itemName("a"), value)
        #expect(try store.configs() == [value])
        #expect(try keychain.read(KeychainStore.itemName("a")) == Data(value.utf8))
    }

    /// The Keychain has the item and cannot decode it, which no other attempt changes.
    @Test func anItemTheKeychainCannotDecodeIsDamagedAndNotRefused() throws {
        try storeThree()
        keychain.refuse(everyItem, with: errSecDecode)
        #expect(try store.configs() == ["", "", ""])
    }

    /// The refused one may be whole, so the damaged one beside it opens no setup.
    @Test func aRefusedAccountBesideADamagedOneIsAnError() throws {
        keychain.put(KeychainStore.itemName("a"), "not a config")
        try store.save(id: "b", config: config("b"))
        keychain.refuse(.read(KeychainStore.itemName("b")))
        #expect(throws: FakeKeychain.locked) { try store.configs() }
    }

    /// A list that cannot be decoded names no entry to keep or replace.
    @Test func aListTheKeychainCannotDecodeIsAnError() throws {
        try storeThree()
        keychain.refuse([.names], with: errSecDecode)
        #expect(throws: KeychainError(status: errSecDecode)) { try store.configs() }
    }

    /// The case it is there for: nothing can be read and nothing listed.
    @Test func everythingIsRemovedWithoutBeingReadOrListed() throws {
        try storeThree()
        try store.save(id: "allodia-account", config: "[allodia]")
        keychain.refuse(everyItem + [.names, .read(KeychainStore.indexName)])
        try store.removeEverything()
        #expect(keychain.state.withLock { $0.items.isEmpty })
    }

    @Test func aRefusedRemovalIsAnErrorAndRemovesNothing() throws {
        try storeThree()
        keychain.refuse(.deleteAll)
        #expect(throws: FakeKeychain.locked) { try store.removeEverything() }
        keychain.refuse()
        #expect(try store.configs() == all)
    }

    /// The Allodia sign-in shares the store and is no mail account.
    @Test func aSignInThatIsNoMailAccountDoesNotStandInForThem() throws {
        let signIn = "[allodia]\nemail = \"alice@test.local\"\nrefresh_token = \"t\"\n"
        try store.save(id: "allodia-account", config: signIn)
        #expect(try store.configs() == [signIn])
        try storeThree()
        keychain.refuse(everyItem)
        #expect(throws: FakeKeychain.locked) { try store.configs() }
    }

    /// What the core keeps for itself is no mail account, so one that stays refused leaves the setup
    /// that adds the first mail account in reach. It is still handed on as an entry not read.
    @Test(arguments: ["allodia-account", "ai-endpoint", "alice@example.com@zoom.us"])
    func aRefusedSignInThatIsNoMailAccountStopsNoLaunch(id: String) throws {
        try store.save(id: id, config: "unread")
        keychain.refuse(.read(KeychainStore.itemName(id)))
        #expect(try store.configs() == [""])
        try storeThree()
        #expect(try store.configs() == [""] + all)
    }

    /// An index names no account that has no item, so a refused one hides nothing.
    @Test func aRefusedIndexWithNothingStoredIsAnEmptyList() throws {
        keychain.put(KeychainStore.indexName, "[]")
        keychain.refuse(.read(KeychainStore.indexName))
        #expect(try store.configs() == [])
    }

    /// A rotated token must land whatever the index does: the one it replaces is already spent.
    @Test func aRotationDuringAFailedIndexReadKeepsTheTokenAndEveryAccount() throws {
        try storeThree()
        keychain.refuse(.read(KeychainStore.indexName))
        try store.save(id: "b", config: config("b2"))
        keychain.refuse()
        #expect(keychain.index == ["a", "b", "c"])
        #expect(try store.configs() == [config("a"), config("b2"), config("c")])
    }

    /// The index is the order and nothing more, so an add that cannot update it is still an add: a
    /// refusal would cost a completed sign-in.
    @Test(arguments: [
        FakeKeychain.Call.read(KeychainStore.indexName), .write(KeychainStore.indexName), .names,
    ])
    func anAddThatCannotReachTheIndexIsStored(refused: FakeKeychain.Call) throws {
        try storeThree()
        keychain.refuse(refused)
        try store.save(id: "d", config: config("d"))
        keychain.refuse()
        #expect(keychain.index == ["a", "b", "c"])
        #expect(try store.configs() == all + [config("d")])
    }

    /// The token a rotation stores is the only one that works, whatever became of the item.
    @Test func aRotationOfAnAccountWhoseItemIsGoneIsKept() throws {
        try storeThree()
        keychain.lose(KeychainStore.itemName("b"))
        keychain.refuse(.write(KeychainStore.indexName))
        try store.save(id: "b", config: config("b2"))
        keychain.refuse()
        #expect(try store.configs() == [config("a"), config("b2"), config("c")])
    }

    @Test func anItemThatCannotBeStoredIsAnError() throws {
        try storeThree()
        keychain.refuse(.write(KeychainStore.itemName("d")))
        #expect(throws: FakeKeychain.locked) { try store.save(id: "d", config: config("d")) }
        #expect(keychain.index == ["a", "b", "c"])
    }

    @Test func aRemovalThatCannotEraseIsAnErrorAndKeepsTheAccount() throws {
        try storeThree()
        keychain.refuse(.delete(KeychainStore.itemName("b")))
        #expect(throws: FakeKeychain.locked) { try store.remove(id: "b") }
        #expect(keychain.index == ["a", "b", "c"])
        #expect(try store.configs() == all)
    }

    @Test func aRemovalDuringAFailedIndexReadRemovesThatAccountAlone() throws {
        try storeThree()
        keychain.refuse(.read(KeychainStore.indexName))
        try store.remove(id: "b")
        keychain.refuse()
        #expect(keychain.index == ["a", "b", "c"], "written from a read that failed")
        #expect(try store.configs() == [config("a"), config("c")])
    }

    @Test func aRemovedAccountLeavesTheIndex() throws {
        try storeThree()
        try store.remove(id: "b")
        #expect(keychain.index == ["a", "c"])
        #expect(try store.configs() == [config("a"), config("c")])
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
        #expect(try store.configs() == [config("c"), config("a"), config("b")])
        try store.save(id: "d", config: config("d"))
        #expect(keychain.index == ["c", "a", "b", "d"])
    }

    /// With no index and no list of items, "nothing stored" and "everything lost" look the same.
    @Test func aLostIndexWhoseItemsCannotBeListedIsAnError() throws {
        try storeThree()
        keychain.lose(KeychainStore.indexName)
        keychain.refuse(.names)
        #expect(throws: FakeKeychain.locked) { try store.configs() }
    }

    /// The core purges what it holds for an account it is not given, queued changes included, so an
    /// index is never taken for the whole list: it may name none of the accounts, or one.
    @Test(arguments: ["[]", #"["a"]"#, #"["a","b","c"]"#])
    func anIndexDoesNotStandInForAListingThatFailed(index: String) throws {
        try storeThree()
        keychain.put(KeychainStore.indexName, index)
        keychain.refuse(.names)
        #expect(throws: FakeKeychain.locked) { try store.configs() }
    }

    @Test func aRemovalWhoseListingFailsRemovesThatAccountAlone() throws {
        try storeThree()
        keychain.refuse(.names)
        try store.remove(id: "b")
        keychain.refuse()
        #expect(try store.configs() == [config("a"), config("c")])
    }

    /// The core leaves an empty config out and says that a stored account could not be read
    /// (docs/notices.md, `AccountsSkipped`), which a missing entry would never raise.
    @Test func oneAccountThatCannotBeReadIsHandedOnAsUnreadable() throws {
        try storeThree()
        keychain.refuse(.read(KeychainStore.itemName("b")))
        #expect(try store.configs() == [config("a"), "", config("c")])
    }

    @Test func anIndexedAccountWithNoItemIsSkipped() throws {
        try storeThree()
        keychain.lose(KeychainStore.itemName("b"))
        #expect(try store.configs() == [config("a"), config("c")])
    }
}
