// Does a write on ONE occurrence actually ask which occurrences it meant? (docs/calendar.md §10,
// docs/event-editor.md §2.) The peek asks it before anything opens: Edit and Delete are each a menu
// of This event · All events, so the editor opens already scoped and its Save asks nothing.
//
// WHY HERE. `Mailcal.Tests` pins which of the two paths a tap takes and can go no further, because
// the menu is a flyout and that assembly links no WinUI. So a scope question decided correctly and
// never *raised* passes `dotnet test`, and the first person to find out is whoever deletes a
// standup meaning to cancel one Tuesday.
//
// WHY IT LOOKS LIKE THIS. The question is reachable only from a surface that names an occurrence,
// and the only one is the drawn grid: the agenda lists the series, so it names none (the second
// case, the control for the first). The grid is a canvas whose events are peers with no Invoke
// pattern, so a suite can read one and cannot open it; each publishes its rectangle, computed by
// the renderer's own geometry, and a real click at its middle lands on the surface's pointer owner.
// The grid seats itself near the current time, so a block is wheeled into the timed area first:
// one above the viewport has a rectangle too, with a negative y.
//
// NOTHING BELOW MATCHES A LOCALISED STRING: the handles are the seeded event's title, the menu's
// item ids, and the number of answers a dialog offers, three for the scope question and two for
// the plain confirmation. And nothing writes: every case backs out, so the suite runs against the
// seeded harness repeatedly.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(HarnessCollection.Name)]
[Trait("Dataset", "harness")]
public sealed class EventSeriesScopeTests(HarnessApp harness)
{
    /// <summary>The daily series of the four the harness seeds (docker/stalwart/seed-calendar-week.sh):
    /// a page is a week, but whether it is the Monday-aligned week or seven days from today depends
    /// on the pager, and a daily series running ten days from this week's Thursday is on both.</summary>
    private const string Repeating = "Onboarding";

    private void Case(string name, Action<App, CalendarFlow> body) =>
        harness.Case(name, app => body(app, new CalendarFlow(app)), app => app.CloseDialogs());

    /// <summary>The drawn block whose name begins with <paramref name="title"/>, once the grid has
    /// painted it: blocks arrive on a later frame than the surface they sit on. Null when none is.</summary>
    private static Element? GridBlock(App app, string title, int timeoutSec = 20)
    {
        Element? block = null;
        App.Eventually(() => (block = Blocks(app, title).FirstOrDefault()) is not null, TimeSpan.FromSeconds(timeoutSec));
        return block;
    }

    private static IEnumerable<Element> Blocks(App app, string? part = null) =>
        app.Agent.FindAll(new Filter { Window = app.Mailbox.Hwnd, TextLike = part }).Where(e => e.Class == "CalendarItem");

