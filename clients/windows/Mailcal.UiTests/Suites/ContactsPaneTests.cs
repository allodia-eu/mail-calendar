// The contacts pane beside the list (docs/contacts-pane.md), on the showcase, whose seed gives each
// of its two accounts one address book with people the other lacks. Mailcal.Tests holds the list's
// states and the chosen-book reading; what only the running app can say is whether the pane reaches
// the screen in the folder tree's place, whether choosing a book narrows the list and titles it, and
// whether All contacts and Mail lead back. The cases leave every contact listed, on mail.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(ShowcaseCollection.Name)]
[Trait("Dataset", "showcase")]
public sealed class ContactsPaneTests(ShowcaseApp showcase)
{
    private void Case(string name, Action<App> body) => showcase.Case(name, body, Leave);

    // No search, every contact again, then mail, which the next suite on this launch expects.
    private static void Leave(App app)
    {
        if (app.Agent.Find(Filter.ById("ContactsSearch", "Edit") with { OnScreen = true }) is { } search)
        {
            app.Agent.SetText(search, string.Empty);
        }
        if (app.Agent.Find(Filter.ById("ContactsPaneAll") with { OnScreen = true }) is { } all)
        {
            app.Agent.Select(all);
        }
        if (app.Agent.Find(Filter.ById("NavMail")) is { } mail)
        {
            app.Agent.Invoke(mail);
        }
    }

    private static Element ShowContacts(App app)
    {
        app.Agent.Invoke(app.Agent.Find(Filter.ById("NavContacts")) ?? throw new InvalidOperationException("no Contacts destination"));
        return app.Agent.Wait(Filter.ById("ContactsPane") with { OnScreen = true }, App.Patience)
            ?? throw new InvalidOperationException("no contacts pane within 30 s of contacts coming up (docs/contacts-pane.md, rule 1)");
    }

    private static List<Element> Books(App app) =>
        [.. app.Agent.FindAll(new Filter { OnScreen = true }).Where(e => e.Id.StartsWith("ContactsPaneBook_", StringComparison.Ordinal))];

    /// <summary>The showcase's books, once its first contacts snapshot has drawn them: the pane is
    /// on screen before that, empty, and a count read then is zero, as a loop over it is nothing.</summary>
    private static List<Element> ListedBooks(App app)
    {
        List<Element> books = [];
        Assert.True(App.Eventually(() => (books = Books(app)).Count >= 2, App.Patience),
            "the showcase's two accounts each have an address book, and the pane lists fewer than two");
        return books;
    }

    private static int People(App app)
    {
        var list = app.Agent.Wait(Filter.ById("ContactsList") with { OnScreen = true }, App.Patience)
            ?? throw new InvalidOperationException("no contacts list on screen");
        return app.Agent.FindAll(new Filter { Type = "ListItem", Under = list }).Count;
    }

    private static string Title(App app) =>
        (app.Agent.Find(Filter.ById("ContactsListTitle")) ?? throw new InvalidOperationException("no contacts list title")).Name;

    // Rule 1: the address books take the folder tree's place; Mail brings the tree back.
    [OfflineFact]
    public void TheTreeStepsAsideForTheAddressBooks() => Case(nameof(TheTreeStepsAsideForTheAddressBooks), app =>
    {
        var pane = ShowContacts(app);
        Assert.Equal(Catalog.English("contacts_pane_address_books"), pane.Name);
        foreach (var row in CalendarPaneTests.TreeRows(app))
        {
            Assert.True(app.Agent.WaitGone(row, TimeSpan.FromSeconds(5)), $"'{row.Name}' of the folder tree is on screen beside the contacts pane");
        }
        var all = app.Agent.Find(Filter.ById("ContactsPaneAll")) ?? throw new InvalidOperationException("no All contacts row");
        Assert.True(app.Agent.Read(all).Selected, "All contacts is not lit while the list holds every contact (rule 5)");
        ListedBooks(app);

        app.Agent.Invoke(app.Agent.Find(Filter.ById("NavMail")) ?? throw new InvalidOperationException("no Mail destination beside the contacts pane"));
        foreach (var row in CalendarPaneTests.TreeRows(app))
        {
            Assert.True(app.Agent.Wait(row, TimeSpan.FromSeconds(10)) is not null, $"'{row.Name}' did not come back with mail");
        }
    });

