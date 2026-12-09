// The scheduling assistant's timeline: the day and hour ruler, one line per person drawn on a
// Canvas from the core's unit-free blocks, and the chosen time as one frame across every line. In
// the full view the frame is dragged on 15-minute steps with its length kept; on a phone it is not
// (docs/scheduling-assistant.md, rules 4, 5 and 10). The Canvas speaks through accessibility
// children: every block, a free person, and the frame, which VoiceOver moves a step at a time
// where it can be dragged.

import MailcalBindings
import SwiftUI

struct SchedulingTimeline: View {
    let snapshot: SchedulingSnapshot
    let lines: [SchedulingLine]
    let geometry: SchedulingGeometry
    let lineHeight: CGFloat
    let use24Hour: Bool
    /// The chosen time moved to start this many minutes after the first column's midnight; `nil`
    /// on a phone, where the frame is not dragged.
    let move: ((Int) -> Void)?
    /// The timeline was scrolled to its end; `nil` where it shows no more days.
    var nearEnd: (() -> Void)?

    static let rulerHeight: CGFloat = 40

    /// The start a drag holds, until the snapshot catches up with it.
    @State private var held: Int?
    /// Where the drag began.
    @State private var dragOrigin: Int?
    @State private var position = ScrollPosition(edge: .leading)
    /// The day at the timeline's leading edge, whose heading stays in view.
    @State private var leadingDay = 0

    private var width: CGFloat { geometry.dayWidth * CGFloat(max(snapshot.days.count, 1)) }
    private var height: CGFloat { lineHeight * CGFloat(lines.count) }
    private var chosen: SchedulingChosen { snapshot.chosen }
    private var length: Int { chosen.endOffset - chosen.startOffset }
    private var start: Int { held ?? chosen.startOffset }

    var body: some View {
        ScrollView(.horizontal) {
            VStack(alignment: .leading, spacing: 0) {
                SchedulingRuler(days: snapshot.days, geometry: geometry, use24Hour: use24Hour)
                    .frame(width: width, height: Self.rulerHeight)
                ZStack(alignment: .topLeading) {
                    rows
                    frame
                }
                .frame(width: width, height: height)
            }
        }
        .scrollPosition($position)
        .overlay(alignment: .topLeading) { leadingHeading }
        .onScrollGeometryChange(for: Int.self) { scroll in
            Int(max(scroll.contentOffset.x, 0) / geometry.dayWidth)
        } action: { _, day in
            leadingDay = day
        }
        .onScrollGeometryChange(for: Bool.self) { scroll in
            scroll.contentOffset.x + scroll.containerSize.width
                >= scroll.contentSize.width - geometry.dayWidth / 2
        } action: { _, near in
            if near { nearEnd?() }
        }
        .onAppear { showChosen() }
        // A time set elsewhere (a suggestion, the pickers above) is scrolled to; one dragged here
        // is already in view, and only lets go of the drag once the snapshot has caught up.
        .onChange(of: chosen) { _, now in
            guard dragOrigin == nil else { return }
            if held == now.startOffset {
                held = nil
            } else if held == nil {
                showChosen()
            }
        }
    }

    /// The heading of the day scrolled to, held at the leading edge once its midnight has passed
    /// out of view.
    @ViewBuilder
    private var leadingHeading: some View {
        if snapshot.days.indices.contains(leadingDay) {
            Text(schedulingDayHeading(snapshot.days[leadingDay]))
                .font(.caption.weight(.semibold))
                .padding(.horizontal, 4)
                .frame(height: 20)
                .background(.background)
                .accessibilityHidden(true)
        }
    }

    /// Brings the chosen time into view, an hour of context before it.
    private func showChosen() {
        position.scrollTo(x: max(geometry.x(chosen.startOffset) - geometry.hourWidth, 0))
    }

    private var rows: some View {
        Canvas { context, size in
            paintGrid(context, size: size)
            for (index, line) in lines.enumerated() {
                guard case .person(let row) = line, snapshot.rows.indices.contains(row) else { continue }
                paint(snapshot.rows[row], in: context, top: lineHeight * CGFloat(index))
            }
        }
        .accessibilityLabel(L10n.scheduling_title())
        .accessibilityChildren { spoken }
    }

