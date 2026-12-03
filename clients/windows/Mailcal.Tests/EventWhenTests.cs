// An event's time line in its detail: on the app's 12/24-hour clock, the one the grid's blocks and the
// invitation card are drawn on, never the culture's own short time pattern, which on an en-US machine
// says "4:00 PM" beside a grid that says 16:00.

using System;
using System.Globalization;
using Allodia.Mailcal.Calendar;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class EventWhenTests
{
    private static readonly CultureInfo UnitedStates = CultureInfo.GetCultureInfo("en-US");

    private static DateTime At(int day, int hour, int minute) =>
        new(2026, 11, day, hour, minute, 0, DateTimeKind.Unspecified);

    [Fact]
    public void ATimedEventIsOnTheTwentyFourHourClockWhateverTheCulture() =>
        Assert.Equal(
            "Monday, November 30, 2026, 16:00 – 16:45",
            CalendarFormat.EventWhen(At(30, 16, 0), At(30, 16, 45), allDay: false, use24Hour: true, UnitedStates));

    [Fact]
    public void ATimedEventIsOnTheTwelveHourClockWhenThatIsTheSetting() =>
        Assert.Equal(
            "Monday, November 30, 2026, 4:00 PM – 4:45 PM",
            CalendarFormat.EventWhen(At(30, 16, 0), At(30, 16, 45), allDay: false, use24Hour: false, UnitedStates));

    [Fact]
    public void AnEventAcrossMidnightSaysBothDates() =>
        Assert.Equal(
            "Sunday, November 29, 2026 22:00 – Monday, November 30, 2026 01:30",
            CalendarFormat.EventWhen(At(29, 22, 0), At(30, 1, 30), allDay: false, use24Hour: true, UnitedStates));

    [Fact]
    public void AnAllDayEventSaysItsInclusiveDays()
    {
        Assert.Equal(
            "Monday, November 30, 2026",
            CalendarFormat.EventWhen(At(30, 0, 0), At(30, 0, 0).AddDays(1), allDay: true, use24Hour: true, UnitedStates));
        Assert.Equal(
            "Thursday, November 26, 2026 – Saturday, November 28, 2026",
            CalendarFormat.EventWhen(At(26, 0, 0), At(29, 0, 0), allDay: true, use24Hour: true, UnitedStates));
    }
}
