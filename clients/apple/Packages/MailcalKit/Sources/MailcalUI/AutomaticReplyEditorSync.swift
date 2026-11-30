// What the automatic reply's editor keeps to send what was written in order (AutomaticReplyEditor).
// A plain value, so the unit suite can pin it without a web view.
//
// Reading the editor is two round trips: its change count, then, where that moved, its HTML. A read
// started while another is between its trips must not let what waits on it (Done) go before the
// other's `SetMessage`, so every read is counted until it ends and what waits runs only once none
// is left. A load starts a new generation: an answer to a read begun before it is dropped, and
// nothing counts as an edit until the load's own count is in.

struct AutomaticReplyEditorSync<Waiting> {
    /// One read of the editor, from `begin` to `end`, or one load, from `load` to `seeded`.
    struct Read: Equatable {
        fileprivate let generation: UInt64
    }

    /// The change count edits are measured from.
    private enum Revision {
        /// A load is going in: nothing counts until its own count is read.
        case seeding
        /// The count last seen, or `nil` where the load's count could not be read and the first
        /// count read becomes it.
        case seeded(Int?)
    }

    /// Moves with each load.
    private var generation: UInt64 = 0
    /// The seed last loaded.
    private(set) var loaded: UInt64?
    private var revision = Revision.seeding
    /// Reads started and not ended.
    private var reading = 0
    /// What runs once no read is left, in the order it was asked.
    private var waiting: [Waiting] = []

    /// Whether the message with `seed` is to be loaded: one the editor has not loaded.
    func reloads(_ seed: UInt64) -> Bool {
        loaded != seed
    }

    /// The message with `seed` goes in: a new generation, in which nothing counts as an edit until
    /// `seeded` is told what the load left.
    mutating func load(_ seed: UInt64) -> Read {
        generation += 1
        loaded = seed
        revision = .seeding
        return Read(generation: generation)
    }

    /// The change count `load` left: the baseline, where no other load came since.
    mutating func seeded(_ load: Read, count: Int?) {
        guard load.generation == generation else { return }
        revision = .seeded(count.flatMap { $0 >= 0 ? $0 : nil })
    }

    /// Starts a read, with `then` to run once it and every read before it have ended.
    mutating func begin(_ then: Waiting) -> Read {
        reading += 1
        waiting.append(then)
        return Read(generation: generation)
    }

    /// The change count `read` got: whether the editor's HTML is to be read and sent.
    mutating func counted(_ read: Read, count: Int?) -> Bool {
        guard read.generation == generation, let now = count, now >= 0 else { return false }
        switch revision {
        case .seeding:
            return false
        case .seeded(nil):
            revision = .seeded(now)
            return false
        case let .seeded(last?):
            guard now != last else { return false }
            revision = .seeded(now)
            return true
        }
    }

    /// The seed the HTML `read` got was written over, to send it with; `nil` where a load came
    /// since, and it is dropped.
    func written(_ read: Read) -> UInt64? {
        read.generation == generation ? loaded : nil
    }

    /// Ends a read: what waits, once no read is left.
    mutating func end() -> [Waiting] {
        reading = max(reading - 1, 0)
        guard reading == 0 else { return [] }
        defer { waiting.removeAll() }
        return waiting
    }
}
