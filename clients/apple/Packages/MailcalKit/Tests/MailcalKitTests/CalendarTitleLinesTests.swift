// How a drawn block breaks its title (docs/calendar.md §4): by word where the words fit, mid-word
// where one does not, never cut at the block's edge, and an ellipsis where the lines run out; and
// which time it draws beneath, if any.

import CoreGraphics
import Testing

@testable import MailcalUI

/// One unit a letter, so a width is a count of letters.
private func lines(_ title: String, width: CGFloat, max: Int) -> [String] {
    titleLines(title, width: width, maxLines: max) { CGFloat($0.count) }
}

@Suite struct CalendarTitleLinesTests {

    @Test func wordsWrapWhole() {
        #expect(lines("Team sync notes", width: 10, max: 3) == ["Team sync", "notes"])
    }

    @Test func aWordWiderThanTheBlockBreaksAtTheLastLetterThatFits() {
        // Not "Intervie", cut at the edge with the rest lost; and no hyphen.
        #expect(lines("Interview", width: 6, max: 2) == ["Interv", "iew"])
    }

    @Test func aWideWordAfterOthersStartsItsOwnLine() {
        #expect(lines("Q3 Interviewing", width: 8, max: 3) == ["Q3", "Intervie", "wing"])
    }

    @Test func aTitleLongerThanItsLinesEndsInAnEllipsis() {
        #expect(lines("Partner review meeting", width: 8, max: 1) == ["Partner…"])
        #expect(lines("Partner review meeting", width: 14, max: 2) == ["Partner review", "meeting"])
        #expect(lines("Partner review meeting today", width: 12, max: 2) == ["Partner", "review meet…"])
    }

    @Test func aTitleThatFitsHasNoEllipsis() {
        #expect(lines("Lunch", width: 10, max: 1) == ["Lunch"])
    }

    @Test func noRoomDrawsNothing() {
        #expect(lines("Lunch", width: 0, max: 2).isEmpty)
        #expect(lines("Lunch", width: 10, max: 0).isEmpty)
    }

    @Test func theMeasureIsTheGridsFont() {
        #expect(titleWidth("hackathon", size: 11) > titleWidth("soverin", size: 11))
        #expect(titleWidth("", size: 11) == 0)
    }

    @Test func theTimeIsTheRangeWhereItFitsTheStartWhereThatFitsAndElseNothing() {
        // A start cut at the edge ("10:0") reads as a wrong time, so it is left out.
        #expect(blockTimeLine(rangeWidth: 60, startWidth: 30, width: 60) == .range)
        #expect(blockTimeLine(rangeWidth: 61, startWidth: 30, width: 60) == .start)
        #expect(blockTimeLine(rangeWidth: 61, startWidth: 30, width: 30) == .start)
        #expect(blockTimeLine(rangeWidth: 61, startWidth: 31, width: 30) == .hidden)
    }
}
