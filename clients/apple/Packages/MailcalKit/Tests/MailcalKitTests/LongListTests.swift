// What a long mail list costs when it changes.
//
// The Mac's list reaches a row at once only while every row is one view (docs/client-traps.md).
// Otherwise it walks the rows before it, for each row, so a list twice as long takes four times as
// long to grow. Counted rather than timed: each step of that walk reads a row's identity. The
// list on iPhone and iPad does not walk, so there this could not fail.

#if os(macOS)
import AppKit
import MailcalBindings
import SwiftUI
import Testing

@testable import MailcalUI

@Suite @MainActor struct LongListTests {
    @Test func aListThatGrowsReadsEachRowAFewTimes() async {
        let rows = LongList(count: 400)
        let shell = ContentView(session: AppSession())
        let window = shown(LongListView(list: rows, shell: shell))
        defer { window.close() }
        await rows.settle()
        #expect(rows.reads.count > 0, "the list has drawn")

        rows.reads.count = 0
        rows.count += 1
        await rows.settle()
        let reads = rows.reads.count
        #expect(reads >= rows.count, "the list took the new row")
        #expect(reads < rows.count * 20, "\(reads) reads of \(rows.count) rows")
    }

    /// The table reads what a row drags off the row itself: put a level deeper it is lost, and no
    /// row can be dragged onto a folder.
    @Test func aMessageAndAConversationCanBeDragged() async throws {
        let rows = LongList(count: 2)
        let window = shown(LongListView(list: rows, shell: ContentView(session: AppSession())))
        defer { window.close() }
        await rows.settle()
        let table = try #require(window.contentView.flatMap(outline))
        for (index, key) in [SelectionKey(flat(0)), SelectionKey(conversation(1))].enumerated() {
            let item = try #require(table.item(atRow: index))
            let dragged = try #require(table.dataSource?.outlineView?(table, pasteboardWriterForItem: item))
            let board = NSPasteboard.withUniqueName()
            defer { board.releaseGlobally() }
            board.writeObjects([dragged])
            let token = try #require(board.string(forType: .string))
            #expect(PaneDragPayload(token: token) == .messages(rows: [DraggedRow(key)]))
        }
    }

    private func outline(in view: NSView) -> NSOutlineView? {
        (view as? NSOutlineView) ?? view.subviews.lazy.compactMap(outline).first
    }

    private func shown(_ view: some View) -> NSWindow {
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 400, height: 300), styleMask: [.titled],
            backing: .buffered, defer: false
        )
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: view)
        window.layoutIfNeeded()
        return window
    }
}

@MainActor private final class Reads {
    var count = 0
}

@MainActor @Observable private final class LongList {
    var count: Int
    @ObservationIgnored let reads = Reads()

    init(count: Int) { self.count = count }

    /// Every other row a conversation, so both kinds stand in the list.
    var rows: [CountedRow] {
        (0..<count).map { CountedRow(entry: .row($0.isMultiple(of: 2) ? flat($0) : conversation($0)), reads: reads) }
    }

    func settle() async {
        for _ in 0..<10 { try? await Task.sleep(for: .milliseconds(50)) }
    }
}

private struct CountedRow: @MainActor Identifiable {
    let entry: MessageListEntry
    let reads: Reads

    @MainActor var id: String {
        reads.count += 1
        return entry.id
    }
}

private struct LongListView: View {
    let list: LongList
    let shell: ContentView

    var body: some View {
        List {
            ForEach(list.rows) { shell.entryView($0.entry) }
        }
    }
}

private let avatar = Avatar(
    initials: "S",
    light: Swatch(background: "#4C6EF5", text: "#FFFFFF", border: "#3B5BDB"),
    dark: Swatch(background: "#4C6EF5", text: "#FFFFFF", border: "#3B5BDB"),
    imagePath: nil
)

private func flat(_ index: Int) -> SnapshotRow {
    .flat(row: FlatRow(
        account: "acct-1", key: "m\(index)", subject: "Subject", from: "sender", avatar: avatar,
        date: "2026-10-30T09:00:00Z", unread: false, flagged: false, hasAttachment: false,
        importance: .normal, preview: ""
    ))
}

private func conversation(_ index: Int) -> SnapshotRow {
    .thread(row: ThreadRow(
        account: "acct-1", threadId: "t\(index)", latestKey: "m\(index)", subject: "Conversation",
        latestFrom: "sender", avatar: avatar, latestDate: "2026-10-30T09:00:00Z", messageCount: 2,
        unreadCount: 0, hasAttachment: false, importance: .normal, preview: "", messages: []
    ))
}
#endif
