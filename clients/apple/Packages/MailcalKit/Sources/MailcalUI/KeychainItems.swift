// The Security-framework glue under `KeychainStore`: one generic-password item per account name in
// one Keychain service. What an item means, and which failure matters, is decided there.

import Foundation
import Security

/// A Keychain call that was refused, with the status the OS gave. "Not found" is an answer and is
/// never one of these.
struct KeychainError: Error, Equatable, CustomStringConvertible {
    let status: OSStatus

    var description: String { "Keychain status \(status)" }
}

/// The named items `KeychainStore` keeps, so a test can put a failing Keychain under it.
protocol KeychainItems: Sendable {
    /// The value stored under `name`, or `nil` when there is no such item.
    func read(_ name: String) throws -> Data?
    /// Stores `value` under `name`. Returns whether the item is new.
    func write(_ name: String, _ value: Data) throws -> Bool
    /// Removes `name`. One that was not there is a success: that is the end state asked for.
    func delete(_ name: String) throws
    /// Every stored item's name, oldest first.
    func names() throws -> [String]
}

/// The device's own Keychain.
struct SystemKeychain: KeychainItems {
    let service: String
    /// The OS call every read goes through, so a test can answer with a status of its own.
    var search: @Sendable (CFDictionary, UnsafeMutablePointer<CFTypeRef?>?) -> OSStatus = {
        SecItemCopyMatching($0, $1)
    }

    // macOS has two keychains: the ACL-scoped file (login) keychain and the iOS-style,
    // access-group-scoped DATA-PROTECTION keychain. Use the data-protection keychain whenever this
    // build carries a keychain-access-group entitlement, the Mac App Store build (its Mac App Store
    // provisioning profile grants the group) and iOS, so credential storage matches iOS and is
    // prompt-free (the file keychain re-prompts when the code signature that owns an item changes).
    // The Developer ID .dmg and the ad-hoc dev build have NO access group, so the data-protection
    // keychain would reject every SecItem call with errSecMissingEntitlement; they stay on the file
    // keychain, unchanged. We read our OWN entitlements to decide, so one binary does the right
    // thing under each signing/distribution with no build flag. (On the file-keychain path this
    // flag is false, identical to omitting it, macOS defaults to the file keychain.)
    #if os(macOS)
    private static let usesDataProtection: Bool = {
        guard let task = SecTaskCreateFromSelf(nil),
            let groups = SecTaskCopyValueForEntitlement(
                task, "keychain-access-groups" as CFString, nil) as? [String]
        else { return false }
        return !groups.isEmpty
    }()
    #else
    // iOS/iPadOS have only the data-protection keychain.
    private static let usesDataProtection = true
    #endif

    func read(_ name: String) throws -> Data? {
        #if DEBUG
        // Verification only: the Keychain as a locked device answers it (docs/debugging.md).
        if ProcessInfo.processInfo.environment["MAILCAL_KEYCHAIN_FAILS"] == "1" {
            throw KeychainError(status: errSecInteractionNotAllowed)
        }
        #endif
        var query = item(name)
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        return try copyMatching(query) as? Data
    }

    func write(_ name: String, _ value: Data) throws -> Bool {
        // Update in place when the item already exists. Delete-then-add changes the item's
        // Keychain ACL owner to the current code signature, which is hostile to local dev builds:
        // the app can start prompting for the Keychain password again after every rebuild.
        let update: [String: Any] = [kSecValueData as String: value]
        let status = SecItemUpdate(item(name) as CFDictionary, update as CFDictionary)
        if status != errSecItemNotFound {
            try check(status)
            return false
        }

        var add = item(name)
        add[kSecValueData as String] = value
        add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
        // No custom `kSecAttrAccess` here, deliberately. An "any application" ACL (a nil
        // trusted-application list, as `security add-generic-password -A` writes) looks like it
        // would stop a rebuilt dev build re-prompting, but it does NOT: since Sierra the file
        // keychain also gates access on a **partition id**, and the item's partition is the
        // creating binary's `cdhash:` when it is ad-hoc signed. Measured, an item written that
        // way is unreadable without a prompt by a second binary, and so is one written by
        // `-A` itself. What actually fixes it is signing the dev build with a persistent
        // certificate, which makes the partition `teamid:` and the ACL entry cert-based, both
        // stable across rebuilds; `Scripts/build-and-run.sh` does that.
        try check(SecItemAdd(add as CFDictionary, nil))
        return true
    }

    func delete(_ name: String) throws {
        let status = SecItemDelete(item(name) as CFDictionary)
        if status != errSecItemNotFound { try check(status) }
    }

    /// Reads attributes and no value, so it asks for no item's own access grant and prompts for
    /// none on the Mac's file keychain.
    func names() throws -> [String] {
        var query = item(nil)
        query[kSecReturnAttributes as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitAll
        let found = try copyMatching(query) as? [[String: Any]] ?? []
        func created(_ item: [String: Any]) -> Date {
            item[kSecAttrCreationDate as String] as? Date ?? .distantPast
        }
        return found.sorted { created($0) < created($1) }
            .compactMap { $0[kSecAttrAccount as String] as? String }
    }

    private func item(_ name: String?) -> [String: Any] {
        var query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecUseDataProtectionKeychain as String: Self.usesDataProtection,
        ]
        if let name { query[kSecAttrAccount as String] = name }
        return query
    }

    /// What `query` matches, or `nil` when nothing does.
    private func copyMatching(_ query: [String: Any]) throws -> CFTypeRef? {
        var found: CFTypeRef?
        let status = search(query as CFDictionary, &found)
        if status == errSecItemNotFound { return nil }
        try check(status)
        return found
    }

    private func check(_ status: OSStatus) throws {
        guard status == errSecSuccess else { throw KeychainError(status: status) }
    }
}
