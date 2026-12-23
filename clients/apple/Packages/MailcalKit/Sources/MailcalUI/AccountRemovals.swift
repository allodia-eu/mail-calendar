// A person can remove every stored account while a background pass has read them and not opened its
// core yet. The core cannot know of that one, so what the pass read is told apart here.

import Synchronization

/// How often everything the app keeps in the Keychain was removed in this process.
final class AccountRemovals: Sendable {
    static let shared = AccountRemovals()

    private let removals = Mutex(0)

    var count: Int { removals.withLock { $0 } }

    /// Runs `remove` while no pass writes. Once it has worked, a pass that read the accounts before
    /// it writes no more; one that was refused left them stored, and their renewed sign-ins with them.
    func removing(_ remove: () throws -> Void) rethrows {
        try removals.withLock {
            try remove()
            $0 += 1
        }
    }

    /// Runs `store`, unless everything was removed since `count` was `read`. Returns whether it ran.
    func storing(readAt read: Int, _ store: () throws -> Void) rethrows -> Bool {
        try removals.withLock {
            guard $0 == read else { return false }
            try store()
            return true
        }
    }
}
