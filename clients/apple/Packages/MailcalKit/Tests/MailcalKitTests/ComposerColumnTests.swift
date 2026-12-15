// The desktop composer's column (docs/composer-layout.md, rule 2): its end is where the scroll view
// can actually reach, so the message takes over the gesture there.

#if os(macOS)
import SwiftUI
import Testing

@testable import MailcalUI

@Suite struct ComposerColumnTests {
    /// A composer window's column as macOS reports it: the title bar insets it by 32 pt, and the
    /// 460 pt container already leaves that inset out.
    private func windowColumn(scrolledTo raw: CGFloat) -> ScrollWindow {
        ScrollWindow(ScrollGeometry(
            contentOffset: CGPoint(x: 0, y: raw),
            contentSize: CGSize(width: 900, height: 633.5),
            contentInsets: EdgeInsets(top: 32, leading: 0, bottom: 0, trailing: 0),
            containerSize: CGSize(width: 900, height: 460)
        ))
    }

    @Test func theColumnStartsAtNoOffsetUnderTheTitleBar() {
        #expect(windowColumn(scrolledTo: -32).offset == 0)
    }

    @Test func theVisiblePartIsTheContainerWithoutTakingTheInsetOffAgain() {
        #expect(windowColumn(scrolledTo: -32).height == 460)
    }

    @Test func theColumnsEndIsTheFurthestItScrolls() {
        // The furthest NSScrollView goes: the content less the clip view, which is the container
        // and the inset together.
        let furthest = windowColumn(scrolledTo: 633.5 - (460 + 32))
        #expect(furthest.offset == furthest.content - furthest.height)
    }
}
#endif