    private func paintGrid(_ context: GraphicsContext, size: CGSize) {
        for hour in 0...(snapshot.days.count * 24) {
            let x = geometry.x(hour * 60)
            var line = Path()
            line.move(to: CGPoint(x: x, y: 0))
            line.addLine(to: CGPoint(x: x, y: size.height))
            let day = hour % 24 == 0
            context.stroke(line, with: .color(.secondary.opacity(day ? 0.5 : 0.15)), lineWidth: day ? 1 : 0.5)
        }
        for index in lines.indices {
            var line = Path()
            let y = lineHeight * CGFloat(index + 1)
            line.move(to: CGPoint(x: 0, y: y))
            line.addLine(to: CGPoint(x: size.width, y: y))
            context.stroke(line, with: .color(.secondary.opacity(0.15)), lineWidth: 0.5)
        }
    }

    private func paint(_ row: SchedulingRow, in context: GraphicsContext, top: CGFloat) {
        switch row.state {
        case .loading:
            // Not free and not known: a faint wash, never the empty look of free time.
            let rect = CGRect(x: 0, y: top + 4, width: width, height: lineHeight - 8)
            context.fill(Path(rect), with: .color(.secondary.opacity(0.08)))
        case .answered(let blocks):
            for block in blocks { paint(block, in: context, top: top) }
        case .unknown(let reason):
            // Never drawn as free: the whole line is No information, and the reason is said every
            // six hours, wherever the timeline is scrolled.
            paint(.noInformation, CGRect(x: 0, y: top + 4, width: width, height: lineHeight - 8), in: context)
            let text = context.resolve(Text(reason.text).font(.caption).foregroundStyle(.secondary))
            let size = text.measure(in: CGSize(width: geometry.width(360), height: lineHeight))
            for quarter in 0..<(snapshot.days.count * 4) {
                let at = CGPoint(x: geometry.x(quarter * 360) + 8, y: top + (lineHeight - size.height) / 2)
                let backing = CGRect(origin: at, size: size).insetBy(dx: -4, dy: -1)
                context.fill(Path(roundedRect: backing, cornerRadius: 3), with: .style(.background))
                context.draw(text, in: CGRect(origin: at, size: size))
            }
        }
    }

    private func paint(_ block: SchedulingBlock, in context: GraphicsContext, top: CGFloat) {
        paint(block.kind, blockRect(block, top: top), in: context)
    }

    private func paint(_ kind: SchedulingBlockKind, _ rect: CGRect, in context: GraphicsContext) {
        context.fill(Path(roundedRect: rect, cornerRadius: 3), with: .color(kind.fill))
        if let hatch = kind.hatch {
            var hatched = context
            hatched.clip(to: Path(roundedRect: rect, cornerRadius: 3))
            hatched.translateBy(x: rect.minX, y: rect.minY)
            hatched.stroke(holdHatchPath(size: rect.size), with: .color(hatch), lineWidth: 1)
        }
    }

    private func blockRect(_ block: SchedulingBlock, top: CGFloat) -> CGRect {
        let x = geometry.x(day: block.day, minutes: block.startMinutes)
        let end = geometry.x(day: block.day, minutes: block.endMinutes)
        return CGRect(x: x, y: top + 4, width: max(end - x, 1), height: lineHeight - 8)
    }

