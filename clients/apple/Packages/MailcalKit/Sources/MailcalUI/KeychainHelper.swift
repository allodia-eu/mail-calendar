// Secure credential storage for Apple platforms: every account's config (TOML, including the password
// for IMAP or the refresh token for Microsoft 365) is kept in the Keychain, the OS secure
// store, rather than a plaintext file on disk.
//
// Layout: ONE generic-password item per account (account "account:<id>"), plus a small index
// item ("account-index") holding the ordered ids, so the switcher keeps add-order and an
// account can be added, replaced, or removed on its own. This is the per-account model behind
// account management (removing an individual account), matching Windows' Credential Manager
// store (../windows/Mailcal/Services/CredentialStore.cs) and Android's Keystore-sealed vault
// (../android/.../SecureStore.kt). No size chunking here, unlike
// Windows' 2560-byte per-credential cap, the Keychain holds a large refresh-token config in one
// item. The Security-framework calls are `KeychainItems.swift`.

import Foundation
import MailcalBindings

/// Reads/writes the configured accounts in the Apple Keychain, one generic-password item per
/// account under an ordered index, so adding, replacing, or removing one never disturbs the
/// others.
///
/// **The items are the accounts; the index is only their order.** Only "not found" means nothing is
/// stored. Any other failure (a locked Keychain, one that may not ask in the background) is not an
/// answer: no index is written from one, and an index never stands in for the list of items, since
/// the core purges what it holds for an account it is not given.
struct KeychainStore {
    static let shared: KeychainStore = {
        // Production, or, in a DEBUG build, the isolated dev namespace that replaces it. The
        // decision (and the reasoning) lives in `DevNamespace`, shared with the engine store
        // directory and the preference domain so the three cannot drift apart.
        let system = SystemKeychain(service: DevNamespace.currentKeychainService)
        #if DEBUG
        return KeychainStore(items: RefusingKeychain.ifRequested(over: system))
        #else
        return KeychainStore(items: system)
        #endif
    }()

    /// The ordered list of account ids; each account's config lives under `itemName(id)`.
    static let indexName = "account-index"
    private static let itemPrefix = "account:"

    let items: any KeychainItems

    static func itemName(_ id: String) -> String { itemPrefix + id }

    /// Every stored account's config TOML, in the order they were added (empty on first run).
    /// The host passes these to `MailcalApp.newAccounts`, which re-derives each id.
    ///
    /// Throws when it cannot tell what is stored, and when it can read no mail account and was
    /// refused one, which may be whole: the app would open on an empty mailbox. Any other item that
    /// cannot be read is handed on as an empty config: the core leaves it out and says that it did
    /// (docs/notices.md, `AccountsSkipped`). So is a damaged one, which stays where it is until its
    /// account is signed in to again. An id whose item is gone is skipped.
    func configs() throws -> [String] {
        let stored = try storedIds()
        var order: [String] = []
        do {
            order = try index()
        } catch {
            logStoreWarning("the order of the accounts could not be read: \(error)")
        }
        var accountRefusal: (any Error)?
        let configs: [String] = Self.ordered(stored, by: order).compactMap { id in
            do {
                return try items.read(Self.itemName(id)).map { String(decoding: $0, as: UTF8.self) }
            } catch {
                logStoreWarning("a stored account could not be read: \(error)")
                let damaged = (error as? KeychainError)?.isDamage ?? false
                if !damaged, !isReservedId(accountId: id) { accountRefusal = error }
                return ""
            }
        }
        if let accountRefusal, holdsNoMailAccount(configs) { throw accountRefusal }
        return configs
    }

    /// Stores `config` under account `id` in its own item, replacing that account's entry (a
    /// reconnect / rotated token), and adds a new id at the end of the ordered index, so the
    /// switcher stays stable. Throws when the item itself is not stored.
    ///
    /// Replacing an entry never touches the index. A new one the index cannot name is found from
    /// its item, after the accounts it does name, so that is no failure to report.
    func save(id: String, config: String) throws {
        guard try items.write(Self.itemName(id), Data(config.utf8)) else { return }
        do {
            try writeIndex(Self.ordered(storedIds(), by: index()))
        } catch {
            logStoreWarning("a new account was stored but not its place in the order: \(error)")
        }
    }

    /// Removes account `id`: deletes its item and drops it from the ordered index. Throws when the
    /// item is still there; an id that was not stored is a success, since that is already the
    /// desired end state. The account's runtime removal is the core's job
    /// (`AccountPageIntent.remove`), which calls this itself.
    ///
    /// An index that cannot be read or written then keeps an id with no item, which `configs`
    /// skips: the account is gone all the same, so that is no failure to report.
    func remove(id: String) throws {
        try items.delete(Self.itemName(id))
        do {
            try writeIndex(Self.ordered(storedIds(), by: index()).filter { $0 != id })
        } catch {
            logStoreWarning("an account was removed but not its place in the order: \(error)")
        }
    }

    /// Removes everything the app keeps in the Keychain: the accounts, their order and the core's own
    /// entries. For accounts that stay unreadable, where a person cannot reach the items otherwise
    /// (docs/boot-sequence.md, rule 4). Throws when any of it may still be there.
    func removeEverything() throws {
        try items.deleteAll()
    }

    /// The accounts there are items for, oldest first.
    private func storedIds() throws -> [String] {
        try items.names()
            .filter { $0.hasPrefix(Self.itemPrefix) }
            .map { String($0.dropFirst(Self.itemPrefix.count)) }
    }

    /// The ids in the order they were added; empty when there is no index, or a damaged one.
    private func index() throws -> [String] {
        try items.read(Self.indexName)
            .flatMap { try? JSONDecoder().decode([String].self, from: $0) } ?? []
    }

    /// `index`, then every stored id it does not name, so an index that is lost, damaged or short
    /// loses no account.
    private static func ordered(_ stored: [String], by index: [String]) -> [String] {
        index + stored.filter { !index.contains($0) }
    }

    private func writeIndex(_ ids: [String]) throws {
        _ = try items.write(Self.indexName, JSONEncoder().encode(ids))
    }
}

private func logStoreWarning(_ message: String) {
    FileLog.shared.append(level: "WARN", target: "accounts", message: message)
}
