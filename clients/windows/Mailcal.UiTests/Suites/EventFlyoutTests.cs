// The quick-create flyout and the peek (docs/event-editor.md §2), against the harness: a slot drawn
// on the grid opens the flyout beside it, Save there writes the event, More options carries what was
// typed into the editor window (an address not yet added included), and the peek of a one-off offers
// Edit and Delete as plain buttons, the delete asked first.
//
// Each case that writes deletes what it wrote. Invitees are @test.local, which the harness keeps.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(HarnessCollection.Name)]
[Trait("Dataset", "harness")]
public sealed class EventFlyoutTests(HarnessApp harness)
{
    private static readonly string Drawn = $"Drawn {DateTime.Now:yyyyMMdd-HHmmss}";
    private static readonly string Typed = $"Typed {DateTime.Now:yyyyMMdd-HHmmss}";

    private void Case(string name, Action<App, CalendarFlow> body) =>
        harness.Case(name, app => body(app, new CalendarFlow(app)), app => app.CloseDialogs());

    private static Element Field(App app, Element holder, string id) =>
        app.Agent.Wait(new Filter { Id = id, Under = holder }, TimeSpan.FromSeconds(5))
        ?? throw new InvalidOperationException($"#{holder.Id} draws no #{id}");

    private static IReadOnlyList<Element> Blocks(App app) =>
        app.Agent.FindAll(new Filter { Window = app.Mailbox.Hwnd }).Where(e => e.Class == "CalendarItem").ToList();

    // A place in the week grid, from its right edge and its lower half first, with no block under the
    // span the drag covers: a press on a block moves it rather than drawing a slot. The grid opens
    // scrolled to the time of day, so which hours are free depends on when the case runs.
    private static (int X, int Top, int Bottom) FreeSpan(App app, Element grid)
    {
        var blocks = Blocks(app);
        foreach (var from in new[] { 0.55, 0.75, 0.35, 0.15 })
        {
            var top = (int)(grid.Y + (grid.Height * from));
            var bottom = (int)(grid.Y + (grid.Height * (from + 0.15)));
            for (var x = (int)(grid.X + grid.Width - 40); x > grid.X + 80; x -= 60)
            {
                if (!blocks.Any(b => x >= b.X && x <= b.X + b.Width && b.Y < bottom && b.Y + b.Height > top))
                {
                    return (x, top, bottom);
                }
            }
        }
        throw new InvalidOperationException("every column of the week has a block where the drag would start");
    }

    [HarnessFact]
    public void ADrawnSlotOpensTheFlyoutAndSaveWritesTheEvent() => Case(nameof(ADrawnSlotOpensTheFlyoutAndSaveWritesTheEvent), (app, flow) =>
    {
        flow.SetShape(Filter.ById("CalendarViewWeek", "MenuItem"));
        var grid = app.Agent.Find(Filter.ById("CalendarGrid")) ?? throw new InvalidOperationException("the calendar grid is not on screen");
        var (x, top, bottom) = FreeSpan(app, grid);
        Input.Drag(grid with { X = x - 1, Y = top - 1, Width = 2, Height = 2 }, x, bottom, dwellMs: 300);
        var flyout = app.Agent.Wait(Filter.ById("EventFlyout"), App.Patience)
            ?? throw new InvalidOperationException("a slot drawn on the grid opened no flyout");
        var title = Field(app, flyout, "EventTitleBox");
        Assert.True(App.Eventually(() => app.Agent.Read(title).Focused, TimeSpan.FromSeconds(5)), "the flyout opened without the caret in its title");
        app.Agent.SetText(title, Drawn);
        flow.Press(flyout, "EventSave");
        Assert.True(app.Agent.WaitGone(Filter.ById("EventFlyout"), TimeSpan.FromSeconds(5)), "Save left the flyout open");
        Assert.True(App.Eventually(() => Blocks(app).Any(b => b.Name.StartsWith(Drawn, StringComparison.Ordinal)), App.Patience),
            "the saved event is not drawn on the grid");
    });

    [HarnessFact]
    public void ThePeekOfAOneOffOffersEditAndDeleteAndTheDeleteAsksFirst() => Case(nameof(ThePeekOfAOneOffOffersEditAndDeleteAndTheDeleteAsksFirst), (app, flow) =>
    {
        var peek = flow.OpenPeek(Drawn);
        Assert.True(app.Agent.Find(new Filter { Id = "EventPeekWhen", Under = peek }) is { Name.Length: > 0 }, "the peek does not say when the event is");
        foreach (var id in new[] { "EventPeekEdit", "EventPeekDelete" })
        {
            Assert.True(app.Agent.Find(new Filter { Id = id, Type = "Button", Under = peek }) is not null,
                $"the peek of a one-off offers #{id} as a plain button, not a menu of occurrences");
        }
        flow.Delete(Drawn);
        flow.ShowAgenda();
        Assert.True(app.Agent.WaitGone(Filter.Named(Drawn, "Text"), App.Patience), "the confirmed delete left the event on the calendar");
    });

    [HarnessFact]
    public void MoreOptionsCarriesWhatWasTypedIntoTheWindow() => Case(nameof(MoreOptionsCarriesWhatWasTypedIntoTheWindow), (app, flow) =>
    {
        var flyout = flow.OpenFlyout();
        app.Agent.SetText(Field(app, flyout, "EventTitleBox"), Typed);
        app.Agent.SetText(Field(app, flyout, "EventLocationBox"), "Room 4");
        flow.Press(flyout, "EventAddAttendees");
        // Typed and not added: More options takes it as Save would.
        flow.InviteeKeys(Harness.Dave);
        flow.Press(flyout, "EventMoreOptions");
        var editor = flow.WaitEditor();
        Assert.Equal(Typed, app.Agent.Read(Field(app, editor, "EventTitleBox")).Value);
        Assert.Equal("Room 4", app.Agent.Read(Field(app, editor, "EventLocationBox")).Value);
        Assert.True(app.Agent.Wait(new Filter { Id = $"EventInviteeRemove:{Harness.Dave}", Under = editor }, TimeSpan.FromSeconds(5)) is not null,
            "the address typed in the flyout and not yet added is not on the window's list");
        Assert.True(app.Agent.WaitGone(Filter.ById("EventFlyout"), TimeSpan.FromSeconds(5)), "the flyout stayed open under the window");
        // Discarded by the reset, after the question a changed draft asks: nothing is written.
    });
}
