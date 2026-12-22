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
/// stored. Any other failed read (a locked Keychain, one that may not ask in the background) is an
/// error, and no index is ever written from one: that would drop every account it did not name.
struct KeychainStore {
    static let shared = KeychainStore(
        // Production, or, in a DEBUG build, the isolated dev namespace that replaces it. The
        // decision (and the reasoning) lives in `DevNamespace`, shared with the engine store
        // directory and the preference domain so the three cannot drift apart.
        items: SystemKeychain(service: DevNamespace.currentKeychainService))

    /// The ordered list of account ids; each account's config lives under `itemName(id)`.
    static let indexName = "account-index"
    private static let itemPrefix = "account:"

    let items: any KeychainItems

    static func itemName(_ id: String) -> String { itemPrefix + id }

    /// Every stored account's config TOML, in the order they were added (empty on first run).
    /// The host passes these to `MailcalApp.newAccounts`, which re-derives each id.
    ///
    /// Throws when it cannot tell what is stored. An account whose own item cannot be read is
    /// handed on as an empty config: the core leaves it out and says that it did
    /// (docs/notices.md, `AccountsSkipped`), and the others still load. An id whose item is gone is
    /// skipped.
    func configs() throws -> [String] {
        try ids().compactMap { id in
            do {
                return try items.read(Self.itemName(id)).map { String(decoding: $0, as: UTF8.self) }
            } catch {
                logStoreWarning("a stored account could not be read: \(error)")
                return ""
            }
        }
    }

    /// Stores `config` under account `id` in its own item, replacing that account's entry (a
    /// reconnect / rotated token), and appends a new id to the ordered index, so the switcher
    /// stays stable.
    ///
    /// Replacing an entry never touches the index, so a rotated token is kept whatever state the
    /// index is in. A new account whose index entry cannot be written is taken back out, because
    /// the core tells the person that a refused add stored nothing.
    func save(id: String, config: String) throws {
        guard try items.write(Self.itemName(id), Data(config.utf8)) else { return }
        do {
            try writeIndex(try ids().filter { $0 != id } + [id])
        } catch {
            try? items.delete(Self.itemName(id))
            throw error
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
            try writeIndex(try ids().filter { $0 != id })
        } catch {
            logStoreWarning("a removed account is still in the list of accounts: \(error)")
        }
    }

    /// Every stored account's id: the index's, in its order, then any item it does not name, oldest
    /// first, so an index that is lost, damaged or short loses no account.
    private func ids() throws -> [String] {
        let index = try items.read(Self.indexName)
            .flatMap { try? JSONDecoder().decode([String].self, from: $0) }
        do {
            let stored = try items.names()
                .filter { $0.hasPrefix(Self.itemPrefix) }
                .map { String($0.dropFirst(Self.itemPrefix.count)) }
            let ordered = index ?? []
            return ordered + stored.filter { !ordered.contains($0) }
        } catch {
            // With no index either, nothing stored and everything lost look the same.
            guard let index else { throw error }
            logStoreWarning("the stored accounts could not be listed: \(error)")
            return index
        }
    }

    private func writeIndex(_ ids: [String]) throws {
        _ = try items.write(Self.indexName, JSONEncoder().encode(ids))
    }
}

private func logStoreWarning(_ message: String) {
    FileLog.shared.append(level: "WARN", target: "accounts", message: message)
}
