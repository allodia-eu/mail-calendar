// A time of the draft (docs/event-editor.md §2): the core's list to pick from, and a field that
// takes any time typed. A typed time goes to the core as minutes, as a picked one does;
// what the field shows afterwards is the core's answer.

import Foundation
import MailcalBindings

/// The minutes from midnight a typed time names, or `nil` when it names none. Takes "11:15",
/// "11.15", "11h15", "1115", "930" and "9", and in either clock "9:30 pm", "9pm" and "12 am".
/// Anything after a "(" is ignored, so an end's list entry ("11:30 (1 h 30 min)") reads as its time.
func typedClockTime(_ text: String) -> Int? {
    var rest = text.split(separator: "(", maxSplits: 1, omittingEmptySubsequences: false)
        .first.map(String.init)?.lowercased().trimmingCharacters(in: .whitespaces) ?? ""
    var meridiem: Bool?
    for (suffix, afternoon) in [("p.m.", true), ("a.m.", false), ("pm", true), ("am", false), ("p", true), ("a", false)]
    where rest.hasSuffix(suffix) {
        meridiem = afternoon
        rest = String(rest.dropLast(suffix.count)).trimmingCharacters(in: .whitespaces)
        break
    }
    let parts = rest.split(omittingEmptySubsequences: false) { ":.h".contains($0) }
    guard parts.allSatisfy({ $0.allSatisfy(\.isASCII) && $0.allSatisfy(\.isNumber) }) else { return nil }
    var hour: Int
    var minute = 0
    switch parts.count {
    case 1:
        let digits = String(parts[0])
        guard (1...4).contains(digits.count), let value = Int(digits) else { return nil }
        (hour, minute) = digits.count <= 2 ? (value, 0) : (value / 100, value % 100)
    case 2:
        guard (1...2).contains(parts[0].count), (1...2).contains(parts[1].count),
              let h = Int(parts[0]), let m = Int(parts[1]) else { return nil }
        (hour, minute) = (h, m)
    default:
        return nil
    }
    guard minute < 60 else { return nil }
    if let afternoon = meridiem {
        guard (1...12).contains(hour) else { return nil }
        hour = hour % 12 + (afternoon ? 12 : 0)
    }
    guard hour < 24 else { return nil }
    return hour * 60 + minute
}

/// How long an event lasts, as an end's entry says it: "30 min", "1 h", "2 h 30 min".
func eventDuration(_ minutes: UInt32) -> String {
    let (hours, rest) = (Int(minutes / 60), Int(minutes % 60))
    switch (hours, rest) {
    case (0, _): return L10n.event_duration_minutes(count: rest)
    case (_, 0): return L10n.event_duration_hours(count: hours)
    default: return L10n.event_duration_hours_minutes(hours: String(hours), minutes: String(rest))
    }
}

#if os(macOS)
import AppKit
import SwiftUI

/// A time as Outlook draws one: a narrow field holding the time alone, which takes any time typed
/// (committed by Return or by leaving it), and a chevron opening the core's list, entries as wide
/// as they need ("11:30 (1 h 30 min)"). Text that names no time puts back what was shown.
struct EventTimeField: View {
    let shown: String
    let items: [String]
    let label: String
    /// The field's accessibility identifier; the list's is the same with "-list" after it.
    let id: String
    let picked: (Int) -> Void
    let typed: (Int) -> Void

    @State private var text = ""
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: 2) {
            TextField(label, text: $text)
                .labelsHidden()
                .textFieldStyle(.plain)
                .focused($focused)
                .onSubmit(commit)
                .frame(width: fieldWidth)
                .accessibilityIdentifier(id)
            Menu {
                ForEach(Array(items.enumerated()), id: \.offset) { index, item in
                    Button(item) { picked(index) }
                }
            } label: {
                Image(systemName: "chevron.down")
            }
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize()
            .accessibilityLabel(label)
            .accessibilityIdentifier("\(id)-list")
        }
        .padding(.horizontal, 7)
        .padding(.vertical, 3)
        .background(RoundedRectangle(cornerRadius: 6).fill(Color(nsColor: .textBackgroundColor)))
        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Color(nsColor: .separatorColor)))
        .onAppear { text = shown }
        .onChange(of: shown) { _, value in text = value }
        .onChange(of: focused) { _, now in if !now { commit() } }
    }

    /// Wide enough for the longest time in the list, so the field never jumps as the time changes.
    private var fieldWidth: CGFloat {
        let font = NSFont.systemFont(ofSize: NSFont.systemFontSize)
        let times = [shown] + items.map { $0.components(separatedBy: " (").first ?? $0 }
        let widest = times.map { ($0 as NSString).size(withAttributes: [.font: font]).width }.max() ?? 0
        return ceil(widest) + 4
    }

    private func commit() {
        if text != shown, let minutes = typedClockTime(text) { typed(minutes) }
        // The core's answer arrives through `shown`; until then the field shows what it did.
        text = shown
    }
}
#endif
