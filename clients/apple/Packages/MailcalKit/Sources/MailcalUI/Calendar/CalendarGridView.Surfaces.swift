// Where the grid's popovers point on a Mac (docs/event-editor.md §2): the slot a drag drew, held
// drawn until the flyout closes, and the block a click opened.

#if os(macOS)
import SwiftUI

extension CalendarGridView {
    /// The slot a drag drew, while the flyout pointing at it is open.
    @ViewBuilder var heldSlot: some View {
        if let held = surfaces?.heldSlot {
            CalendarDragBlock(
                drag: held.drag,
                page: weekAt(held.week)?.page,
                dayWidth: dayWidth,
                hourHeight: hourHeight,
                use24Hour: use24Hour,
                dark: dark
            )
            .frame(width: dayWidth * CGFloat(daysInWeek), height: hourHeight * CGFloat(calendarHours),
                   alignment: .topLeading)
            .offset(x: strip.origin(ofWeek: held.week, dayWidth: dayWidth), y: -hourOffset)
            .allowsHitTesting(false)
        }
    }

    /// What the open popover points at, when that is something in this grid; one that matches
    /// nothing otherwise.
    var popoverWeekAnchor: EventSurfaces.Anchor {
        switch surfaces?.anchor {
        case let anchor? where anchor.isInGrid: anchor
        default: .grid(week: .min, rect: .zero)
        }
    }

    /// Where that is in the grid's own coordinates: a week says where it begins in the strip.
    var popoverRect: CGRect? {
        let week: Int, rect: CGRect
        switch popoverWeekAnchor {
        case let .grid(index, slot) where index != .min:
            (week, rect) = (index, slot)
        case let .block(index, ref):
            guard let shown = weekAt(index),
                  let block = paints.paint(for: shown, version: calendarVersion, dark: dark, use24Hour: use24Hour)
                      .block(for: ref)
            else { return nil }
            (week, rect) = (index, block.rect(dayWidth: dayWidth, hourHeight: hourHeight))
        default:
            return nil
        }
        return rect.offsetBy(dx: strip.origin(ofWeek: week, dayWidth: dayWidth), dy: -hourOffset)
    }

    /// Keeps the slot `drag` drew, and points the flyout at it.
    func holdSlot(_ drag: CalendarDragState, week: Int) {
        let slot = drag.preview()
        surfaces?.hold(
            slot: drag,
            week: week,
            rect: CGRect(
                x: dayWidth * CGFloat(slot.day),
                y: hourHeight * CGFloat(slot.startMinutes) / 60,
                width: dayWidth,
                height: hourHeight * CGFloat(slot.minutes) / 60
            )
        )
    }
}
#endif
