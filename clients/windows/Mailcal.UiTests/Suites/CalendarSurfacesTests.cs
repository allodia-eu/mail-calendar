// The calendar's drawn week grid is reachable by id. The id once sat on the bare Grid the surface is
// added into, and a layout panel has no peer, so it reached nothing on any display and a wait for it
// could only time out; nothing noticed because nothing asked. The month surface overrides no
// automation peer, so it is in no tree at all (docs/calendar.md §7), and has no id to assert. New
// event, drawn over the same week, is enabled once the core offers a calendar to put one on.
//
// The showcase, because the question is whether a handle reaches a drawn element, and the in-memory
// seed draws a week with events in it. Every handle is an AutomationId. The cases run in the order
// written: the last puts the week away.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

/// <summary>The showcase opened on its calendar screen.</summary>
public sealed class CalendarShowcaseApp : ShowcaseApp
{
    protected override IReadOnlyDictionary<string, string> Env { get; } =
        new Dictionary<string, string> { ["MAILCAL_SHOWCASE_SCREEN"] = "calendar" };
}

[Trait("Dataset", "showcase")]
public sealed class CalendarSurfacesTests(CalendarShowcaseApp showcase) : IClassFixture<CalendarShowcaseApp>
{
    // The grid is the whole detail pane when it is drawn at all; the floor only separates drawn from
    // a peer with an empty rectangle.
    private const double SurfaceFloorDip = 200;

    private static Element Grid(App app) =>
        app.Agent.Wait(Filter.ById("CalendarGrid") with { OnScreen = true }, App.Patience)
        ?? throw new InvalidOperationException("no CalendarGrid within 30 s: an id on the host Grid rather than the surface reaches nothing");

    [OfflineFact]
    public void TheWeekGridIsReachableByIdAndDrawn() => showcase.Case(nameof(TheWeekGridIsReachableByIdAndDrawn), app =>
    {
        var grid = Grid(app);
        Assert.True(grid.Rendered && grid.Height > SurfaceFloorDip * Input.Scale(grid.Window),
            $"the grid drew {grid.Height}px tall; it is the detail pane, so anything this small is not the surface");
    });

    [OfflineFact]
    public void NewEventIsEnabledWhereACalendarTakesANewEvent() => showcase.Case(nameof(NewEventIsEnabledWhereACalendarTakesANewEvent), app =>
    {
        // The showcase's work calendar takes writes, so the core's NewEventCalendars holds it and the
        // button is enabled. The other side, no calendar offered while none takes a new event, is
        // the core's (new_event_calendars in mailcal-viewmodel's pane tests); no dataset here has an
        // account without one.
        var grid = Grid(app);
        Assert.True(App.Eventually(() => app.Agent.FindAll(new Filter { Under = grid }).Any(e => e.Class == "CalendarItem"), TimeSpan.FromSeconds(10)),
            "the showcase week draws no events, so the calendar has not loaded and the button's state proves nothing");
        Assert.True(App.Eventually(() => app.Agent.Find(Filter.ById("CalendarNewEvent", "Button") with { OnScreen = true }) is { Enabled: true }, App.Patience),
            "New event stayed disabled on the showcase, whose work calendar takes a new event");
    });

    [OfflineFact]
    public void TheWeekOpensOnThePinnedMorningWhateverTheHour() => showcase.Case(nameof(TheWeekOpensOnThePinnedMorningWhateverTheHour), app =>
    {
        // The showcase's now is today at 09:41 (the core's showcase_now), and the grid opens framed
        // on now. Framed on this machine's clock instead, a capture taken after midday scrolls the
        // morning off, and with it the 09:00 standup every weekday column holds.
        var grid = Grid(app);
        Element[] standups = [];
        Assert.True(App.Eventually(() => (standups = [.. app.Agent.FindAll(new Filter { Under = grid })
                .Where(e => e.Class == "CalendarItem" && e.Name.Contains("Team standup", StringComparison.Ordinal))]).Length > 0,
                TimeSpan.FromSeconds(10)),
            "the showcase week holds no 'Team standup', so the calendar has not loaded and the framing proves nothing");
        Assert.True(standups.Any(e => e.Y >= grid.Y && e.Y + e.Height <= grid.Y + grid.Height),
            $"no 09:00 standup lies inside the grid ({grid.Y}..{grid.Y + grid.Height}px; standups at {string.Join(", ", standups.Select(e => e.Y))}px): the week framed itself on this machine's clock, not the showcase's");
    });

    [OfflineFact]
    public void AClickOnABlockOpensThePeekBesideItNotOverIt() => showcase.Case(nameof(AClickOnABlockOpensThePeekBesideItNotOverIt), app =>
    {
        // Tuesday's lunch, with room around it on every side for the peek to take.
        var grid = Grid(app);
        Element? block = null;
        Assert.True(App.Eventually(() => (block = app.Agent.FindAll(new Filter { Under = grid })
                .FirstOrDefault(e => e.Class == "CalendarItem" && e.Name.Contains("Lunch with Sofia", StringComparison.Ordinal))) is not null,
                TimeSpan.FromSeconds(10)),
            "the showcase week draws no 'Lunch with Sofia', so the calendar has not loaded");
        Input.Click(block!);
        var peek = app.Agent.Wait(Filter.ById("EventPeek") with { OnScreen = true }, App.Patience)
            ?? throw new InvalidOperationException("a click on a block opened no peek");
        // Steady: the peek is laid out over its anchor first, and moved beside it before it is drawn.
        MeetingShowcaseTests.AssertBeside(app.Steady(peek), block!);
    });

    [OfflineFact]
    public void PickingADifferentZoomActuallyPutsTheWeekGridAway() => showcase.Case(nameof(PickingADifferentZoomActuallyPutsTheWeekGridAway), app =>
    {
        // What stops the case above passing on a surface that is always there. Month, because it is
        // the one zoom that swaps the surface rather than redrawing this one (§2).
        Grid(app);
        new CalendarFlow(app).SetShape(Filter.ById("CalendarViewMonth", "MenuItem"));
        Assert.True(app.Agent.WaitGone(Filter.ById("CalendarGrid"), TimeSpan.FromSeconds(15)),
            "the week grid is still in the tree after switching to Month: the view did not change, or the id outlives the surface it names");
    });
}
