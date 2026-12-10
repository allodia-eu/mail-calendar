// The calendar's header names what is on screen. The month titles the header itself, while the week
// grid titles it only when its own title changes, so a grid returning to the days it last showed left
// the month's name over them: "July 2026" above the week of today.
//
// The showcase, because the question is the header against the grid, and both are the client's. The
// grid's automation name is its own title, so the case compares the two and matches no localised
// string.
//
// Today: where it sits, that it is always enabled, and that a press with today in view still scrolls
// the grid to the current time (docs/calendar.md §3).

using System.Windows.Automation;
using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Trait("Dataset", "showcase")]
public sealed class CalendarHeaderTests(CalendarShowcaseApp showcase) : IClassFixture<CalendarShowcaseApp>
{
    private const int MonthsBack = 4;

    [OfflineFact]
    public void TheWeekAfterAPagedMonthIsTitledByTheWeek() => showcase.Case(nameof(TheWeekAfterAPagedMonthIsTitledByTheWeek), app =>
    {
        var flow = new CalendarFlow(app);
        flow.SetShape(Filter.ById("CalendarViewWeek", "MenuItem"));
        var week = Title(app);

        flow.SetShape(Filter.ById("CalendarViewMonth", "MenuItem"));
        for (var i = 0; i < MonthsBack; i++)
        {
            app.Agent.Invoke(app.Agent.Find(Filter.ById("CalendarPrev", "Button"))
                ?? throw new InvalidOperationException("the month offers no previous-month button"));
            app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(200));
        }
        var month = Header(app);
        Assert.NotEqual(week, month);

        flow.SetShape(Filter.ById("CalendarViewWeek", "MenuItem"));
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(500), floor: TimeSpan.FromMilliseconds(800));

        Assert.True(Header(app) == Title(app),
            $"the header reads '{Header(app)}' over a grid showing '{Title(app)}': the month's title outlived it");
    });

    // docs/calendar.md §3: Today is a labelled button at the leading end, before the title, as the
    // middle of < Today >, and it is always shown and enabled, the agenda included.
    [OfflineFact]
    public void TodayLeadsTheHeaderBeforeTheTitleInEveryView() => showcase.Case(nameof(TodayLeadsTheHeaderBeforeTheTitleInEveryView), app =>
    {
        var flow = new CalendarFlow(app);
        foreach (var view in new[] { "CalendarViewWeek", "CalendarViewDay", "CalendarViewMonth", "CalendarViewAgenda" })
        {
            flow.SetShape(Filter.ById(view, "MenuItem"));
            app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(300));
            var prev = HeaderButton(app, "CalendarPrev");
            var today = HeaderButton(app, "CalendarToday");
            var next = HeaderButton(app, "CalendarNext");
            var title = app.Agent.Find(Filter.ById("CalendarPeriod")) ?? throw new InvalidOperationException("the calendar has no period title");
            Assert.True(today.Rendered && today.Enabled, $"Today is not drawn and enabled in {view}");
            Assert.True(prev.X < today.X && today.X < next.X && next.X < title.X,
                $"in {view} the header reads prev {prev.X}, Today {today.X}, next {next.X}, title {title.X}: not < Today > before the title");
            var label = VisibleLabel(today);
            Assert.True(label == Catalog.English("calendar_today"),
                $"the Today button in {view} reads '{label}', not '{Catalog.English("calendar_today")}'");
        }
        flow.SetShape(Filter.ById("CalendarViewWeek", "MenuItem"));
    });

    // With today already in view, Today still brings the current time back: the showcase's now is
    // 09:41, so the 09:00 standup every weekday holds is in the grid once it has.
    [OfflineFact]
    public void TodayInViewScrollsTheGridBackToTheCurrentTime() => showcase.Case(nameof(TodayInViewScrollsTheGridBackToTheCurrentTime), app =>
    {
        new CalendarFlow(app).SetShape(Filter.ById("CalendarViewWeek", "MenuItem"));
        var today = HeaderButton(app, "CalendarToday");
        app.Agent.Invoke(today);
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(500), floor: TimeSpan.FromMilliseconds(800));
        Assert.True(App.Eventually(() => StandupInView(app), TimeSpan.FromSeconds(10)), "the week does not show the 09:00 standup after Today, so the case starts nowhere");

        var grid = Grid(app);
        Input.BringToFront(grid.Window);
        var (x, y) = ((int)(grid.X + (grid.Width / 2)), (int)(grid.Y + (grid.Height / 2)));
        for (var i = 0; i < 40 && StandupInView(app); i++)
        {
            Input.Wheel(x, y, -3);
            Thread.Sleep(120);
        }
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(500), floor: TimeSpan.FromMilliseconds(800));
        Assert.False(StandupInView(app), "the wheel did not scroll the morning out of the grid, so the case proves nothing");
        Assert.True(HeaderButton(app, "CalendarToday").Enabled, "Today is disabled with today in view");

        app.Agent.Invoke(today);
        Assert.True(App.Eventually(() => StandupInView(app), TimeSpan.FromSeconds(10)),
            "Today with today's week in view left the grid in the evening: it did not scroll back to the current time");
    });

    private static Element HeaderButton(App app, string id) =>
        app.Agent.Find(Filter.ById(id, "Button")) ?? throw new InvalidOperationException($"the header has no #{id}");

    // The text a button draws, read through UI Automation: the test agent does not walk into a
    // button's content, and the button's own name is the spoken one ("Back to today").
    private static string VisibleLabel(Element button)
    {
        var window = AutomationElement.FromHandle((nint)button.Window);
        var found = window.FindFirst(TreeScope.Descendants, new PropertyCondition(AutomationElement.AutomationIdProperty, button.Id))
            ?? throw new InvalidOperationException($"UI Automation finds no #{button.Id}");
        // The label is in the raw view only: the content view stops at a button that names itself.
        for (var child = TreeWalker.RawViewWalker.GetFirstChild(found); child is not null; child = TreeWalker.RawViewWalker.GetNextSibling(child))
        {
            if (child.Current.ControlType == ControlType.Text)
            {
                return child.Current.Name;
            }
        }
        return "";
    }

    private static Element Grid(App app) =>
        app.Agent.Wait(Filter.ById("CalendarGrid") with { OnScreen = true }, App.Patience)
        ?? throw new InvalidOperationException("the week grid did not come up");

    private static bool StandupInView(App app)
    {
        var grid = Grid(app);
        return app.Agent.FindAll(new Filter { Under = grid })
            .Any(e => e.Class == "CalendarItem" && e.Name.Contains("Team standup", StringComparison.Ordinal)
                && e.Y >= grid.Y && e.Y + e.Height <= grid.Y + grid.Height);
    }

    /// <summary>The grid's own title, which its automation name is.</summary>
    private static string Title(App app) =>
        (app.Agent.Wait(Filter.ById("CalendarGrid") with { OnScreen = true }, App.Patience)
            ?? throw new InvalidOperationException("the week grid did not come up")).Name;

    private static string Header(App app) =>
        (app.Agent.Find(Filter.ById("CalendarPeriod"))
            ?? throw new InvalidOperationException("the calendar has no period title")).Name;
}