    /// <summary>The block for <paramref name="title"/>, wheeled until its middle sits in the lower part
    /// of the grid, which clears the day headers and the all-day band in one rule.</summary>
    private static Element RevealBlock(App app, string title)
    {
        var grid = app.Agent.Find(Filter.ById("CalendarGrid")) ?? throw new InvalidOperationException("the calendar grid is not on screen");
        var floor = grid.Y + grid.Height * 0.35;
        var ceiling = grid.Y + grid.Height * 0.85;
        for (var i = 0; i < 30; i++)
        {
            var block = GridBlock(app, title) ?? throw new InvalidOperationException(
                $"no drawn block for '{title}'. The grid is showing '{app.Agent.Find(Filter.ById("CalendarPeriod"))?.Name}' and holds: {string.Join(" | ", Blocks(app).Select(b => b.Name.Split(',')[0]))}");
            var middle = block.Y + block.Height / 2;
            if (middle >= floor && middle <= ceiling)
            {
                return app.Steady(block);
            }
            Input.BringToFront(app.Mailbox.Hwnd);
            Input.Wheel((int)(grid.X + grid.Width / 2), (int)(grid.Y + grid.Height / 2), middle < floor ? 1 : -1);
            app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(150), cap: TimeSpan.FromMilliseconds(600));
        }
        throw new InvalidOperationException($"the block for '{title}' would not scroll into the timed area");
    }

    /// <summary>Opens the peek of the grid block for <paramref name="title"/> with a real click, and
    /// checks it is that event's: the click is aimed by geometry.</summary>
    private static Element OpenGridEvent(App app, CalendarFlow flow, string title)
    {
        app.CloseDialogs();
        flow.SetShape(Filter.ById("CalendarViewWeek", "MenuItem"));
        Input.Click(RevealBlock(app, title));
        var peek = flow.WaitPeek();
        var named = app.Agent.Find(new Filter { Id = "EventPeekTitle", Under = peek })?.Name ?? "";
        if (!named.StartsWith(title, StringComparison.Ordinal))
        {
            throw new InvalidOperationException($"the click at the block for '{title}' opened the peek of '{named}'");
        }
        return peek;
    }

    /// <summary>Opens the peek's <paramref name="button"/> menu and returns the scope items it offers.</summary>
    private static IReadOnlyList<string> Menu(App app, Element peek, string button)
    {
        var menu = app.Agent.Find(new Filter { Id = button, Under = peek }) ?? throw new InvalidOperationException($"the peek offers no #{button}");
        app.Agent.Invoke(menu);
        IReadOnlyList<string> items = [];
        App.Eventually(
            () => (items = new[] { "EventScopeThis", "EventScopeAll" }.Where(id => app.Agent.Find(Filter.ById(id, "MenuItem")) is not null).ToList()).Count == 2,
            TimeSpan.FromSeconds(5));
        return items;
    }

    /// <summary>How many of the three answer buttons <paramref name="dialog"/> offers.</summary>
    private static int Answers(App app, Element dialog) =>
        new[] { "PrimaryButton", "SecondaryButton", "CloseButton" }
            .Count(id => app.Agent.Find(new Filter { Id = id, Type = "Button", Under = dialog, OnScreen = true }) is not null);

    [HarnessFact]
    public void DeletingOneOccurrenceFromTheGridAsksWhichOccurrencesItMeant() =>
        Case(nameof(DeletingOneOccurrenceFromTheGridAsksWhichOccurrencesItMeant), (app, flow) =>
        {
            var items = Menu(app, OpenGridEvent(app, flow, Repeating), "EventPeekDelete");
            Assert.True(items.Count == 2,
                "Delete in the peek of one occurrence must be a menu of This event and All events. A plain button deletes without saying which, and the whole series is the likely loss.");
            Input.Press(Input.Escape);
        });

    [HarnessFact]
    public void TheSameDeleteFromTheAgendaAsksNothingAboutScope() => Case(nameof(TheSameDeleteFromTheAgendaAsksNothingAboutScope), (app, flow) =>
    {
        // The control: an agenda row lists the series, so there is no single day to name and the
        // ordinary confirmation is correct.
        flow.SetShape(Filter.ById("CalendarViewAgenda", "MenuItem"));
        flow.Press(flow.OpenPeek(Repeating), "EventPeekDelete");
        var question = app.Dialog(Filter.ById("CloseButton", "Button"));
        Assert.True(Answers(app, question) == 2, "an agenda row IS the series, there is no occurrence to name, so the scope question must not be put.");
    });

    [HarnessFact]
    public void EditingOneOccurrenceOpensTheEditorScopedToWhatWasPicked() =>
        Case(nameof(EditingOneOccurrenceOpensTheEditorScopedToWhatWasPicked), (app, flow) =>
        {
            // The same question from the same peek, so a client that wired only the delete passes
            // every case above and fails this one.
            var items = Menu(app, OpenGridEvent(app, flow, Repeating), "EventPeekEdit");
            Assert.True(items.Count == 2,
                "Edit in the peek of one occurrence must be a menu of This event and All events: the whole series must not be rewritten to change one Tuesday.");
            app.Agent.Invoke(app.Agent.Find(Filter.ById("EventScopeThis", "MenuItem"))!);
            var one = flow.WaitEditor();
            Assert.True(app.Agent.Find(new Filter { Id = "EventScopeBanner", Under = one }) is not null,
                "the editor opened on one occurrence does not say so, so Save writes a scope nobody can see");
            Assert.True(app.Agent.Find(new Filter { Id = "EventRepeatFrequency", Under = one }) is null,
                "the editor opened on one occurrence offers the repeat, which belongs to the series");
            app.CloseDialogs();

            Menu(app, OpenGridEvent(app, flow, Repeating), "EventPeekEdit");
            app.Agent.Invoke(app.Agent.Find(Filter.ById("EventScopeAll", "MenuItem"))!);
            var all = flow.WaitEditor();
            Assert.True(app.Agent.Find(new Filter { Id = "EventRepeatFrequency", Under = all }) is not null,
                "the editor opened on the whole series offers no repeat controls");
        });

    [HarnessFact]
    public void TheDetailsEditOnOneOccurrenceAsksWhichOccurrencesItMeant() =>
        Case(nameof(TheDetailsEditOnOneOccurrenceAsksWhichOccurrencesItMeant), (app, flow) =>
        {
            // A dialog cannot hold a menu, so the detail asks with the scope question instead.
            flow.Press(OpenGridEvent(app, flow, Repeating), "EventPeekExpand");
            var detail = app.Dialog(Filter.ById("CloseButton", "Button"));
            app.Agent.Invoke(app.Agent.Find(new Filter { Id = "PrimaryButton", Type = "Button", Under = detail })!);
            var open = new Filter { Type = "Window", Window = app.Mailbox.Hwnd, Has = Filter.ById("CloseButton", "Button") };
            Element? question = null;
            Assert.True(App.Eventually(() => (question = app.Agent.FindAll(open).FirstOrDefault(d => d.Handle != detail.Handle)) is not null, TimeSpan.FromSeconds(15)),
                "the detail's Edit on one occurrence opened the editor without asking which occurrences it meant");
            Assert.True(Answers(app, question!) == 3, "the scope question offers this event, all events and cancel");
        });

    [HarnessFact]
    public void DiscardAsksBeforeLosingWhatWasTypedAndBackingOutKeepsIt() => Case(nameof(DiscardAsksBeforeLosingWhatWasTypedAndBackingOutKeepsIt), (app, flow) =>
    {
        // The editor is discarded at the end, so nothing is written.
        Menu(app, OpenGridEvent(app, flow, Repeating), "EventPeekEdit");
        app.Agent.Invoke(app.Agent.Find(Filter.ById("EventScopeThis", "MenuItem"))!);
        var editor = flow.WaitEditor();
        var typed = $"{Repeating} (edited)";
        var title = app.Agent.Find(new Filter { Id = "EventTitleBox", Under = editor }) ?? throw new InvalidOperationException("the editor has no title field");
        app.Agent.SetText(title, typed);
        flow.Press(editor, "EventDiscard");
        var window = flow.Editors().Single().Hwnd;
        var question = app.Agent.Wait(Filter.ById("EventDiscardConfirm") with { Window = window }, TimeSpan.FromSeconds(10))
            ?? throw new InvalidOperationException("Discard threw a typed change away without asking");
        app.Agent.Invoke(app.Agent.Wait(new Filter { Id = "CloseButton", Type = "Button", Under = question }, TimeSpan.FromSeconds(5))!);
        Assert.True(app.Agent.WaitGone(Filter.ById("EventDiscardConfirm") with { Window = window }, TimeSpan.FromSeconds(5)), "the question did not close");
        Assert.True(flow.Editors().Count == 1, "backing out of the question closed the editor anyway");
        Assert.True(app.Agent.Read(title).Value == typed, "backing out of the question lost what was typed");
    });

    [HarnessFact]
    public void BackingOutOfTheScopeMenuDeletesNothing() => Case(nameof(BackingOutOfTheScopeMenuDeletesNothing), (app, flow) =>
    {
        Menu(app, OpenGridEvent(app, flow, Repeating), "EventPeekDelete");
        Input.Press(Input.Escape);
        app.CloseDialogs();
        flow.SetShape(Filter.ById("CalendarViewWeek", "MenuItem"));
        Assert.True(GridBlock(app, Repeating) is not null,
            $"'{Repeating}' is no longer drawn after backing out of the scope menu. Backing out of a destructive question must write nothing at all.");
    });
}