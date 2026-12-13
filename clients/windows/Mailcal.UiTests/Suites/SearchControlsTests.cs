// The controls around the caption's search field (docs/search.md, rules 4, 6, 11 to 13): the scope
// menu at its start, the recent searches under it and the search form at its end.
//
// WHY HERE AND NOT IN `Mailcal.Tests`. Which intent a change in the field asks for is pinned there
// (SearchFieldTests); what only a running app shows is the wiring: the menu drawn from the core's
// scopes, a pick renaming the button, a submitted search coming back under the empty field, a
// removal taking it away with the caret still in the field, and the form reading the field and
// writing it back.
//
// THE FIXTURE is the en showcase seed: "rollback" matches one conversation (SearchTests says which).

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(ShowcaseCollection.Name)]
[Trait("Dataset", "showcase")]
public sealed class SearchControlsTests(ShowcaseApp showcase)
{
    private const string Query = "rollback";

    private static readonly string CurrentFolder = Catalog.English("search_scope_current_folder");
    private static readonly string AllMailboxes = Catalog.English("search_scope_all_mailboxes");

    private static Element Box(App app) =>
        app.Agent.Find(Filter.ById("TextBox", "Edit") with { Window = app.Mailbox.Hwnd }) ?? throw new InvalidOperationException("no search field");

    private static Element ScopeButton(App app) =>
        app.Agent.Wait(Filter.ById("SearchScopeMenu", "Button") with { Window = app.Mailbox.Hwnd }, App.Patience)
        ?? throw new InvalidOperationException("no scope menu at the start of the search field (docs/search.md, rule 4)");

    private static Filter Recent(string query) => new() { Type = "ListItem", Name = query };

    private static void Clear(App app)
    {
        app.Agent.SetText(Box(app), "");
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(500), floor: TimeSpan.FromMilliseconds(500), cap: TimeSpan.FromSeconds(5));
    }

    /// <summary>Opens the scope menu and toggles <paramref name="label"/>, the press a
    /// <c>RadioMenuFlyoutItem</c> offers UI Automation.</summary>
    private static void PickScope(App app, string label)
    {
        Element? item = null;
        var menuItem = new Filter { Type = "MenuItem", Name = label };
        Assert.True(app.Open(() => ScopeButton(app), () => (item = app.Agent.Find(menuItem)) is not null),
            $"the scope menu offers no '{label}' (docs/search.md, rule 4)");
        app.Agent.Toggle(item!);
        app.Agent.WaitGone(menuItem, TimeSpan.FromSeconds(5));
    }

    [OfflineFact]
    public void TheScopeMenuOffersTheCoresScopesAndAPickRenamesItsButton() => showcase.Case(nameof(TheScopeMenuOffersTheCoresScopesAndAPickRenamesItsButton), app =>
    {
        // The unified view offers no Current mailbox, which is All mailboxes there.
        Assert.Equal(AllMailboxes, ScopeButton(app).Name);
        PickScope(app, CurrentFolder);
        Assert.True(App.Eventually(() => ScopeButton(app).Name == CurrentFolder, App.Patience),
            $"picking '{CurrentFolder}' left the button reading '{ScopeButton(app).Name}'");
    },
    app => PickScope(app, AllMailboxes));

    [OfflineFact]
    public void ASubmittedSearchComesBackUnderTheEmptyFieldAndCanBeRemoved() => showcase.Case(nameof(ASubmittedSearchComesBackUnderTheEmptyFieldAndCanBeRemoved), app =>
    {
        app.TypeInto(Box(app), Query);
        Input.Press(Input.Enter);
        Assert.True(App.Eventually(() => app.Rows().Count == 1, TimeSpan.FromSeconds(30)), $"'{Query}' found no single conversation");

        Clear(app);
        app.ClickToType(Box(app));
        var item = app.Agent.Wait(Recent(Query), App.Patience)
            ?? throw new InvalidOperationException($"the empty, focused field does not offer '{Query}', which Enter submitted (docs/search.md, rule 11)");

        // Typing puts the list away, and emptying the field brings it back.
        Input.Type("x");
        Assert.True(app.Agent.WaitGone(Recent(Query), App.Patience), "typing left the recent searches over the field");
        Input.Press(Backspace);
        item = app.Agent.Wait(Recent(Query), App.Patience)
            ?? throw new InvalidOperationException("emptying the field by hand did not offer the recent searches again");

        var forget = app.Agent.Find(Filter.ById("SearchRecentForget", "Button") with { Under = item })
            ?? throw new InvalidOperationException($"'{Query}' carries no remove button (docs/search.md, rule 12)");
        // At the button's point, with the mailbox in front rather than the list's own window: raising
        // the list's popup window first takes the focus out of the field, which shuts the list.
        Input.BringToFront(app.Mailbox.Hwnd);
        Input.ClickAt((int)(forget.X + forget.Width / 2), (int)(forget.Y + forget.Height / 2));
        Assert.True(app.Agent.WaitGone(Recent(Query), App.Patience), $"'{Query}' is still listed after its remove button was pressed");
        Assert.True(App.Eventually(() => app.Agent.Read(Box(app)).Focused, App.Patience),
            "removing a recent search took the caret out of the field");
    },
    Clear);

    [OfflineFact]
    public void TheFormOpensOnTheFieldAndWritesItsFieldsBackAsAQuery() => showcase.Case(nameof(TheFormOpensOnTheFieldAndWritesItsFieldsBackAsAQuery), app =>
    {
        app.Agent.SetText(Box(app), "from:eva " + Query);
        var options = app.Agent.Wait(Filter.ById("SearchOptions", "Button") with { Window = app.Mailbox.Hwnd }, App.Patience)
            ?? throw new InvalidOperationException("no search form button at the end of the field (docs/search.md, rule 13)");
        app.Agent.Invoke(options);
        var from = app.Agent.Wait(Filter.ById("SearchFormFrom", "Edit"), App.Patience)
            ?? throw new InvalidOperationException("the search form did not open");
        Assert.Equal("eva", app.Agent.Read(from).Value);
        Assert.Equal(Query, app.Agent.Read(app.Agent.Find(Filter.ById("SearchFormKeywords", "Edit"))!).Value);

        app.Agent.SetText(app.Agent.Find(Filter.ById("SearchFormSubject", "Edit"))!, "launch");
        app.Agent.Invoke(app.Agent.Find(Filter.ById("SearchFormSearch", "Button"))!);

        Assert.True(app.Agent.WaitGone(Filter.ById("SearchFormFrom", "Edit"), App.Patience), "Search left the form open");
        string Field() => app.Agent.Read(Box(app)).Value ?? string.Empty;
        Assert.True(App.Eventually(() => Field().Contains("subject:launch", StringComparison.Ordinal), App.Patience),
            $"the field reads '{Field()}', not the form's query");
        Assert.Contains("from:eva", Field(), StringComparison.Ordinal);
        Assert.Contains(Query, Field(), StringComparison.Ordinal);
    },
    Clear);

    private const ushort Backspace = 0x08;
}
