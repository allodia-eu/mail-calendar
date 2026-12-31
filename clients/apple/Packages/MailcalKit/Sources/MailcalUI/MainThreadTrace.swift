// How long the main thread keeps a block waiting, in numbers: what a person feels as a hang.
//
// A thread of its own puts a block on the main queue twenty times a second and the block says how
// long it waited, so the wait counts everything ahead of it, a blocked main thread as well as a
// busy one. A sampler outside the process cannot tell a blocked main thread from an idle one.
//
// A hold is under-reported by up to one `interval`: the part before the next block was sent. A sheet
// or alert that opens or closes reads as a hold of 300 to 500 ms, which is its animation.
//
// Compiled into a debug build only, and off unless `MAILCAL_MAIN_THREAD_TRACE=1` is set at launch.
// It logs durations only (docs/logging.md); `scripts/dev/thread_recorder.py` reads the lines.

#if DEBUG
import Foundation

enum MainThreadTrace {
    nonisolated static let interval: TimeInterval = 0.05
    nonisolated static let threshold = Duration.milliseconds(100)

    static func start() {
        guard ProcessInfo.processInfo.environment["MAILCAL_MAIN_THREAD_TRACE"] == "1" else { return }
        logAppleLifecycle("main thread: trace on")
        let thread = Thread { watch(report: logAppleLifecycle) }
        thread.name = "main thread trace"
        thread.qualityOfService = .userInteractive
        thread.start()
    }

    /// The log line for a wait worth one, else nothing.
    nonisolated static func line(for wait: Duration) -> String? {
        guard wait >= threshold else { return nil }
        return "main thread: held \(Int((wait / .milliseconds(1)).rounded())) ms"
    }

    nonisolated static func watch(report: @escaping @Sendable (String) -> Void) {
        while !Thread.current.isCancelled {
            let answered = DispatchSemaphore(value: 0)
            // Stops while the Mac sleeps, so a closed lid is not a hang.
            let asked = SuspendingClock.now
            DispatchQueue.main.async {
                if let line = line(for: asked.duration(to: .now)) { report(line) }
                answered.signal()
            }
            answered.wait()
            Thread.sleep(forTimeInterval: interval)
        }
    }
}
#endif
