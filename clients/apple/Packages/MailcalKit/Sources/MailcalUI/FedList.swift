// The mail list as the core's list feed hands it over: a window of rows, then what to do to them
// (docs/list-feed.md). Plain values, so the rules are tested without a screen.

import MailcalBindings

/// The rows held from the feed, and what to tell it about them.
struct FedList {
    enum Taken {
        /// The rows held are still right.
        case kept
        /// Other rows, in the place of all there were.
        case window
        /// The rows held, changed where they stand.
        case changed
        /// The list on screen is not fed: draw the snapshot.
        case elsewhere
        /// Changes to rows this does not hold. The next call asks for everything.
        case refused
    }

    /// The fed rows, or `nil` while the list on screen is not fed.
    private(set) var rows: [SnapshotRow]?
    /// The list the rows are of, whichever is on screen.
    private(set) var name: ListName?
    /// Whether rows follow the last one.
    private(set) var more = false
    /// Why there are no rows.
    private(set) var emptyReason: EmptyReason?
    /// The revisions held, for the next call.
    private(set) var seen = ListFeedSeen(list: nil, pane: nil)

    mutating func take(_ update: ListFeedUpdate) -> Taken {
        let taken = take(update.list)
        // Rows that were not changed are still those of the list they came with.
        if taken != .refused {
            name = update.name
            more = update.more
            emptyReason = update.emptyReason
        }
        return taken
    }

    private mutating func take(_ update: ListUpdate?) -> Taken {
        switch update {
        case nil:
            return .kept
        case .elsewhere(let revision):
            rows = nil
            seen.list = revision
            return .elsewhere
        case .window(let revision, let window):
            rows = window
            seen.list = revision
            return .window
        case .changes(let base, let revision, let ops):
            guard base == seen.list, var changed = rows else {
                seen.list = nil
                return .refused
            }
            // In the order given: each position counts in the list as the ones before left it.
            for op in ops {
                switch op {
                case .remove(let at): changed.remove(at: Int(at))
                case .insert(let at, let row): changed.insert(row, at: Int(at))
                case .replace(let at, let row): changed[Int(at)] = row
                }
            }
            rows = changed
            seen.list = revision
            return .changed
        }
    }

    mutating func take(pane: ListFeedPane) { seen.pane = pane.revision }
}

/// Waits on a list feed, off the main actor, and hands over one update at a time. The feed is asked
/// again only once `apply` has returned, so a burst arrives as one update.
///
/// Cancelling a task does not end the feed's wait, so this ends it: when told to, and when let go.
final class ListFeedLoop: Sendable {
    private let feed: any ListFeedProtocol

    /// `apply` returns what is held now, or `nil` when there is nobody left to draw it.
    init(
        _ feed: any ListFeedProtocol,
        apply: @escaping @MainActor @Sendable (ListFeedUpdate) -> ListFeedSeen?
    ) {
        self.feed = feed
        Task.detached {
            var seen = ListFeedSeen(list: nil, pane: nil)
            while let update = await feed.next(seen: seen), let held = await apply(update) {
                seen = held
            }
        }
    }

    func stop() { feed.stop() }

    deinit { feed.stop() }
}
