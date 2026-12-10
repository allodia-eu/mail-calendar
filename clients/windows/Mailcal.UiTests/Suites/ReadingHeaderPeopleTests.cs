// The people in the reading header (docs/reading-actions.md, "People in the header"), on the
// harness message seeded for them: a Sender who is not the author, fourteen To recipients and a Cc
// line ending in an address no menu acts on.
//
// The harness, because the shapes are the server's headers as the engine parses them, and the
// showcase has none of them.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(HarnessCollection.Name)]
[Trait("Dataset", "harness")]
public sealed class ReadingHeaderPeopleTests(HarnessApp harness)
{
    private const string Folder = "People";
    private const string Subject = "Header people: sender on behalf, long recipient lines";

    // Rule 6: the delegate and the author are each a person with a menu.
    [HarnessFact]
    public void TheDelegateAndTheAuthorAreEachAPerson() => harness.Case(nameof(TheDelegateAndTheAuthorAreEachAPerson), app =>
    {
        Open(app);
        var from = Line(app, "FromPeople");
        Assert.NotNull(Person(app, from, "Dee Assistant"));
        Assert.NotNull(Person(app, from, "Carol Example"));
    });

    // Rule 2: an address the composer would refuse is drawn, as text with no menu.
    [HarnessFact]
    public void AnAddressNoMenuActsOnIsText() => harness.Case(nameof(AnAddressNoMenuActsOnIsText), app =>
    {
        Open(app);
        var cc = Line(app, "CcText");
        Assert.NotNull(app.Agent.Find(new Filter { Under = cc, TextLike = "\"not valid\"@test.local" }));
        Assert.Null(app.Agent.Find(new Filter { Type = "Button", Under = cc, TextLike = "not valid" }));
    });

    // Rule 5: ten are drawn and the rest fold behind one target, which expands the line in place;
    // folded people are not built, and a different message folds the line again.
    [HarnessFact]
    public void MoreExpandsTheLineInPlaceAndAnotherMessageFoldsItAgain() => harness.Case(nameof(MoreExpandsTheLineInPlaceAndAnotherMessageFoldsItAgain), app =>
    {
        Open(app);
        AssertFolded(app);

        app.Agent.Invoke(More(app) ?? throw new InvalidOperationException("the To line has no '+N more' target"));
        Assert.True(App.Eventually(() => Person(app, Line(app, "ToText"), "Person 13") is not null, TimeSpan.FromSeconds(5)),
            "'+4 more' draws the four people it held, on the same line");
        Assert.Null(More(app));

        app.OpenFolder("Inbox");
        app.OpenMessage("Weekend walk");
        Open(app);
        AssertFolded(app);
    });

    private static void Open(App app)
    {
        app.OpenFolder(Folder);
        app.OpenMessage(Subject);
        Assert.True(App.Eventually(() => Person(app, Line(app, "ToText"), "Person 09") is not null, App.Patience),
            "the seeded message's To line is drawn");
    }

    private static void AssertFolded(App app)
    {
        var to = Line(app, "ToText");
        Assert.True(App.Eventually(() => More(app) is not null, TimeSpan.FromSeconds(5)), "a To line of fourteen folds behind '+4 more'");
        Assert.NotNull(Person(app, to, "Person 09"));
        Assert.Null(Person(app, to, "Person 10"));
    }

    private static Element Line(App app, string id) =>
        app.Agent.Find(Filter.ById(id) with { Window = app.Mailbox.Hwnd })
            ?? throw new InvalidOperationException($"the reading header has no #{id}");

    private static Element? Person(App app, Element line, string name) =>
        app.Agent.Find(new Filter { Type = "Button", Under = line, TextLike = name });

    private static Element? More(App app) =>
        app.Agent.Find(new Filter { Type = "Button", Under = Line(app, "ToText"), TextLike = "4 more" });
}
