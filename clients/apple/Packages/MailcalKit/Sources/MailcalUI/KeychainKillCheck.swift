// Verification only: the app killed while it writes a Keychain item, and what the next launch finds
// (docs/credential-record.md, "What a host provides"). `scripts/dev/keychain-kill.sh` drives it.
#if DEBUG
import Foundation

/// `MAILCAL_KEYCHAIN_KILL` turns a launch into one round of the check, before any window or account:
/// it says what the last round's kill left, then writes until it kills itself.
///
/// - `replace:<µs>` replaces a stored value over and over; `first:<µs>` saves one where none was.
/// - `measure` times 50 replacements. `end` says what the last kill left and removes the item.
public enum KeychainKillCheck {
    private static let keychain = SystemKeychain(
        service: DevNamespace.currentKeychainService + ".kill-check")
    /// The round's mode, then a `<` before each write and a `>` after it.
    private static let trail = FileManager.default.temporaryDirectory.appending(path: "keychain-kill")

    /// A 4 KiB value that differs in every byte from the 250 before it.
    private static func value(_ write: Int) -> Data { Data(repeating: UInt8(write % 251), count: 4096) }

    public static func runIfRequested() {
        guard let request = ProcessInfo.processInfo.environment["MAILCAL_KEYCHAIN_KILL"] else { return }
        do {
            if let last = try? String(contentsOf: trail, encoding: .utf8) { say(try left(by: last)) }
            try? FileManager.default.removeItem(at: trail)
            let parts = request.split(separator: ":")
            switch (parts[0], parts.dropFirst().first.flatMap { UInt32($0) }) {
            case ("measure", _): try measure()
            case ("end", _): try keychain.delete("record")
            case (let mode, let delay?): try write(first: mode == "first", killedAfter: delay)
            default: say("error unknown request \(request)")
            }
        } catch { say("error \(error)") }
        exit(0)
    }

    private static func left(by last: String) throws -> String {
        let first = last.hasPrefix("first"), marks = last.count { $0 == "<" || $0 == ">" }
        let write = (marks + 1) / 2, inside = marks % 2 == 1
        let stored = try keychain.read("record")
        let found = switch stored {
        case value(write) where !first || marks > 0: "new"
        case value(write - 1) where !first && inside: "old"
        case nil where first && marks < 2: "absent"
        default: "OTHER \(stored.map { "\($0.count) bytes from \($0.first ?? 0)" } ?? "nothing")"
        }
        return "\(first ? "first" : "replace") \(inside ? "inside" : "between") \(found)"
    }

    private static func write(first: Bool, killedAfter delay: UInt32) throws {
        if first { try keychain.delete("record") } else { _ = try keychain.write("record", value(0)) }
        try Data((first ? "first " : "replace ").utf8).write(to: trail)
        let marks = try FileHandle(forWritingTo: trail)
        try marks.seekToEnd()
        Thread.detachNewThread {
            usleep(delay)
            kill(getpid(), SIGKILL)
        }
        for write in 1... {
            try marks.write(contentsOf: Data("<".utf8))
            _ = try keychain.write("record", value(write))
            try marks.write(contentsOf: Data(">".utf8))
            while first { pause() }
        }
    }

    private static func measure() throws {
        let clock = ContinuousClock()
        let times = try (0...50).map { write in
            try clock.measure { _ = try keychain.write("record", value(write)) } / .microseconds(1)
        }.dropFirst().sorted()
        say("a write takes \(Int(times[25])) µs, at most \(Int(times[49]))")
    }

    private static func say(_ line: String) {
        FileHandle.standardOutput.write(Data("keychain-kill: \(line)\n".utf8))
    }
}
#endif
