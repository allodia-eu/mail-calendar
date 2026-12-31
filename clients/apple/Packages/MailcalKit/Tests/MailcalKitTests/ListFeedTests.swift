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

private func name(_ account: String? = nil, _ folder: String? = nil, mode: ViewMode = .flat) -> ListName {
    ListName(selectedAccount: account, selected: folder, showingOutbox: false, mode: mode)
}

private func update(
    _ list: ListUpdate?, of name: ListName = name(), more: Bool = false, empty: EmptyReason? = nil,
    pane: ListFeedPane? = nil
) -> ListFeedUpdate {
    ListFeedUpdate(list: list, name: name, more: more, emptyReason: empty, pane: pane)
}

@Suite struct FedListTests {
    private func holding(_ keys: String) -> FedList {
        var list = FedList()
        _ = list.take(update(window(1, keys)))
        return list
    }

    @Test func aWindowTakesThePlaceOfEveryRow() {
        var list = holding("abc")
        #expect(list.take(update(window(2, "xy"))) == .window)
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
        #expect(list.take(update(.changes(base: 1, revision: 2, ops: ops))) == .changed)
        #expect(keys(list.rows) == expected)
        #expect(list.seen.list == 2)
    }

    @Test func aReplacedRowKeepsItsPlaceAndItsIdentity() {
        var list = holding("abc")
        _ = list.take(update(.changes(base: 1, revision: 2, ops: [.replace(at: 1, row: row("b", unread: true))])))
        #expect(list.rows?.map(\.rowID) == holding("abc").rows?.map(\.rowID))
        #expect(list.rows?[1] == row("b", unread: true))
    }

    @Test func changesToOtherRowsAreNotMadeAndEverythingIsAskedFor() {
        var list = holding("abc")
        let other = update(.changes(base: 7, revision: 8, ops: [.remove(at: 0)]), of: name("acct-1", "archive"))
        #expect(list.take(other) == .refused)
        #expect(list.name == name(), "the rows held are still the other list's")
        #expect(keys(list.rows) == "abc")
        #expect(list.seen.list == nil)
        #expect(list.take(update(window(9, "bc"))) == .window)
        #expect(list.seen.list == 9)
    }

    @Test func noChangesStillMakeARevision() {
        var list = holding("abc")
        #expect(list.take(update(.changes(base: 1, revision: 2, ops: []))) == .changed)
        #expect(keys(list.rows) == "abc")
        #expect(list.seen.list == 2)
        #expect(list.take(update(nil)) == .kept)
        #expect(list.seen.list == 2)
    }

    @Test func aListThatIsNotFedDropsTheRowsUntilTheNextWindow() {
        var list = holding("abc")
        #expect(list.take(update(.elsewhere(revision: 2))) == .elsewhere)
        #expect(list.rows == nil)
        #expect(list.seen.list == 2)
        #expect(list.take(update(window(3, "abc"))) == .window)
        #expect(keys(list.rows) == "abc")
    }
}

@MainActor @Suite struct ListFeedModelTests {
    private let model = MailboxModel()

    init() { model.listFeed = ListFeedLoop(ScriptedFeed([])) { _ in nil } }

    @discardableResult
    private func take(
        _ list: ListUpdate?, of name: ListName = name(), more: Bool = false, empty: EmptyReason? = nil,
        pane: ListFeedPane? = nil
    ) -> ListFeedSeen {
        model.takeFeed(update(list, of: name, more: more, empty: empty, pane: pane))
    }

    /// The snapshot says which list is on screen.
    private func snapshotNames(_ name: ListName) {
        model.selectedAccount = name.selectedAccount
        model.selected = name.selected
        model.mode = name.mode
        model.drawList(from: nil)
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
        let archive = name("acct-1", "archive")
        snapshotNames(archive)
        #expect(model.fedTops == 1, "its first rows are the snapshot's")
        model.drawList(from: nil)
        #expect(model.fedTops == 1)
        #expect(model.awaitsFedList, "a snapshot is no answer")
        take(window(2, "xy"), of: archive)
        #expect(model.fedTops == 2)
        #expect(!model.awaitsFedList)

        take(window(3, "wxy"), of: archive)
        #expect(model.fedTops == 2, "nobody asked for this one")
        #expect(model.fedWindows == 3)
    }

    @Test func aWindowOfAnotherListIsNoAnswerToTheOneOpened() {
        take(window(1, "ab"))
        model.selectFolder(account: "acct-1", folder: "archive")
        take(window(2, "abc"))
        #expect(model.fedTops == 0)
        #expect(model.awaitsFedList)

        let archive = name("acct-1", "archive")
        snapshotNames(archive)
        take(window(3, "xy"), of: archive)
        #expect(keys(model.rows) == "xy")
        #expect(model.fedTops == 2)
        #expect(!model.awaitsFedList)
    }

    /// The feed can be ahead of the snapshot.
    @Test func aListThatIsNotOnScreenYetIsHeldAndShownOnceItIs() {
        take(window(1, "ab"), more: true)
        model.selectFolder(account: "acct-1", folder: "archive")
        let archive = name("acct-1", "archive")
        #expect(take(window(2, "xy"), of: archive).list == 2, "taken in all the same")
        #expect(keys(model.rows) == "ab")
        #expect(model.hasMore)
        #expect(model.fedTops == 0)
        #expect(model.awaitsFedList)
        #expect(take(.changes(base: 2, revision: 3, ops: [.remove(at: 0)]), of: archive).list == 3)
        #expect(keys(model.rows) == "ab")

        snapshotNames(archive)
        #expect(keys(model.rows) == "y")
        #expect(!model.hasMore)
        #expect(model.fedTops == 1)
        #expect(!model.awaitsFedList)
    }

    /// The feed can be behind the snapshot.
    @Test func fedRowsAreNotShownUnderTheNameOfAnotherList() {
        take(window(1, "ab"))
        snapshotNames(name("acct-1", "archive"))
        #expect(model.rows.isEmpty, "drawn from the snapshot, and there is no core here")
        take(.changes(base: 1, revision: 2, ops: [.insert(at: 0, row: row("c"))]))
        #expect(model.rows.isEmpty)

        snapshotNames(name())
        #expect(keys(model.rows) == "cab")
    }

    @Test func aListGroupedAnotherWayIsAnotherList() {
        take(window(1, "ab"))
        model.setMode(.threaded)
        take(window(2, "abc"))
        #expect(model.fedTops == 0)
        snapshotNames(name(mode: .threaded))
        take(window(3, "a"), of: name(mode: .threaded))
        #expect(model.fedTops == 2)
    }

    @Test func aFedListSaysItselfWhyItIsEmpty() {
        model.emptyReason = .noMail
        take(window(1, ""))
        #expect(model.emptyReason == nil, "its folder was not looked at yet")
        take(.changes(base: 1, revision: 2, ops: []), empty: .noMail)
        #expect(model.emptyReason == .noMail)
        model.reload(.mailboxList)
        #expect(model.emptyReason == .noMail, "the snapshot has none to give")
        take(.changes(base: 2, revision: 3, ops: [.insert(at: 0, row: row("a"))]))
        #expect(model.emptyReason == nil)
    }

    @Test func aSearchTakesTheAnswerToAnOpenedList() {
        take(window(1, "ab"))
        model.setMode(.threaded)
        take(.elsewhere(revision: 2), of: name(mode: .threaded))
        #expect(!model.awaitsFedList)
        snapshotNames(name(mode: .threaded))
        take(window(3, "ab"), of: name(mode: .threaded))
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
            return update(list)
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
