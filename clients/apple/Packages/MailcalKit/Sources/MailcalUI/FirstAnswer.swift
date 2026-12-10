// A script read that cannot hold its caller for longer than it means to.
//
// `evaluateJavaScript` answers when WebKit gets round to it, and a page that is busy, or a
// WebContent process that is slow under load, may take as long as it likes. A caller that awaits
// the answer holds whatever it captured until then, which for a closed composer is its editor and
// web view. So a read ends at the first of its answer, a deadline and its task's cancellation.

import Foundation

/// Resumes one continuation once: the first `resume` wins and later ones do nothing, including one
/// that arrives before the continuation is installed.
final class OnceResume<Value: Sendable>: @unchecked Sendable {
    private let lock = NSLock()
    private var continuation: CheckedContinuation<Value, Never>?
    private var early: Value?
    private var done = false

    fileprivate func install(_ continuation: CheckedContinuation<Value, Never>) {
        let answered: Value? = lock.withLock {
            if let early { return early }
            self.continuation = continuation
            return nil
        }
        if let answered { continuation.resume(returning: answered) }
    }

    func resume(_ value: Value) {
        let waiting: CheckedContinuation<Value, Never>? = lock.withLock {
            guard !done else { return nil }
            done = true
            guard let continuation else {
                early = value
                return nil
            }
            self.continuation = nil
            return continuation
        }
        waiting?.resume(returning: value)
    }
}

/// Runs `ask`, which answers through the resume it is handed, and returns that answer, or
/// `fallback` once `bound` has passed or the calling task is cancelled, whichever comes first.
@MainActor
func firstAnswer<Value: Sendable>(
    within bound: Duration? = nil,
    otherwise fallback: Value,
    _ ask: (OnceResume<Value>) -> Void
) async -> Value {
    let once = OnceResume<Value>()
    let deadline = bound.map { bound in
        Task {
            guard (try? await Task.sleep(for: bound)) != nil else { return }
            once.resume(fallback)
        }
    }
    defer { deadline?.cancel() }
    return await withTaskCancellationHandler {
        await withCheckedContinuation { continuation in
            once.install(continuation)
            ask(once)
        }
    } onCancel: {
        once.resume(fallback)
    }
}
