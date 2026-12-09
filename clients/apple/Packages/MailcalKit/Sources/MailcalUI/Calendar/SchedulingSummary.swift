// What the scheduling assistant says under its timeline, on the full view and the phone's strip
// alike: whether everyone is free at the chosen time (rule 11), the times that suit (rule 12), each
// of which sets the editor's start and end, and the legend naming every kind drawn (rule 5).

import MailcalBindings
import SwiftUI

/// The summary line.
struct SchedulingSummaryLine: View {
    let everyoneFree: Bool?

    var body: some View {
        let summary = schedulingSummary(everyoneFree)
        Label {
            Text(summary.text)
        } icon: {
            Image(systemName: summary.symbol).foregroundStyle(summary.tint)
        }
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("scheduling-summary")
    }
}

/// The suggested times, each a button that moves the meeting there. `wrap` lays them out down the
/// strip of a phone; otherwise they run across.
struct SchedulingSuggestions: View {
    let snapshot: SchedulingSnapshot
    let use24Hour: Bool
    var wrap = false
    let apply: (SchedulingEdit) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(L10n.scheduling_suggestions_title())
                .font(.subheadline.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
            if snapshot.suggestions.isEmpty {
                if answeredSomebody {
                    Text(L10n.scheduling_suggestions_none())
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
            } else if wrap {
                ForEach(snapshot.suggestions, id: \.start) { suggestion in button(suggestion) }
            } else {
                ScrollView(.horizontal) {
                    HStack(spacing: 8) {
                        ForEach(snapshot.suggestions, id: \.start) { suggestion in button(suggestion) }
                    }
                }
                .scrollIndicators(.hidden)
            }
        }
    }

    /// "No time found" is said only once there was something to find it in: not while everybody is
    /// still being asked, and not for an all-day event.
    private var answeredSomebody: Bool {
        snapshot.rows.contains { row in
            if case .answered = row.state { return row.group != .organiser }
            return false
        }
    }

    private func button(_ suggestion: SchedulingSuggestion) -> some View {
        let notes = schedulingSuggestionNotes(suggestion)
        return Button {
            apply(
                .times(
                    start: EventEditorState.parseWall(suggestion.start),
                    end: EventEditorState.parseWall(suggestion.end)
                )
            )
        } label: {
            VStack(alignment: .leading, spacing: 2) {
                Text(schedulingSuggestionTime(suggestion, use24Hour: use24Hour))
                ForEach(notes, id: \.self) { note in
                    Text(note).font(.caption).foregroundStyle(.secondary)
                }
            }
            .frame(maxWidth: wrap ? .infinity : nil, alignment: .leading)
        }
        .buttonStyle(.bordered)
        .accessibilityIdentifier("scheduling-suggestion")
    }
}

/// Every kind a block can be, with its swatch.
struct SchedulingLegend: View {
    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 14) { items }
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 140), alignment: .leading)], spacing: 6) {
                items
            }
        }
        .font(.caption)
    }

    private var items: some View {
        ForEach(SchedulingBlockKind.legend, id: \.self) { kind in
            HStack(spacing: 5) {
                SchedulingSwatch(kind: kind).frame(width: 18, height: 12)
                Text(kind.name)
            }
            .accessibilityElement(children: .combine)
        }
    }
}

/// One kind's look, drawn as a block is.
private struct SchedulingSwatch: View {
    let kind: SchedulingBlockKind

    var body: some View {
        Canvas { context, size in
            let rect = CGRect(origin: .zero, size: size)
            context.fill(Path(roundedRect: rect, cornerRadius: 3), with: .color(kind.fill))
            if let hatch = kind.hatch {
                var hatched = context
                hatched.clip(to: Path(roundedRect: rect, cornerRadius: 3))
                hatched.stroke(holdHatchPath(size: size), with: .color(hatch), lineWidth: 1)
            }
        }
        .accessibilityHidden(true)
    }
}
