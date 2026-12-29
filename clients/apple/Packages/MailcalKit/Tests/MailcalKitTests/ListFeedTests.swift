// The mail list drawn from the core's list feed (docs/list-feed.md): what each answer does to the
// rows held, and what is asked for next.

import Foundation
import MailcalBindings
import Synchronization
import Testing

@testable import MailcalUI

private func row(_ key: String, unread: Bool = false) -> SnapshotRow {
    let swatch = Swatch(background: "#4C6EF5", text: "#FFFFFF", border: "#3B5BDB")
    return .flat(row: FlatRow(
        account: "acct-1", key: key, subject: "Subject \(key)", from: "sender",
        avatar: Avatar(initials: "S", light: swatch, dark: swatch, imagePath: nil),
        date: "2026-07-20", unread: unread, flagged: false, hasAttachment: false,
        importance: .normal, preview: ""))
}

private func keys(_ rows: [SnapshotRow]?) -> String? {
    rows?.map { SelectionKey($0).id }.joined()
}

private func window(_ revision: UInt64, _ keys: String) -> ListUpdate {
    .window(revision: revision, rows: keys.map { row(String($0)) })
}

@Suite struct FedListTests {
    private func holding(_ keys: String) -> FedList {
        var list = FedList()
        _ = list.take(window(1, keys))
        return list
    }

    @Test func aWindowTakesThePlaceOfEveryRow() {
        var list = holding("abc")
        #expect(list.take(window(2, "xy")) == .window)
        #expect(keys(list.rows) == "xy")
        #expect(list.seen.list == 2)
    }

    /// Each position counts in the list as the changes before it left it. Every one of these gives
    /// another list when they are sorted, taken backwards, or counted in the list as it was.
    @Test(arguments: [
        ([.remove(at: 3), .remove(at: 1)], "ace"),
        ([.remove(at: 1), .remove(at: 1)], "ade"),
        ([.insert(at: 0, row: row("x")), .insert(at: 1, row: row("y"))], "xyabcde"),
        ([.insert(at: 2, row: row("x")), .insert(at: 2, row: row("y"))], "abyxcde"),
        ([.remove(at: 4), .remove(at: 0), .insert(at: 0, row: row("e")), .replace(at: 2, row: row("C"))], "ebCd"),
        ([.insert(at: 5, row: row("x")), .remove(at: 0), .replace(at: 4, row: row("y"))], "bcdey"),
    ] as [([ListOp], String)])
    func changesAreMadeOneAfterAnother(ops: [ListOp], expected: String) {
        var list = holding("abcde")
        #expect(list.take(.changes(base: 1, revision: 2, ops: ops)) == .changed)
        #expect(keys(list.rows) == expected)
        #expect(list.seen.list == 2)
    }

    @Test func aReplacedRowKeepsItsPlaceAndItsIdentity() {
        var list = holding("abc")
        _ = list.take(.changes(base: 1, revision: 2, ops: [.replace(at: 1, row: row("b", unread: true))]))
        #expect(list.rows?.map(\.rowID) == holding("abc").rows?.map(\.rowID))
        #expect(list.rows?[1] == row("b", unread: true))
    }

    @Test func changesToOtherRowsAreNotMadeAndEverythingIsAskedFor() {
        var list = holding("abc")
        #expect(list.take(.changes(base: 7, revision: 8, ops: [.remove(at: 0)])) == .refused)
        #expect(keys(list.rows) == "abc")
        #expect(list.seen.list == nil)
        #expect(list.take(window(9, "bc")) == .window)
        #expect(list.seen.list == 9)
    }

    @Test func noChangesStillMakeARevision() {
        var list = holding("abc")
        #expect(list.take(.changes(base: 1, revision: 2, ops: [])) == .changed)
        #expect(keys(list.rows) == "abc")
        #expect(list.seen.list == 2)
        #expect(list.take(nil) == .kept)
        #expect(list.seen.list == 2)
    }

    @Test func aListThatIsNotFedDropsTheRowsUntilTheNextWindow() {
        var list = holding("abc")
        #expect(list.take(.elsewhere(revision: 2)) == .elsewhere)
        #expect(list.rows == nil)
        #expect(list.seen.list == 2)
        #expect(list.take(window(3, "abc")) == .window)
        #expect(keys(list.rows) == "abc")
    }
}

@MainActor @Suite struct ListFeedModelTests {
    private let model = MailboxModel()

    init() { model.listFeed = ListFeedLoop(ScriptedFeed([])) { _ in nil } }

    private func take(_ list: ListUpdate?, more: Bool = false, pane: ListFeedPane? = nil) {
        _ = model.takeFeed(ListFeedUpdate(list: list, more: more, pane: pane))
    }

