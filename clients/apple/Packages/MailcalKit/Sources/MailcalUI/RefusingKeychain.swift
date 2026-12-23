// Verification only: a Keychain that refuses, for the screens and the retries a locked device brings
// (docs/debugging.md).
#if DEBUG
import Foundation
import Security

/// `MAILCAL_KEYCHAIN_FAILS` names the calls to refuse as a locked Keychain does, separated by
/// commas: `read`, `list`, `write`, `delete`. With `MAILCAL_KEYCHAIN_ANSWERS_ONCE` naming a path,
/// they are refused only until there is a file there, which is how a test unlocks it mid-run.
struct RefusingKeychain: KeychainItems {
    enum Call: Substring {
        case read, list, write, delete
    }

    let items: any KeychainItems
    let refused: Set<Call>
    let answersOnce: String?

    /// `items`, refusing what this launch was asked to refuse, if anything.
    static func ifRequested(
        over items: any KeychainItems,
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) -> any KeychainItems {
        let refused = (environment["MAILCAL_KEYCHAIN_FAILS"] ?? "").split(separator: ",")
            .compactMap(Call.init)
        guard !refused.isEmpty else { return items }
        return RefusingKeychain(
            items: items, refused: Set(refused),
            answersOnce: environment["MAILCAL_KEYCHAIN_ANSWERS_ONCE"])
    }

    func read(_ name: String) throws -> Data? {
        try pass(.read)
        return try items.read(name)
    }

    func write(_ name: String, _ value: Data) throws -> Bool {
        try pass(.write)
        return try items.write(name, value)
    }

    func delete(_ name: String) throws {
        try pass(.delete)
        try items.delete(name)
    }

    func deleteAll() throws {
        try pass(.delete)
        try items.deleteAll()
    }

    func names() throws -> [String] {
        try pass(.list)
        return try items.names()
    }

    private func pass(_ call: Call) throws {
        guard refused.contains(call) else { return }
        if let answersOnce, FileManager.default.fileExists(atPath: answersOnce) { return }
        throw KeychainError(status: errSecInteractionNotAllowed)
    }
}
#endif
