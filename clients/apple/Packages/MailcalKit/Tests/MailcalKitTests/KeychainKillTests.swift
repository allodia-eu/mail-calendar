// A stored record and a process that is killed while it writes one (docs/credential-record.md,
// "What a host provides"). macOS only: an exit test needs a second process.

#if os(macOS)
import Foundation
import Security
import Testing

@testable import MailcalUI

/// A keychain file of the test's own, so that no kill lands on the login keychain. The calls and
/// the file format are the ones a build without a keychain access group uses.
@diagnose(DeprecatedDeclaration, as: ignored, reason: "nothing newer opens a keychain by its path")
private func fileKeychain(_ path: String, create: Bool = false) throws -> SystemKeychain {
    // A question to the person at the Mac becomes an error, here and in the child.
    SecKeychainSetUserInteractionAllowed(false)
    var opened: SecKeychain?
    let status = create
        ? SecKeychainCreate(path, 4, "test", false, nil, &opened) : SecKeychainOpen(path, &opened)
    nonisolated(unsafe) let file = try #require(status == errSecSuccess ? opened : nil)
    @Sendable func with(_ key: CFString, _ value: Any, _ query: CFDictionary) -> CFDictionary {
        let query = NSMutableDictionary(dictionary: query)
        query[key] = value
        return query
    }
    return SystemKeychain(
        service: "eu.allodia.mailcal.kill-tests",
        search: { SecItemCopyMatching(with(kSecMatchSearchList, [file], $0), $1) },
        update: { SecItemUpdate(with(kSecMatchSearchList, [file], $0), $1) },
        add: { SecItemAdd(with(kSecUseKeychain, file, $0), nil) },
        erase: { SecItemDelete(with(kSecMatchSearchList, [file], $0)) })
}

/// Two values that differ in every byte, at the size of a record with a long access token.
private func value(_ write: Int) -> Data { Data(repeating: write % 2 == 0 ? 0x61 : 0x62, count: 4096) }

// Inside that serialised suite so the two never overlap: a process being spawned holds a copy of
// every open descriptor for a moment, and with it the `flock` those tests expect to be released.
extension ComposerStagingTests { struct KeychainKillTests {
    /// Runs 0 to 3 each replace a stored value until they are killed, 50 times over; run 4 saves a
    /// first one. Each has a keychain of its own, so they can go side by side.
    @Test func aKillDuringAWriteLeavesAWholeValue() async throws {
        try await withThrowingTaskGroup(of: Void.self) { runs in
            for run in 0..<5 { runs.addTask { try await killWrites(run: run) } }
            try await runs.waitForAll()
        }
    }

    private func killWrites(run: Int) async throws {
        let first = run == 4
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let (path, log) = (folder.appending(path: "t.keychain-db").path, folder.appending(path: "log"))
        let keychain = try fileKeychain(path, create: true)
        if !first { _ = try keychain.write("record", value(0)) }
        var (next, old, new, finished) = (1, 0, 0, 0)

        for kill in 0..<50 {
            if first { try keychain.delete("record") }
            try Data().write(to: log)
            // Across one write and a little more: it takes 3 to 20 ms.
            let delay = UInt32(kill * 300 + run * 75)
            await #expect(processExitsWith: .signal(SIGKILL)) {
                [path = path as String, log = log as URL, next = next as Int, first = first as Bool,
                    delay = delay as UInt32] in
                endWriter(after: childLimit) {
                    fputs("the writer was still running after \(childLimit / 1_000_000) seconds\n", stderr)
                    _exit(EXIT_FAILURE)
                }
                let keychain = try fileKeychain(path)
                let log = try FileHandle(forWritingTo: log)
                endWriter(after: delay) { Darwin.kill(getpid(), SIGKILL) }
                for write in next... {
                    try log.write(contentsOf: Data([1]))
                    _ = try keychain.write("record", value(write))
                    try log.write(contentsOf: Data([2]))
                    while first { pause() }
                }
            }

            // One mark before each write and one after it: an odd count is a kill inside one.
            let marks = try Data(contentsOf: log).count
            let last = next + (marks + 1) / 2 - 1
            let before = first ? nil : value(last - 1)
            let stored = try keychain.read("record")
            if marks % 2 == 0 {
                finished += 1
                #expect(stored == (first && marks == 0 ? nil : value(last)), "kill \(kill)")
            } else {
                #expect(stored == before || stored == value(last), "kill \(kill)")
                if stored == before { old += 1 } else if stored == value(last) { new += 1 }
            }
            next = stored == value(last) ? last + 1 : last
        }
        print("50 kills, first save \(first): inside a write \(old) old, \(new) new;",
            "between writes \(finished)")
        #expect(old + new > 0, "no kill landed inside a write, so nothing was proved")
    }
} }

/// The longest a child may take, in microseconds, whatever the keychain does.
private let childLimit: UInt32 = 20_000_000

/// Ends the child it is called in, `delay` microseconds later.
///
/// ⚠️ On a thread of the child's own, never from a task in the parent: the parent reads what a child
/// reports with a blocking call on one of Swift's few task threads, until that child ends. With as
/// many children as there are such threads, a task that should end them never runs.
private func endWriter(after delay: UInt32, _ end: @escaping @Sendable () -> Void) {
    Thread.detachNewThread {
        usleep(delay)
        end()
    }
}
#endif
