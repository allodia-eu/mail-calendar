// Where an all-day bar's title sits (docs/calendar.md §4, "The all-day banner"): a bar continuing
// from a day scrolled off screen keeps its title at the visible leading edge. The same numbers as
// Apple's and Android's tests, so the grids agree.
using Allodia.Mailcal.Calendar;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class CalendarAllDayTitleTests
{
    [Fact]
    public void A_bar_that_began_off_screen_keeps_its_title_at_the_visible_edge()
    {
        // A Wednesday-to-Thursday bar, its Wednesday scrolled off: the title starts on Thursday.
        Assert.Equal(100f, CalendarAllDay.TitleInset(-100f, 2, 100f, 0f));
        // Mid-slide, it follows the edge.
        Assert.Equal(40f, CalendarAllDay.TitleInset(-40f, 2, 100f, 0f));
    }

    [Fact]
    public void A_bar_that_begins_on_screen_keeps_its_title_at_its_start()
    {
        Assert.Equal(0f, CalendarAllDay.TitleInset(0f, 3, 100f, 0f));
        Assert.Equal(0f, CalendarAllDay.TitleInset(250f, 3, 100f, 0f));
    }

    [Fact]
    public void The_title_never_starts_past_the_bars_last_day()
    {
        // The bar's last day is itself sliding off: the title slides with it rather than squeezing
        // into the sliver that is left or running past the bar's end.
        Assert.Equal(200f, CalendarAllDay.TitleInset(-260f, 3, 100f, 0f));
        Assert.Equal(0f, CalendarAllDay.TitleInset(-60f, 1, 100f, 0f));
    }
}
