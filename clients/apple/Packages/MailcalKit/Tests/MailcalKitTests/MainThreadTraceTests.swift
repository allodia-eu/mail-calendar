// The line `scripts/dev/thread_recorder.py` reads: a change here moves its pattern too.

#if DEBUG
import Synchronization
import XCTest

@testable import MailcalUI

final class MainThreadTraceTests: XCTestCase {
    func testOnlyAWaitAPersonWouldFeelIsLogged() {
        XCTAssertNil(MainThreadTrace.line(for: .milliseconds(99)))
        XCTAssertEqual(MainThreadTrace.line(for: .milliseconds(100)), "main thread: held 100 ms")
        XCTAssertEqual(MainThreadTrace.line(for: .seconds(2.5)), "main thread: held 2500 ms")
    }

    /// A main thread that is blocked, not busy: what no sampler outside the process can see.
    @MainActor
    func testABlockedMainThreadIsHeldForAsLongAsItWasBlocked() async throws {
        let collected = Collected()
        let thread = Thread { MainThreadTrace.watch { collected.add($0) } }
        thread.qualityOfService = .userInteractive
        thread.start()
        defer { thread.cancel() }
        try await Task.sleep(for: .milliseconds(200))
        collected.clear()
        // Twice the hold asserted: the watcher's own sleep runs long on a busy machine, and the part
        // of a hold before its next block was sent is not counted.
        blockThisThread(for: 1)
        try await Task.sleep(for: .milliseconds(200))
        let held = collected.lines.compactMap { Int($0.split(separator: " ")[3]) }.max() ?? 0
        XCTAssertGreaterThanOrEqual(held, 500, "\(collected.lines)")
    }

    /// `Thread.sleep` itself is refused in an async function.
    private func blockThisThread(for seconds: TimeInterval) { Thread.sleep(forTimeInterval: seconds) }

    private final class Collected: Sendable {
        private let kept = Mutex<[String]>([])
        var lines: [String] { kept.withLock { $0 } }
        func add(_ line: String) { kept.withLock { $0.append(line) } }
        func clear() { kept.withLock { $0 = [] } }
    }
}
#endif