    /// The core answers every request in a fed list, with no rows when there are none.
    @Test func aRequestForMoreIsOutUntilTheListIsAnswered() {
        take(window(1, "ab"), more: true)
        #expect(model.hasMore)
        model.showMore()
        #expect(model.loadMorePending)

        take(nil, more: true)
        model.reload(.mailboxList)
        #expect(model.loadMorePending, "neither the pane nor a snapshot answers it")

        take(.changes(base: 1, revision: 2, ops: []), more: false)
        #expect(!model.loadMorePending)
        #expect(!model.hasMore)
        model.showMore()
        #expect(!model.loadMorePending, "nothing follows, so nothing is asked")
    }

    @Test func aSnapshotLeavesFedRowsAlone() {
        take(window(1, "ab"), more: true)
        model.reload(.mailboxList)
        #expect(keys(model.rows) == "ab")
        #expect(model.hasMore)

        take(.elsewhere(revision: 2))
        #expect(model.rows.isEmpty, "drawn from the snapshot again, and there is no core here")
    }

    @Test func onlyAListThePersonOpenedIsShownFromItsTop() {
        take(window(1, "ab"))
        #expect(model.fedTops == 0)

        model.loadMorePending = true
        model.selectFolder(account: "acct-1", folder: "archive")
        #expect(model.awaitsFedList)
        #expect(!model.loadMorePending)
        take(window(2, "xy"))
        #expect(model.fedTops == 1)
        #expect(!model.awaitsFedList)

        take(window(3, "wxy"))
        #expect(model.fedTops == 1, "nobody asked for this one")
        #expect(model.fedWindows == 3)
    }

    @Test func aSearchTakesTheAnswerToAnOpenedList() {
        take(window(1, "ab"))
        model.setMode(.threaded)
        take(.elsewhere(revision: 2))
        take(window(3, "ab"))
        #expect(model.fedTops == 0)
    }

    /// The list control holds the selection and the scroll position by these identities.
    @Test func aWindowNobodyAskedForKeepsTheSelection() {
        take(window(1, "abc"))
        var selection = MailSelection()
        selection.keys = [SelectionKey(row("b"))]
        let before = Set(model.rows.map(\.rowID))
        take(window(2, "xbc"))
        selection.retainListed(model.rows)
        #expect(selection.keys == [SelectionKey(row("b"))])
        #expect(before.intersection(model.rows.map(\.rowID)).count == 2)
    }

    #if os(macOS)
    // A pane sets the icon's badge, and iOS refuses that to a test run without an app around it.
    @Test func thePaneIsTheFeedsOnceItGaveOne() {
        let folders = [AccountFolderRow(accountId: "acct-1", folders: [], managesFolders: false)]
        take(nil, pane: ListFeedPane(
            revision: 4, accounts: [], accountFolders: folders, unifiedExpanded: false, unifiedUnread: 7))
        #expect(model.fedList.seen.pane == 4)
        model.reload(.mailboxList)
        #expect(model.unifiedUnread == 7)
        #expect(!model.unifiedExpanded)
        #expect(model.accountFolders == folders)
    }
    #endif

    @Test(.timeLimit(.minutes(2))) func aStoppedFeedEndsTheLoop() async {
        let feed = ScriptedFeed([window(1, "a"), .changes(base: 1, revision: 2, ops: [])])
        var loop: ListFeedLoop? = ListFeedLoop(feed) { [model] in model.takeFeed($0) }
        await feed.untilItWaits()
        #expect(feed.asked.withLock { $0.map(\.list) } == [nil, 1, 2])
        #expect(loop != nil)
        loop = nil
        await feed.untilItEnded()
        #expect(feed.asked.withLock { $0.count } == 3)
    }
}

/// Answers from a script, and then waits until it is stopped.
private final class ScriptedFeed: ListFeedProtocol {
    let asked = Mutex<[ListFeedSeen]>([])
    private let answers: Mutex<[ListUpdate]>
    private let stopped = AsyncStream.makeStream(of: Void.self)
    private let waits = AsyncStream.makeStream(of: Void.self)
    private let ended = AsyncStream.makeStream(of: Void.self)

    init(_ answers: [ListUpdate]) { self.answers = Mutex(answers) }

    func next(seen: ListFeedSeen) async -> ListFeedUpdate? {
        asked.withLock { $0.append(seen) }
        if let list = answers.withLock({ $0.isEmpty ? nil : $0.removeFirst() }) {
            return ListFeedUpdate(list: list, more: false, pane: nil)
        }
        waits.continuation.finish()
        for await _ in stopped.stream {}
        ended.continuation.finish()
        return nil
    }

    func stop() { stopped.continuation.finish() }

    func untilItWaits() async { for await _ in waits.stream {} }
    func untilItEnded() async { for await _ in ended.stream {} }
}
