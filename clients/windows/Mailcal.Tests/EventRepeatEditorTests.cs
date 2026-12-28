// The repeat controls' own arithmetic. What a save carries is the core's draft's, tested there; what
// is this client's is the weekday row, with its two silent failures: DayOfWeek counts Sunday as 0
// while the core counts from Monday, and a weekly rule left with no day ticked is one the core
// refuses.
using System;
using System.Globalization;
using System.Linq;
using Allodia.Mailcal.Calendar;
using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class EventRepeatEditorTests
{
    /// <summary>A weekly rule that names no day is not a rule, so the last day ticked stays.</summary>
    [Fact]
    public void The_weekday_row_never_empties()
    {
        var order = EventRepeatChoices.LocalWeekOrder(new CultureInfo("en-GB"));
        RecurrenceWeekday[] one = [RecurrenceWeekday.Wednesday];
        Assert.Equal(one, EventRepeatChoices.Toggled(one, RecurrenceWeekday.Wednesday, order));
    }

    [Fact]
    public void Ticking_a_weekday_returns_the_row_in_week_order()
    {
        var order = EventRepeatChoices.LocalWeekOrder(new CultureInfo("en-GB"));
        var ticked = EventRepeatChoices.Toggled(
            [RecurrenceWeekday.Friday], RecurrenceWeekday.Monday, order);
        Assert.Equal([RecurrenceWeekday.Monday, RecurrenceWeekday.Friday], ticked);
    }

    [Fact]
    public void The_week_starts_where_the_culture_starts_it()
    {
        Assert.Equal(
            RecurrenceWeekday.Monday,
            EventRepeatChoices.LocalWeekOrder(new CultureInfo("en-GB"))[0]);
        Assert.Equal(
            RecurrenceWeekday.Sunday,
            EventRepeatChoices.LocalWeekOrder(new CultureInfo("en-US"))[0]);
        Assert.Equal(7, EventRepeatChoices.LocalWeekOrder(new CultureInfo("en-US")).Distinct().Count());
    }

    /// <summary>DayOfWeek counts Sunday as 0 and the core counts from Monday: an off-by-one here
    /// renames every day of the week and still draws a plausible row.</summary>
    [Fact]
    public void A_rule_first_chosen_falls_on_the_events_own_weekday()
    {
        // 26 August 2026 is a Wednesday; 30 August is a Sunday.
        Assert.Equal(RecurrenceWeekday.Wednesday, EventRepeatChoices.WeekdayOf(new DateTime(2026, 8, 26)));
        Assert.Equal(RecurrenceWeekday.Sunday, EventRepeatChoices.WeekdayOf(new DateTime(2026, 8, 30)));
    }

    [Fact]
    public void An_end_date_round_trips_through_the_wall_clock_it_is_written_as()
    {
        var date = new DateTime(2027, 3, 1);
        var written = EventRepeatChoices.EndDateWallClock(date);
        Assert.Equal("2027-03-01T00:00:00", written);
        Assert.Equal(date, EventRepeatChoices.EndDateOf(written, DateTime.MinValue));
    }
}
