// The store's meeting screenshot (docs/store-screenshots.md): on a desktop, the design sync open in
// the peek beside its block, as a click opens it, with Join, Edit and Delete. The detail dialog is
// what the screen showed before, and the bare week is what a peek the capture cannot see leaves.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

/// <summary>The showcase opened on its meeting screen.</summary>
public sealed class MeetingShowcaseApp : ShowcaseApp
{
    protected override IReadOnlyDictionary<string, string> Env { get; } =
        new Dictionary<string, string> { ["MAILCAL_SHOWCASE_SCREEN"] = "meeting" };
}

[Trait("Dataset", "showcase")]
public sealed class MeetingShowcaseTests(MeetingShowcaseApp showcase) : IClassFixture<MeetingShowcaseApp>
{
    // The showcase's own title for the core's showcase_meeting, in English.
    private const string Meeting = "Design sync";

    // How far the peek may sit from its block: the flyout's margin, never a column away.
    private const double GapDip = 40;

    [OfflineFact]
    public void TheMeetingOpensInThePeekBesideItsBlockWithJoinEditAndDelete() => showcase.Case(nameof(TheMeetingOpensInThePeekBesideItsBlockWithJoinEditAndDelete), app =>
    {
        var peek = app.Agent.Wait(Filter.ById("EventPeek") with { OnScreen = true }, App.Patience)
            ?? throw new InvalidOperationException("no peek opened on the meeting screen");
        Assert.True(app.Agent.Find(new Filter { Id = "EventPeekTitle", Under = peek }) is { Name: Meeting },
            $"the peek is not the showcase meeting's: it should be titled '{Meeting}'");
        Assert.True(app.Agent.FindAll(new Filter { Type = "Button", Under = peek }).Any(e => e.Id.StartsWith("EventJoin", StringComparison.Ordinal)),
            "the peek offers no Join");
        foreach (var id in new[] { "EventPeekEdit", "EventPeekDelete" })
        {
            Assert.True(app.Agent.Find(new Filter { Id = id, Under = peek }) is not null, $"the peek offers no #{id}");
        }
        Assert.Null(app.Agent.Find(Filter.ById("CloseButton", "Button")));

        var grid = app.Agent.Wait(Filter.ById("CalendarGrid") with { OnScreen = true }, App.Patience)
            ?? throw new InvalidOperationException("no CalendarGrid under the peek");
        var block = app.Agent.FindAll(new Filter { Under = grid })
            .FirstOrDefault(e => e.Class == "CalendarItem" && e.Name.Contains(Meeting, StringComparison.Ordinal))
            ?? throw new InvalidOperationException($"the week draws no '{Meeting}' block");
        AssertBeside(app.Steady(peek), block);
    }, reset: false); // A reset closes flyouts, and the peek is what this case is about.

    /// <summary>The peek opens beside the block it is about (docs/event-editor.md): next to it,
    /// never over it.</summary>
    internal static void AssertBeside(Element peek, Element block)
    {
        var gap = GapDip * Input.Scale(block.Window);
        var overlaps = peek.X < block.X + block.Width && block.X < peek.X + peek.Width
            && peek.Y < block.Y + block.Height && block.Y < peek.Y + peek.Height;
        var near = peek.X - gap < block.X + block.Width && block.X - gap < peek.X + peek.Width
            && peek.Y - gap < block.Y + block.Height && block.Y - gap < peek.Y + peek.Height;
        Assert.False(overlaps, $"the peek ({peek.X},{peek.Y} {peek.Width}x{peek.Height}) covers its block ({block.X},{block.Y} {block.Width}x{block.Height})");
        Assert.True(near, $"the peek ({peek.X},{peek.Y} {peek.Width}x{peek.Height}) is not beside its block ({block.X},{block.Y} {block.Width}x{block.Height})");
    }
}