    /// Every block as an element of its own, named for its person, for VoiceOver.
    private var spoken: some View {
        ZStack(alignment: .topLeading) {
            ForEach(Array(lines.enumerated()), id: \.offset) { index, line in
                if case .person(let row) = line, snapshot.rows.indices.contains(row),
                    case .answered(let blocks) = snapshot.rows[row].state
                {
                    if blocks.isEmpty {
                        Rectangle()
                            .frame(width: width, height: lineHeight)
                            .offset(y: lineHeight * CGFloat(index))
                            .accessibilityLabel("\(snapshot.rows[row].shown), \(L10n.scheduling_row_free())")
                    }
                    ForEach(Array(blocks.enumerated()), id: \.offset) { _, block in
                        let rect = blockRect(block, top: lineHeight * CGFloat(index))
                        Rectangle()
                            .frame(width: rect.width, height: rect.height)
                            .offset(x: rect.minX, y: rect.minY)
                            .accessibilityLabel(
                                "\(snapshot.rows[row].shown), "
                                    + schedulingBlockLabel(block, days: snapshot.days, use24Hour: use24Hour)
                            )
                    }
                }
            }
        }
    }

    /// The chosen time: one frame across every line. An all-day event's is drawn but not dragged:
    /// its time is whole days, set above. Without `move` it is only drawn.
    private var frame: some View {
        let x = geometry.x(start)
        let frameWidth = max(geometry.width(length), 2)
        return RoundedRectangle(cornerRadius: 4)
            .fill(Color.accentColor.opacity(0.12))
            .overlay { RoundedRectangle(cornerRadius: 4).strokeBorder(Color.accentColor, lineWidth: 2) }
            .frame(width: frameWidth, height: height)
            .contentShape(Rectangle())
            .offset(x: x)
            .accessibilityElement()
            .accessibilityIdentifier("scheduling-chosen")
            .accessibilityLabel(
                "\(L10n.event_start()) \(clockTime(start % schedulingDayMinutes, use24Hour: use24Hour)), "
                    + "\(L10n.event_end()) "
                    + clockTime((start + length) % schedulingDayMinutes, use24Hour: use24Hour)
            )
            .modifier(FrameMove(drag: move == nil ? nil : drag) { steps in
                guard !isAllDay else { return }
                moveTo(start + steps * schedulingSnapMinutes)
            })
    }

    /// Whether the chosen time is whole days: it starts and ends on a midnight.
    private var isAllDay: Bool { chosen.startMinutes == 0 && length % schedulingDayMinutes == 0 && length > 0 }

    private var drag: some Gesture {
        DragGesture(minimumDistance: 2)
            .onChanged { value in
                guard !isAllDay else { return }
                let origin = dragOrigin ?? start
                dragOrigin = origin
                let landed = geometry.dragged(from: origin, by: value.translation.width)
                if landed != held { moveTo(landed) }
            }
            .onEnded { _ in dragOrigin = nil }
    }

    private func moveTo(_ offset: Int) {
        guard let move else { return }
        held = offset
        move(offset)
    }
}

/// How the frame is moved, when it can be. With a pointer it is taken hold of at once; on a touch
/// screen after a short hold, as an event on the calendar grid is, so a swipe that starts on the
/// frame still scrolls. VoiceOver moves it a step at a time.
private struct FrameMove<Drag: Gesture>: ViewModifier {
    let drag: Drag?
    /// Moves the frame this many 15-minute steps.
    let step: (Int) -> Void

    func body(content: Content) -> some View {
        if let drag {
            held(content, drag).accessibilityAdjustableAction { direction in
                switch direction {
                case .increment: step(1)
                case .decrement: step(-1)
                @unknown default: break
                }
            }
        } else {
            content
        }
    }

    private func held(_ content: Content, _ drag: Drag) -> some View {
        #if os(macOS)
            content.highPriorityGesture(drag)
        #else
            content.gesture(LongPressGesture(minimumDuration: 0.4, maximumDistance: 12).sequenced(before: drag))
        #endif
    }
}

/// The ruler over the timeline: each day's heading, and its hours beneath.
private struct SchedulingRuler: View {
    let days: [GridDay]
    let geometry: SchedulingGeometry
    let use24Hour: Bool

    var body: some View {
        Canvas { context, _ in
            for (index, day) in days.enumerated() {
                let left = geometry.x(index * schedulingDayMinutes)
                context.draw(
                    Text(schedulingDayHeading(day)).font(.caption.weight(.semibold)),
                    at: CGPoint(x: left + 4, y: 10), anchor: .leading
                )
                for hour in 1..<24 {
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
}
