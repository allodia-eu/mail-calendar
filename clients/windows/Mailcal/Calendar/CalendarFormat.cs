// The grid's words and numbers, every one of them assembled client-side.
//
// The Rust core has no runtime locale facility at all (AGENTS.md: "Localisation is client-side"). It
// emits ISO dates and wall-clock minutes; the weekday headings, the hour ruler, the clock on a block
// and the period title in the header are all built here.
//
// All of it runs ONCE per page, never inside a frame (§7). Formatting a clock per block per frame of
// a pinch was measured on Android to cost far more than the arithmetic it sat next to.
//
// This file is PURE, BCL only, no L10n, no WinUI, so Mailcal.Tests can link it, and so the
// invitation card's preview reads its hours off the same function the grid's ruler does rather than
// growing a second clock. The half that *does* reach the resource catalogue (SurfaceStrings) is its
// own file, CalendarSurfaceStrings.cs, for exactly that reason: L10n.cs opens with
// `using Microsoft.Windows.ApplicationModel.Resources`, which a plain net10.0 assembly cannot have.
using System;
using System.Globalization;

namespace Allodia.Mailcal.Calendar;

/// <summary>The grid's localised copy.</summary>
internal static class CalendarFormat
{
    /// <summary>
    /// One hour-ruler label.
    /// </summary>
    /// <remarks>
    /// Midnight's is deliberately empty: it would collide with the day headings directly above, and
    /// the top gridline is unambiguous without it.
    /// </remarks>
    internal static string HourLabel(int hour, bool use24Hour, CultureInfo culture)
    {
        if (hour == 0)
        {
            return string.Empty;
        }
        return use24Hour
            ? hour.ToString("00", culture) + ":00"
            : new DateTime(2000, 1, 1, hour, 0, 0, DateTimeKind.Unspecified).ToString("h tt", culture);
    }

    /// <summary>A wall-clock time, from minutes past midnight.</summary>
    internal static string ClockTime(int minutes, bool use24Hour, CultureInfo culture)
    {
        var m = Math.Clamp(minutes, 0, (CalendarUnits.HoursInDay * 60) - 1);
        var time = new TimeOnly(m / 60, m % 60);
        return use24Hour
            ? time.ToString("HH:mm", culture)
            : time.ToString("h:mm tt", culture);
    }

    /// <summary>
    /// An event's time as one line, in its own wall clock and on the app's clock: the inclusive
    /// day(s) of an all-day event (<paramref name="end"/> exclusive), else the date and a start–end
    /// range, the date said once when both ends share it.
    /// </summary>
    internal static string EventWhen(DateTime start, DateTime end, bool allDay, bool use24Hour, CultureInfo culture)
    {
        if (allDay)
        {
            var lastDay = end.AddDays(-1).Date;
            return lastDay == start.Date
                ? start.ToString("D", culture)
                : $"{start.ToString("D", culture)} – {lastDay.ToString("D", culture)}";
        }
        string Clock(DateTime at) => ClockTime((at.Hour * 60) + at.Minute, use24Hour, culture);
        return start.Date == end.Date
            ? $"{start.ToString("D", culture)}, {Clock(start)} – {Clock(end)}"
            : $"{start.ToString("D", culture)} {Clock(start)} – {end.ToString("D", culture)} {Clock(end)}";
    }

    /// <summary>
    /// Parses <c>YYYY-MM-DDTHH:MM:SS</c> or a bare <c>YYYY-MM-DD</c> (all-day) into a wall clock
    /// (Kind=Unspecified, no zone).
    /// </summary>
    internal static DateTime ParseWall(string value)
    {
        var formats = new[] { "yyyy-MM-ddTHH:mm:ss", "yyyy-MM-dd" };
        if (DateTime.TryParseExact(
                value, formats, CultureInfo.InvariantCulture, DateTimeStyles.None, out var dt))
        {
            return DateTime.SpecifyKind(dt, DateTimeKind.Unspecified);
        }
        return new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Unspecified);
    }

    /// <summary>
    /// How long an event lasts as an end's entry says it, "30 min", "1 h", "2 h 30 min", in the
    /// catalog's three shapes.
    /// </summary>
    internal static string Duration(
        uint minutes, Func<int, string> mins, Func<int, string> hours, Func<string, string, string> both)
    {
        var (h, m) = ((int)(minutes / 60), (int)(minutes % 60));
        return (h, m) switch
        {
            (0, _) => mins(m),
            (_, 0) => hours(h),
            _ => both(h.ToString(CultureInfo.InvariantCulture), m.ToString(CultureInfo.InvariantCulture)),
        };
    }

    /// <summary>The clock a block carries: its start, and its end.</summary>
    internal static string TimeRange(uint startMinutes, uint endMinutes, bool use24Hour, CultureInfo culture) =>
        ClockTime((int)startMinutes, use24Hour, culture) +
        "–" +
        ClockTime((int)endMinutes, use24Hour, culture);

    /// <summary>
    /// The header's period title for the days on screen, "July 2026", or "Jun – Jul 2026" across a
    /// boundary.
    /// </summary>
    /// <remarks>
    /// Titled from the days actually <b>visible</b>, not from the page's whole week: at the day zoom
    /// the user is looking at one column, and naming the month of a Sunday they cannot see is a small
    /// lie that reads as a bug.
    /// </remarks>
    internal static string PeriodTitle(DateOnly first, DateOnly last, CultureInfo culture)
    {
        var months = culture.DateTimeFormat.AbbreviatedMonthNames;
        var firstMonth = months[first.Month - 1];
        if (first.Year == last.Year && first.Month == last.Month)
        {
            return $"{firstMonth} {first.Year.ToString(culture)}";
        }
        var lastMonth = months[last.Month - 1];
        return first.Year == last.Year
            ? $"{firstMonth} – {lastMonth} {last.Year.ToString(culture)}"
            : $"{firstMonth} {first.Year.ToString(culture)} – {lastMonth} {last.Year.ToString(culture)}";
    }
}
