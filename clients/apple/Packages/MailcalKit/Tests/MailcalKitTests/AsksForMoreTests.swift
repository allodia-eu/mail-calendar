// When the message list asks the core for its next page.
//
// A list that does not fill its window shows its last row from the start, so appearing is not
// enough: that row has to ask again when the core comes to hold more, or the list stops there.

#if os(macOS)
import AppKit
import SwiftUI
import Testing

@testable import MailcalUI

@Suite @MainActor struct AsksForMoreTests {
    @Test func theLastRowAsksOnceWhenItAppears() async {
        let list = PagedList(rows: ["a", "b"], hasMore: true)
        let window = shown(list)
        defer { window.close() }
        #expect(await list.settledAsks() == ["b"])
    }

    @Test func theLastRowAsksAgainWhenThereComesToBeMoreBehindIt() async {
        let list = PagedList(rows: ["a", "b"], hasMore: false)
        let window = shown(list)
        defer { window.close() }
        _ = await list.settledAsks()
        list.asks = []
        list.hasMore = true
        #expect(await list.settledAsks() == ["b"])
    }

    @Test func aListThatComesToEndAtARowAlreadyShownAsksFromThatRow() async {
        let list = PagedList(rows: ["a", "b", "c"], hasMore: true)
        let window = shown(list)
        defer { window.close() }
        _ = await list.settledAsks()
        list.asks = []
        list.rows = ["a", "b"]
        #expect(await list.settledAsks() == ["b"])
    }

    private func shown(_ list: PagedList) -> NSWindow {
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 200, height: 200), styleMask: [.titled],
            backing: .buffered, defer: false
        )
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: PagedListView(list: list))
        window.layoutIfNeeded()
        return window
    }
}

@MainActor @Observable private final class PagedList {
    var rows: [String]
    var hasMore: Bool
    @ObservationIgnored var asks: [String] = []

    init(rows: [String], hasMore: Bool) {
        self.rows = rows
        self.hasMore = hasMore
    }

    /// The rows that asked, once one has and a while has passed for others.
    func settledAsks() async -> [String] {
        for _ in 0..<100 where asks.isEmpty { try? await Task.sleep(for: .milliseconds(50)) }
        try? await Task.sleep(for: .milliseconds(200))
        return asks
    }
}

private struct PagedListView: View {
    let list: PagedList

    var body: some View {
        let end = ListEnd(lastRow: list.rows.last, hasMore: list.hasMore)
        VStack {
            ForEach(list.rows, id: \.self) { row in
                Text(row).modifier(AsksForMore(row: row, end: end) { list.asks.append(row) })
            }
        }
    }
}
#endif
