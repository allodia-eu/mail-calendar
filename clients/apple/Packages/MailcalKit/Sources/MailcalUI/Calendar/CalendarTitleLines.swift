// A drawn block's title, broken into the lines the block has room for, and the time beneath it
// (docs/calendar.md §4).
//
// The canvas draws each line itself because a resolved text wraps without a line limit: it can
// neither end a cut title in an ellipsis nor be told where to stop. So the lines are chosen here,
// by word where the words fit, mid-word where one does not, with no hyphen added.

import SwiftUI
#if canImport(UIKit)
    import UIKit
#else
    import AppKit
#endif

/// `title` in at most `maxLines` lines no wider than `width`, as `measure` sizes a run of text.
///
/// Words move whole to the next line; a word wider than a line breaks at the last letter that
/// fits. Text left over after the last line ends that line in "…".
func titleLines(
    _ title: String, width: CGFloat, maxLines: Int, measure: (String) -> CGFloat
) -> [String] {
    guard maxLines > 0, width > 0 else { return [] }
    var words = title.split(whereSeparator: \.isWhitespace).map(String.init)
    var lines: [String] = []
    while !words.isEmpty {
        if lines.count == maxLines - 1 {
            let rest = words.joined(separator: " ")
            lines.append(measure(rest) <= width ? rest : ellipsised(rest, width: width, measure: measure))
            break
        }
        var line = words.removeFirst()
        if measure(line) > width {
            let cut = fittingPrefix(of: line, width: width, measure: measure)
            words.insert(String(line.dropFirst(cut.count)), at: 0)
            line = cut
        } else {
            while let next = words.first, measure(line + " " + next) <= width {
                line += " " + words.removeFirst()
            }
        }
        lines.append(line)
    }
    return lines
}

/// The longest start of `text` that fits `width`, at least one letter so a line always advances.
private func fittingPrefix(of text: String, width: CGFloat, measure: (String) -> CGFloat) -> String {
    let letters = Array(text)
    var low = 1
    var high = letters.count
    while low < high {
        let mid = (low + high + 1) / 2
        if measure(String(letters[..<mid])) <= width { low = mid } else { high = mid - 1 }
    }
    return String(letters[..<low])
}

/// `text` cut to the longest start that fits `width` with "…" after it.
private func ellipsised(_ text: String, width: CGFloat, measure: (String) -> CGFloat) -> String {
    let letters = Array(text)
    var low = 0
    var high = letters.count
    let shown = { (count: Int) in
        String(letters[..<count]).trimmingCharacters(in: .whitespaces) + "…"
    }
    while low < high {
        let mid = (low + high + 1) / 2
        if measure(shown(mid)) <= width { low = mid } else { high = mid - 1 }
    }
    return shown(low)
}

/// The time line a block draws beneath its title (§4).
enum BlockTimeLine: Equatable {
    /// `09:00–12:00`, where the column holds it.
    case range
    /// The start alone, where the range does not fit.
    case start
    /// Nothing, where not even the start fits: a time cut at the edge (`10:0`) reads as a wrong
    /// time, so the title takes the line instead.
    case hidden
}

func blockTimeLine(rangeWidth: CGFloat, startWidth: CGFloat, width: CGFloat) -> BlockTimeLine {
    if rangeWidth <= width { return .range }
    return startWidth <= width ? .start : .hidden
}

/// How wide a run of a title is, set semibold at `size`, as the grid draws a title.
func titleWidth(_ text: String, size: CGFloat) -> CGFloat {
    #if canImport(UIKit)
        let font = UIFont.systemFont(ofSize: size, weight: .semibold)
    #else
        let font = NSFont.systemFont(ofSize: size, weight: .semibold)
    #endif
    return ceil(text.size(withAttributes: [.font: font]).width)
}
