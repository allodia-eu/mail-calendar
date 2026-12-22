// What each status the Security framework answers with means to the account store.

import Foundation
import Security
import Synchronization
import Testing

@testable import MailcalUI

struct SystemKeychainTests {
    private static let refusals = [
        errSecInteractionNotAllowed, errSecAuthFailed, errSecUserCanceled,
    ]

    /// "Not found" alone is an answer; a locked Keychain and a refused or cancelled prompt are not.
    @Test(arguments: refusals)
    func aRefusedReadIsAnErrorAndNotAMissingItem(status: OSStatus) {
        let refusing = SystemKeychain(service: "tests", search: { _, _ in status })
        #expect(throws: KeychainError(status: status)) { try refusing.read("any") }
        #expect(throws: KeychainError(status: status)) { try refusing.names() }
        #expect(throws: KeychainError(status: status)) {
            try KeychainStore(items: refusing).configs()
        }
    }

    @Test func anItemTheSystemDoesNotFindIsMissing() throws {
        let empty = SystemKeychain(
            service: "tests", search: { _, _ in errSecItemNotFound },
            erase: { _ in errSecItemNotFound })
        #expect(try empty.read("any") == nil)
        #expect(try empty.names() == [])
        try empty.delete("any")
    }

    /// A success without a value of the expected type says nothing about what is stored.
    @Test func aSuccessThatCarriesNoValueIsAnError() {
        let answers: [@Sendable () -> CFTypeRef?] = [{ nil }, { "text" as CFString }]
        for answer in answers {
            let odd = SystemKeychain(service: "tests", search: { _, found in
                found?.pointee = answer()
                return errSecSuccess
            })
            #expect(throws: KeychainError.self) { try odd.read("any") }
            #expect(throws: KeychainError.self) { try odd.names() }
        }
    }

    @Test(arguments: refusals)
    func aRefusedWriteOrDeleteIsAnError(status: OSStatus) {
        let update = SystemKeychain(
            service: "tests", update: { _, _ in status }, add: { _ in errSecSuccess })
        #expect(throws: KeychainError(status: status)) { try update.write("any", Data()) }
        let add = SystemKeychain(
            service: "tests", update: { _, _ in errSecItemNotFound }, add: { _ in status })
        #expect(throws: KeychainError(status: status)) { try add.write("any", Data()) }
        let delete = SystemKeychain(service: "tests", erase: { _ in status })
        #expect(throws: KeychainError(status: status)) { try delete.delete("any") }
    }

    /// Signing in again replaces a damaged entry, which an update in place cannot.
    @Test func aWriteOverAnItemThatCannotBeDecodedReplacesIt() throws {
        let steps = Mutex<[String]>([])
        let damaged = SystemKeychain(
            service: "tests", update: { _, _ in errSecDecode },
            add: { _ in
                steps.withLock { $0.append("add") }
                return errSecSuccess
            },
            erase: { _ in
                steps.withLock { $0.append("erase") }
                return errSecSuccess
            })
        _ = try damaged.write("any", Data())
        #expect(steps.withLock { $0 } == ["erase", "add"])
    }

    /// By its service alone, so it takes the items whose names cannot be listed too.
    @Test func everyItemOfTheServiceIsDeletedAtOnce() throws {
        let asked = Mutex<[[String]]>([])
        let keychain = SystemKeychain(service: "tests", erase: { query in
            let query = query as? [String: Any] ?? [:]
            asked.withLock {
                $0.append([
                    query[kSecAttrService as String] as? String ?? "none",
                    query[kSecAttrAccount as String] as? String ?? "every account",
                ])
            }
            return errSecSuccess
        })
        try keychain.deleteAll()
        #expect(asked.withLock { $0 } == [["tests", "every account"]])
        try SystemKeychain(service: "tests", erase: { _ in errSecItemNotFound }).deleteAll()
    }

    @Test(arguments: refusals)
    func aRefusedDeleteOfEverythingIsAnError(status: OSStatus) {
        let refusing = SystemKeychain(service: "tests", erase: { _ in status })
        #expect(throws: KeychainError(status: status)) { try refusing.deleteAll() }
    }

    @Test func aWriteSaysWhetherTheItemIsNew() throws {
        let known = SystemKeychain(service: "tests", update: { _, _ in errSecSuccess })
        #expect(try !known.write("any", Data()))
        let new = SystemKeychain(
            service: "tests", update: { _, _ in errSecItemNotFound }, add: { _ in errSecSuccess })
        #expect(try new.write("any", Data()))
    }

    /// Two first saves of one account: the later value is the newer token, so it goes over the
    /// item the other save added.
    @Test func aSaveThatLosesTheRaceToAddUpdatesInstead() throws {
        let updates = Mutex(0)
        let raced = SystemKeychain(
            service: "tests",
            update: { _, _ in
                updates.withLock { count in
                    count += 1
                    return count == 1 ? errSecItemNotFound : errSecSuccess
                }
            },
            add: { _ in errSecDuplicateItem })
        #expect(try !raced.write("any", Data()))
        #expect(updates.withLock { $0 } == 2)
    }
}
