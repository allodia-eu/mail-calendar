// The phone's scheduling assistant (docs/scheduling-assistant.md, rule 15): one "Find a time" row in
// the event editor's form, with the verdict under it, and the sheet it opens, holding the strip (the
// event's day around the chosen time, one line per person), the legend and the suggestions. A
// suggestion chosen sets the editor's time and closes the sheet.

import MailcalBindings
import SwiftUI

/// The row under the invitees: what a press does, the verdict under it, and a chevron.
struct SchedulingFindTimeButton: View {
    let snapshot: SchedulingSnapshot?
    let open: () -> Void

    var body: some View {
        let verdict = schedulingVerdict(snapshot)
        Button(action: open) {
            HStack(spacing: 8) {
                Label {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(L10n.scheduling_find_time()).foregroundStyle(Color.accentColor)
                        // `Color.secondary`, not the button's own tint at a lower strength.
                        Text(verdict).font(.footnote).foregroundStyle(Color.secondary)
                    }
                } icon: {
                    Image(systemName: "calendar.badge.clock").foregroundStyle(Color.accentColor)
                }
                Spacer(minLength: 8)
                Image(systemName: "chevron.right")
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(.tertiary)
            }
            .contentShape(Rectangle())
        }
        .accessibilityLabel("\(L10n.scheduling_find_time()), \(verdict)")
        .accessibilityIdentifier("scheduling-find-time")
    }
}

/// What the row says under its label: still asking while any row loads, else the verdict (rule 11).
func schedulingVerdict(_ snapshot: SchedulingSnapshot?) -> String {
    let loading = snapshot.map { snapshot in
        snapshot.rows.contains { if case .loading = $0.state { true } else { false } }
    }
    if loading ?? true { return L10n.scheduling_loading() }
    return schedulingSummary(snapshot?.everyoneFree).text
}

/// The sheet: the strip, the summary, the suggestions and the legend.
struct SchedulingSheet: View {
    let model: MailboxModel
    let fields: SchedulingFields
    let apply: (SchedulingEdit) -> Void
    let done: () -> Void

    private let geometry = SchedulingGeometry(hourWidth: 56)
    private let lineHeight: CGFloat = 48
    /// How far the strip's timeline is scrolled sideways, which its ruler follows.
    @State private var scrolled: CGFloat = 0
    @State private var width: CGFloat = 0

    var body: some View {
        NavigationStack {
            ScrollView(.vertical) {
                if let snapshot = model.scheduling.snapshot, !snapshot.rows.isEmpty {
                    content(snapshot)
                } else {
                    ProgressView().frame(maxWidth: .infinity).padding()
                }
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
            .navigationTitle(L10n.scheduling_find_time())
            #if os(iOS)
                .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button(L10n.action_done(), action: done) }
            }
        }
        .onAppear { showDay() }
        .onChange(of: fields.firstDay) { showDay() }
    }

    private func content(_ snapshot: SchedulingSnapshot) -> some View {
        let lines = schedulingLines(snapshot.rows, adds: false)
        return VStack(alignment: .leading, spacing: 16) {
            SchedulingSummaryLine(everyoneFree: snapshot.everyoneFree)
            HStack(alignment: .top, spacing: 0) {
                // The names take a third of the width or more before the timeline has any (rule 16).
                VStack(spacing: 0) {
                    ForEach(lines, id: \.self) { line in
                        if case .person(let index) = line {
                            SchedulingSheetName(row: snapshot.rows[index]).frame(height: lineHeight)
                        }
                    }
                }
                .padding(.top, SchedulingTimelineHeader.height)
                .padding(.trailing, 8)
                .frame(width: max(width * 0.38, 120), alignment: .leading)
                VStack(spacing: 0) {
                    SchedulingTimelineHeader(
                        days: snapshot.days, geometry: geometry, use24Hour: model.use24Hour, offset: scrolled)
                    SchedulingTimeline(
                        snapshot: snapshot, lines: lines, geometry: geometry, lineHeight: lineHeight,
                        use24Hour: model.use24Hour, move: nil, offset: $scrolled
                    )
                    .frame(height: lineHeight * CGFloat(lines.count))
                }
                .backgroundStyle(.background)
            }
            SchedulingSuggestions(snapshot: snapshot, use24Hour: model.use24Hour, wrap: true) { edit in
                apply(edit)
                done()
            }
            SchedulingLegend()
        }
        .padding()
    }

    private func showDay() {
        model.sendScheduling(.showDays(first: fields.firstDay, count: 1))
    }
}

/// A person beside the strip: the avatar, the name whole on its own line, and the reason or the
/// address under it.
private struct SchedulingSheetName: View {
    let row: SchedulingRow

    var body: some View {
        HStack(spacing: 8) {
            SchedulingRowMark(row: row, diameter: 28)
            VStack(alignment: .leading, spacing: 1) {
                Text(row.shown).font(.subheadline).lineLimit(1)
                if let second = row.secondLine {
                    Text(second).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
        .accessibilityLabel([row.shown, row.group.title, row.note].compactMap(\.self).joined(separator: ", "))
        .accessibilityIdentifier("scheduling-row-\(row.address)")
    }
}