    // Rules 5 and 10: choosing a book narrows the list in the core, lights the row, titles the list
    // with the book's name; All contacts widens it again and gives the list back its own title.
    [OfflineFact]
    public void ChoosingABookNarrowsTheListAndTitlesItWithTheBook() => Case(nameof(ChoosingABookNarrowsTheListAndTitlesItWithTheBook), app =>
    {
        ShowContacts(app);
        var ids = ListedBooks(app).Select(b => b.Id).ToList();
        var everyone = People(app);
        Assert.Equal(Catalog.English("contacts_title"), Title(app));
        // By id: every pull redraws the pane, so an element found before a choice is gone after it.
        foreach (var id in ids)
        {
            app.Agent.Select(app.Agent.Find(Filter.ById(id)) ?? throw new InvalidOperationException($"no {id}"));
            Assert.True(app.Agent.Settle(), $"the list did not settle after choosing {id}");
            // Read after the core's answer redrew the pane: a radio button lights on its own when
            // chosen, so only the redrawn row says the core marked it.
            var book = app.Agent.Find(Filter.ById(id)) ?? throw new InvalidOperationException($"{id} left the pane once chosen");
            Assert.True(app.Agent.Read(book).Selected, $"{id} is not lit after choosing it");
            var all = app.Agent.Find(Filter.ById("ContactsPaneAll")) ?? throw new InvalidOperationException("no All contacts row");
            Assert.False(app.Agent.Read(all).Selected, "All contacts stays lit beside a chosen address book");
            // The row is named "{book}, {account}" (rule 10); the list is titled with the book alone.
            var title = Title(app);
            Assert.StartsWith(title + ", ", book.Name, StringComparison.Ordinal);
            var narrowed = People(app);
            Assert.True(narrowed > 0 && narrowed < everyone,
                $"{id} lists {narrowed} of {everyone} people: choosing a book did not narrow the list to it");
        }

        app.Agent.Select(app.Agent.Find(Filter.ById("ContactsPaneAll")) ?? throw new InvalidOperationException("no All contacts row"));
        Assert.True(app.Agent.Settle(), "the list did not settle after choosing All contacts");
        Assert.Equal(Catalog.English("contacts_title"), Title(app));
        Assert.Equal(everyone, People(app));
    });

    // Rule 6: a search inside one book that finds nobody offers every contact, keeping the search.
    [OfflineFact]
    public void ASearchThatFindsNobodyInABookOffersEveryContact() => Case(nameof(ASearchThatFindsNobodyInABookOffersEveryContact), app =>
    {
        const string Nobody = "zzzznobodyhasthisname";
        ShowContacts(app);
        app.Agent.Select(ListedBooks(app)[0]);
        Assert.True(app.Agent.Settle(), "the list did not settle after choosing a book");
        var search = app.Agent.Find(Filter.ById("ContactsSearch", "Edit")) ?? throw new InvalidOperationException("no contacts search field");
        app.Agent.SetText(search, Nobody);
        var everywhere = app.Agent.Wait(Filter.ById("ContactsSearchEverywhere", "Button") with { OnScreen = true }, App.Patience)
            ?? throw new InvalidOperationException("a search that found nobody in the chosen book offers no way to search every contact");
        Assert.Equal(Catalog.English("contacts_search_everywhere"), everywhere.Name);

        app.Agent.Invoke(everywhere);
        Assert.True(app.Agent.Settle(), "the list did not settle after searching every contact");
        var all = app.Agent.Find(Filter.ById("ContactsPaneAll")) ?? throw new InvalidOperationException("no All contacts row");
        Assert.True(app.Agent.Read(all).Selected, "Search all contacts did not choose All contacts");
        Assert.Equal(Nobody, app.Agent.Read(app.Agent.Find(Filter.ById("ContactsSearch", "Edit"))!).Value);
        Assert.True(app.Agent.WaitGone(Filter.ById("ContactsSearchEverywhere", "Button") with { OnScreen = true }, TimeSpan.FromSeconds(5)),
            "the whole list still offers to search every contact");
    });
}
