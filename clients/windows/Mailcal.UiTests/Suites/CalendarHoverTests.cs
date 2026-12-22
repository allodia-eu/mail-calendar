// A pointer resting on the calendar grid raises nothing. Ctrl+, (Settings) is a keyboard accelerator
// owned by the window's root, and the framework names an accelerator's key in a tooltip over its
// owner unless the owner hides it, so every part of the window without a tooltip of its own read a
// bare "Ctrl+,". Only a real pointer resting there raises it, which is why this is a UI case.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(ShowcaseCollection.Name)]
[Trait("Dataset", "showcase")]
public sealed class CalendarHoverTests(ShowcaseApp showcase)
{
    private const int HoverSettleMs = 1800;

    [OfflineFact]
    public void APointerRestingOnTheGridIsNotToldAShortcut() => showcase.Case(nameof(APointerRestingOnTheGridIsNotToldAShortcut), app =>
    {
        new CalendarFlow(app).SetShape(Filter.ById("CalendarViewWeek", "MenuItem"));
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(500), floor: TimeSpan.FromMilliseconds(800));
        var grid = app.Agent.Wait(Filter.ById("CalendarGrid") with { OnScreen = true }, App.Patience)
            ?? throw new InvalidOperationException("the calendar drew no grid");
        Input.Hover(app.Steady(grid), HoverSettleMs);
        var tips = app.Agent.FindAll(new Filter { Type = "ToolTip" }).Select(tip => tip.Name).ToList();
        Assert.False(
            tips.Any(tip => tip.Contains("Ctrl+", StringComparison.Ordinal)),
            $"a pointer resting on the grid raised [{string.Join(" | ", tips)}]: the window's own shortcut is named over every part of it with no tooltip of its own");
    });
}
