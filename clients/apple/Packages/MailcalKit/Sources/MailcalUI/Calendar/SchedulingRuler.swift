// The scheduling assistant's ruler: each day's heading and its hours, drawn apart from the lines
// beneath so it stays in view while they scroll up and down, and moved sideways with them.

import MailcalBindings
import SwiftUI

struct SchedulingTimelineHeader: View {
    let days: [GridDay]
    let geometry: SchedulingGeometry
    let use24Hour: Bool
    /// How far the lines beneath are scrolled sideways.
    let offset: CGFloat

    static let height: CGFloat = 40

    /// The header's own width, the stretch of the ruler in view.
    @State private var visible: CGFloat = 0

    /// The day at the leading edge, whose heading stays in view once its midnight has passed.
    private var leadingDay: Int {
        min(max(Int(offset / geometry.dayWidth), 0), max(days.count - 1, 0))
    }

    var body: some View {
        // An overlay takes no width of its own: the ruler is as wide as every day, and the header
        // only as wide as it is given.
        Color.clear
            .frame(height: Self.height)
            .overlay(alignment: .topLeading) {
                SchedulingRuler(
                    days: days, geometry: geometry, use24Hour: use24Hour,
                    shown: offset...(offset + max(visible, 0)))
                    .frame(width: geometry.dayWidth * CGFloat(max(days.count, 1)), height: Self.height)
                    .offset(x: -offset)
            }
            .clipped()
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { visible = $0 }
            .overlay(alignment: .topLeading) {
                if days.indices.contains(leadingDay) {
                    Text(schedulingDayHeading(days[leadingDay]))
                        .font(.caption.weight(.semibold))
                        .padding(.horizontal, 4)
                        .frame(height: 20)
                        .background(.background)
                        .accessibilityHidden(true)
                }
            }
    }
}

/// The ruler over the timeline: each day's heading, and its hours beneath.
private struct SchedulingRuler: View {
    let days: [GridDay]
    let geometry: SchedulingGeometry
    let use24Hour: Bool
    /// The stretch in view: an hour label that would be cut at either edge is left out.
    let shown: ClosedRange<CGFloat>

    var body: some View {
        Canvas { context, _ in
            for (index, day) in days.enumerated() {
                let left = geometry.x(index * schedulingDayMinutes)
                let heading = context.resolve(Text(schedulingDayHeading(day)).font(.caption.weight(.semibold)))
                if left + 4 + heading.measure(in: CGSize(width: CGFloat.infinity, height: .infinity)).width <= shown.upperBound {
                    context.draw(heading, at: CGPoint(x: left + 4, y: 10), anchor: .leading)
                }
                for hour in 1..<24 where fits(left + geometry.x(hour * 60)) {
                    context.draw(
                        Text(hourLabel(hour, use24Hour: use24Hour)).font(.caption2)
                            .foregroundStyle(.secondary),
                        at: CGPoint(x: left + geometry.x(hour * 60), y: 30), anchor: .center
                    )
                }
            }
        }
        // The headings are read from each day's blocks; the hours are decoration.
        .accessibilityHidden(true)
    }

    /// Whether an hour label centred at `x` is drawn whole.
    private func fits(_ x: CGFloat) -> Bool {
        x >= shown.lowerBound + 12 && x <= shown.upperBound - 12
    }
}
