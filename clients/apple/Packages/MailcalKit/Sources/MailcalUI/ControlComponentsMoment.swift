// A moment drawn from the core's `ControlState` (docs/waiting.md), beside ControlComponents.swift and
// part of the same set: a day that may be left empty and, beside a day, a time. The core holds both
// as wall-clock text (`YYYY-MM-DD`, `HH:MM` on the 24-hour clock); this draws them in the person's
// calendar and clock and sends back the text, never an instant, so no zone is decided here.

import MailcalBindings
import SwiftUI

/// What one moment is called: itself, its day and time pickers, and what no day means.
struct MomentNames: Equatable {
    let title: String
    let day: String
    let time: String
    let none: String
}

/// The wall-clock text the core holds, and the `Date` a picker takes for it. A picker is drawn on
/// UTC, so a day or time read from it is the one shown, whatever the device's zone.
enum MomentClock {
    static let utc = TimeZone(identifier: "UTC") ?? .gmt

    private static var gregorian: Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = utc
        return calendar
    }

    /// `YYYY-MM-DD` as midnight UTC that day; `nil` for text that is not one.
    static func date(fromDay day: String) -> Date? {
        let parts = day.split(separator: "-").compactMap { Int($0) }
        guard parts.count == 3 else { return nil }
        return gregorian.date(from: DateComponents(year: parts[0], month: parts[1], day: parts[2]))
    }

    static func day(from date: Date) -> String {
        let parts = gregorian.dateComponents([.year, .month, .day], from: date)
        return String(format: "%04d-%02d-%02d", parts.year ?? 0, parts.month ?? 0, parts.day ?? 0)
    }

    /// `HH:MM` as that time on 1 January 2001 UTC; midnight for text that is not one.
    static func date(fromTime time: String) -> Date {
        let parts = time.split(separator: ":").compactMap { Int($0) }
        let (hour, minute) = parts.count == 2 ? (parts[0], parts[1]) : (0, 0)
        return Date(timeIntervalSinceReferenceDate: TimeInterval(hour * 3600 + minute * 60))
    }

    static func time(from date: Date) -> String {
        let parts = gregorian.dateComponents([.hour, .minute], from: date)
        return String(format: "%02d:%02d", parts.hour ?? 0, parts.minute ?? 0)
    }

    /// Today on `zone`'s calendar, the day a moment switched on starts at.
    static func today(in zone: String, now: Date = Date()) -> String {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: zone) ?? .current
        let parts = calendar.dateComponents([.year, .month, .day], from: now)
        return String(format: "%04d-%02d-%02d", parts.year ?? 0, parts.month ?? 0, parts.day ?? 0)
    }
}

extension Locale {
    /// This locale on the 12 or 24-hour clock the person chose under General, which a time picker
    /// follows rather than the region's.
    func clock(use24Hour: Bool) -> Locale {
        var components = Locale.Components(locale: self)
        components.hourCycle = use24Hour ? .zeroToTwentyThree : .oneToTwelve
        return Locale(components: components)
    }
}

/// A moment as a row: its title with a switch, which gives it a day (`today`) or takes the day
/// away, the words for no day while it has none, and the day and the time pickers while it has one.
/// `setDay` is told the day picked or `nil`, `setTime` the time picked, each only when it differs
/// from what is drawn.
struct ControlMoment: View {
    let names: MomentNames
    let day: String?
    let time: String?
    let today: String
    let use24Hour: Bool
    let control: ControlState
    let id: String
    let setDay: (String?) -> Void
    let setTime: (String) -> Void

    @Environment(\.locale) private var locale
    @Environment(\.calendar) private var calendar

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(names.title)
                    if day == nil {
                        Text(names.none).font(.caption).foregroundStyle(.secondary)
                    }
                }
                Spacer(minLength: 0)
                Toggle(names.title, isOn: Binding(
                    get: { day != nil },
                    set: { on in if control.enabled, on != (day != nil) { setDay(on ? today : nil) } }
                ))
                .toggleStyle(.switch)
                .labelsHidden()
                .fixedSize()
                .accessibilityLabel(names.title)
                .accessibilityIdentifier(id)
                .heldLook(control)
            }
            if let day, let date = MomentClock.date(fromDay: day) {
                pickers(day: day, date: date)
            }
        }
    }

    private func pickers(day: String, date: Date) -> some View {
        let shownTime = time ?? "00:00"
        return HStack(spacing: 8) {
            DatePicker(names.day, selection: Binding(
                get: { date },
                set: { picked in
                    let next = MomentClock.day(from: picked)
                    if next != day, control.enabled { setDay(next) }
                }
            ), displayedComponents: .date)
            .accessibilityIdentifier("\(id)-day")
            DatePicker(names.time, selection: Binding(
                get: { MomentClock.date(fromTime: shownTime) },
                set: { picked in
                    let next = MomentClock.time(from: picked)
                    if next != shownTime, control.enabled { setTime(next) }
                }
            ), displayedComponents: .hourAndMinute)
            .accessibilityIdentifier("\(id)-time")
            Spacer(minLength: 0)
        }
        .labelsHidden()
        .datePickerStyle(.compact)
        .environment(\.timeZone, MomentClock.utc)
        .environment(\.calendar, utcCalendar)
        .environment(\.locale, locale.clock(use24Hour: use24Hour))
        .heldLook(control)
    }

    /// The person's calendar, on UTC as the pickers are.
    private var utcCalendar: Calendar {
        var shown = calendar
        shown.timeZone = MomentClock.utc
        return shown
    }
}
