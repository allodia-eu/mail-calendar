// A time of the draft (docs/event-editor.md §2): the core's list to pick from, and a field that
// takes any time typed, which the core reads (`eventTimeParse`) and is sent as minutes, as a picked
// one is. What the field shows afterwards is the core's answer.

import Foundation
import MailcalBindings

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
/// as they need ("11:30 (1 h 30 min)"). Text the core reads as no time is marked on Return and put
/// back when the field is left.
struct EventTimeField: View {
    let shown: String
    let items: [String]
    let label: String
    /// The field's accessibility identifier; the list's is the same with "-list" after it.
    let id: String
    let picked: (Int) -> Void
    let typed: (UInt32) -> Void

    @State private var text = ""
    @State private var unreadable = false
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: 2) {
            TextField(label, text: $text)
                .labelsHidden()
                .textFieldStyle(.plain)
                .focused($focused)
                .onSubmit { commit(leaving: false) }
                .frame(width: fieldWidth)
                .accessibilityIdentifier(id)
            Menu {
                ForEach(Array(items.enumerated()), id: \.offset) { index, item in
                    Button(item) { picked(index) }
                }
            } label: {
                Image(systemName: "chevron.down")
            }
            .menuStyle(.button)
            .buttonStyle(.borderless)
            .menuIndicator(.hidden)
            .fixedSize()
            .accessibilityLabel(L10n.event_time_choices(field: label))
            .accessibilityIdentifier("\(id)-list")
        }
        .padding(.horizontal, 7)
        .padding(.vertical, 3)
        .background(RoundedRectangle(cornerRadius: 6).fill(Color(nsColor: .textBackgroundColor)))
        .overlay(
            RoundedRectangle(cornerRadius: 6)
                .strokeBorder(unreadable ? Color.red : Color(nsColor: .separatorColor))
        )
        .onAppear { text = shown }
        .onChange(of: shown) { _, value in text = value }
        .onChange(of: text) { _, value in if value != shown { unreadable = false } }
        .onChange(of: focused) { _, now in if !now { commit(leaving: true) } }
    }

    /// Wide enough for the longest time in the list, so the field never jumps as the time changes.
    private var fieldWidth: CGFloat {
        let font = NSFont.systemFont(ofSize: NSFont.systemFontSize)
        let times = [shown] + items.map { $0.components(separatedBy: " (").first ?? $0 }
        let widest = times.map { ($0 as NSString).size(withAttributes: [.font: font]).width }.max() ?? 0
        return ceil(widest) + 4
    }

    private func commit(leaving: Bool) {
        guard text != shown else {
            unreadable = false
            return
        }
        if let minutes = eventTimeParse(text: text) {
            typed(minutes)
            // The core's answer arrives through `shown`; until then the field shows what it did.
            text = shown
        } else if leaving {
            text = shown
            unreadable = false
        } else {
            unreadable = true
        }
    }
}
#endif
