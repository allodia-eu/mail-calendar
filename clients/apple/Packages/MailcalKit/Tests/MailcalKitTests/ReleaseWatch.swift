// Waits for objects to be released, by their release rather than by a clock.
//
// A token rides on each watched object as an associated object, so it goes when the object does,
// and its deinit counts the release. The wait resumes on the last one. Polling a weak reference on
// a fixed budget instead fails whenever a loaded machine is slower than the budget, which says
// nothing about whether the object leaked.

import Foundation
import ObjectiveC

final class ReleaseWatch: @unchecked Sendable {
    private let lock = NSLock()
    private var left = 0
    private var waiter: CheckedContinuation<Bool, Never>?

    /// Counts `object` as released once it is gone.
    func watch(_ object: AnyObject) {
        lock.withLock { left += 1 }
        let token = Token { [self] in released() }
        objc_setAssociatedObject(object, Token.key, token, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }

    /// Whether every watched object was released within `bound`. The bound is a safety net for a
    /// real leak, not the time a release is expected to take.
    func allReleased(within bound: Duration = .seconds(30)) async -> Bool {
        let timer = Task { [self] in
            try? await Task.sleep(for: bound)
            resume(with: false)
        }
        defer { timer.cancel() }
        return await withCheckedContinuation { waiter in
            let done = lock.withLock {
                if left == 0 { return true }
                self.waiter = waiter
                return false
            }
            if done { waiter.resume(returning: true) }
        }
    }

    private func released() {
        let last = lock.withLock {
            left -= 1
            return left == 0
        }
        if last { resume(with: true) }
    }

    private func resume(with result: Bool) {
        let waiter = lock.withLock {
            defer { self.waiter = nil }
            return self.waiter
        }
        waiter?.resume(returning: result)
    }
}

private final class Token {
    nonisolated(unsafe) static let key = UnsafeMutableRawPointer.allocate(byteCount: 1, alignment: 1)

    private let onRelease: () -> Void

    init(_ onRelease: @escaping () -> Void) { self.onRelease = onRelease }

    deinit { onRelease() }
}
