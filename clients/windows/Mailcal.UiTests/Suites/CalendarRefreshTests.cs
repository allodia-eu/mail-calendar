// The calendar's refresh shows that it is running while a refresh someone asked for is in flight,
// and only then (docs/sync-progress.md, "A refresh someone asked for shows that it is working"):
// the ring beside it turns and the button is held until the core says the refresh has ended.
// Entering the calendar refreshes it too, and that refresh is nobody's press, so it shows nothing.
//
// The showcase, because the hold is the core's and is the same whatever the engine: what is under
// test is that this client draws it.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Trait("Dataset", "showcase")]
public sealed class CalendarRefreshTests(CalendarShowcaseApp showcase) : IClassFixture<CalendarShowcaseApp>
{
    [OfflineFact]
    public void OpeningTheCalendarShowsNoRefreshRunning() => showcase.Case(nameof(OpeningTheCalendarShowsNoRefreshRunning), app =>
    {
        // Long enough for the refresh that entering the calendar starts to have come and gone.
        var until = DateTime.UtcNow.AddSeconds(2);
        while (DateTime.UtcNow < until)
        {
            Assert.False(Running(app), "the calendar's refresh shows itself running with nobody having pressed it");
            Assert.True(Refresh(app).Enabled, "the calendar's refresh is held with nobody having pressed it");
            Thread.Sleep(100);
        }
    });

    [OfflineFact]
    public void APressHoldsTheRefreshUntilItHasEnded() => showcase.Case(nameof(APressHoldsTheRefreshUntilItHasEnded), app =>
    {
        app.Agent.Invoke(Refresh(app));
        Assert.True(App.Eventually(() => Running(app) && !Refresh(app).Enabled, TimeSpan.FromSeconds(5)),
            "a press of the calendar's refresh shows its ring and holds the button");
        Assert.True(App.Eventually(() => !Running(app) && Refresh(app).Enabled, TimeSpan.FromSeconds(10)),
            "the ring goes and the button can be pressed again once the refresh has ended");
    });

    private static Element Refresh(App app) =>
        app.Agent.Find(Filter.ById("CalendarRefresh", "Button"))
            ?? throw new InvalidOperationException("the calendar has no refresh button");

    // Collapsed at rest, which leaves it in the tree with an empty rectangle.
    private static bool Running(App app) => app.Agent.Find(Filter.ById("CalendarRefresh_Running")) is { Rendered: true };
}
