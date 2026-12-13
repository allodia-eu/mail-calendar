// The mail list's filter and sort menu and its chip (docs/list-view.md, rules 2 to 4).
//
// WHY HERE AND NOT IN `Mailcal.Tests`. What each item says and sends is pinned there
// (ListViewChoicesTests); what only a running app shows is the wiring: the header's button opening
// the core's menu, a pick reaching the core, the chip the next snapshot raises, and its one press.
//
// THE FIXTURE is the en showcase seed (crates/mailcal-bindings/src/showcase_data/en.rs): the
// unified inbox holds an unread message and a read one, and the first account's Sent only read
// mail. If a case stops finding either, check that seed before assuming the app broke.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(ShowcaseCollection.Name)]
[Trait("Dataset", "showcase")]
public sealed class ListViewMenuTests(ShowcaseApp showcase)
{
    private const string UnreadTitle = "Welcome to Allodia Mail";
    private const string ReadTitle = "Your June usage report";

    private const string Account = "eva.jansen@example.com";

    private static readonly string Unread = Catalog.English("list_filter_unread");

    private static Filter Chip(App app) => Filter.ById("ListFilterChip", "Button") with { Window = app.Mailbox.Hwnd, OnScreen = true };

    private static bool Listed(App app, string title) =>
        app.Rows().Any(row => row.Name.Contains(title, StringComparison.Ordinal));

    /// <summary>Opens the menu and presses <paramref name="label"/>. A <c>RadioMenuFlyoutItem</c>
    /// offers UI Automation a toggle and nothing to invoke, so the press is one toggle, as
    /// Narrator's is; an item already checked is pressed too, not skipped.</summary>
    private static void Pick(App app, string label)
    {
        var button = Filter.ById("ListViewMenu", "Button") with { Window = app.Mailbox.Hwnd };
        Assert.True(app.Agent.Wait(button, App.Patience) is not null, "the list header draws no filter and sort button (docs/list-view.md, rule 1)");
        Element? item = null;
        var menuItem = new Filter { Type = "MenuItem", Name = label };
        Assert.True(app.Open(() => app.Agent.Find(button), () => (item = app.Agent.Find(menuItem)) is not null),
            $"the filter and sort menu offers no '{label}' (docs/list-view.md, rule 2)");
        app.Agent.Toggle(item!);
        app.Agent.WaitGone(menuItem, TimeSpan.FromSeconds(5));
    }

    [OfflineFact]
    public void PickingUnreadShowsAChipThatClearsItInOnePress() => showcase.Case(nameof(PickingUnreadShowsAChipThatClearsItInOnePress), app =>
    {
        app.RowsList();
        Assert.True(Listed(app, ReadTitle), $"the unified inbox does not list '{ReadTitle}' before any filter; did the showcase seed change?");
        Assert.Null(app.Agent.Find(Chip(app)));

        var button = Filter.ById("ListViewMenu", "Button") with { Window = app.Mailbox.Hwnd };
        Assert.True(app.Agent.Wait(button, App.Patience) is not null, "the list header draws no filter and sort button (docs/list-view.md, rule 1)");
        Assert.True(app.Open(() => app.Agent.Find(button), () => app.Agent.Find(new Filter { Type = "MenuItem", Name = Unread }) is not null),
            $"the filter and sort menu offers no '{Unread}' (docs/list-view.md, rule 2)");
        foreach (var key in new[] { "list_view_filter_by", "list_view_sort_by", "list_sort_from", "list_order_newest_on_top" })
        {
            Assert.True(app.Agent.Find(new Filter { Type = "MenuItem", Name = Catalog.English(key) }) is not null,
                $"the menu lacks '{Catalog.English(key)}' (docs/list-view.md, rule 2)");
        }
        Pick(app, Unread);

        var chip = app.Agent.Wait(Chip(app), App.Patience)
            ?? throw new InvalidOperationException("no chip stands beside the button once Unread is in force (docs/list-view.md, rule 4)");
        Assert.Equal(Unread, chip.Name);
        Assert.True(App.Eventually(() => !Listed(app, ReadTitle), App.Patience),
            $"'{ReadTitle}' is read and still listed under the Unread filter");
        Assert.True(Listed(app, UnreadTitle), $"'{UnreadTitle}' is unread and the filter took it away");

        app.Agent.Invoke(chip);
        Assert.True(app.Agent.WaitGone(Chip(app), App.Patience), "one press on the chip left the filter in force (docs/list-view.md, rule 4)");
        Assert.True(App.Eventually(() => Listed(app, ReadTitle), App.Patience),
            $"'{ReadTitle}' did not come back once the chip cleared the filter");
    },
    ClearAnyFilter);

    [OfflineFact]
    public void PickingTheCheckedFilterAgainClearsIt() => showcase.Case(nameof(PickingTheCheckedFilterAgainClearsIt), app =>
    {
        app.RowsList();
        Pick(app, Unread);
        Assert.True(app.Agent.Wait(Chip(app), App.Patience) is not null, "no chip stands beside the button once Unread is in force (docs/list-view.md, rule 4)");
        Assert.True(App.Eventually(() => !Listed(app, ReadTitle), App.Patience),
            $"'{ReadTitle}' is read and still listed under the Unread filter");

        Pick(app, Unread);
        Assert.True(app.Agent.WaitGone(Chip(app), App.Patience), "choosing the checked filter left it in force (docs/list-view.md, rule 3)");
        Assert.True(App.Eventually(() => Listed(app, ReadTitle), App.Patience),
            $"'{ReadTitle}' did not come back once choosing Unread again cleared the filter");
    },
    ClearAnyFilter);

    [OfflineFact]
    public void AListTheFilterEmptiedSaysSoAndClearsIt() => showcase.Case(nameof(AListTheFilterEmptiedSaysSoAndClearsIt), app =>
    {
        OpenSent(app);
        Pick(app, Unread);

        var said = Catalog.English("list_empty_unread");
        Assert.True(app.Agent.Wait(Filter.ById("EmptyMailboxText") with { Name = said, OnScreen = true }, App.Patience) is not null,
            $"Sent holds only read mail, and under Unread its list does not say '{said}' (docs/list-view.md, rule 10)");
        Assert.Null(app.Agent.Find(Filter.ById("EmptyMailboxChange") with { OnScreen = true }));
        var clear = app.Agent.Wait(Filter.ById("EmptyMailboxClearFilter", "Button") with { OnScreen = true }, App.Patience)
            ?? throw new InvalidOperationException("the list the filter emptied offers no way to clear it (docs/list-view.md, rule 10)");

        app.Agent.Invoke(clear);
        Assert.True(app.Agent.WaitGone(Chip(app), App.Patience), "Clear filter left the filter in force");
        Assert.True(App.Eventually(() => app.Agent.Find(Filter.ById("EmptyMailbox") with { OnScreen = true }) is null && app.Rows().Count > 0, App.Patience),
            "Sent's rows did not come back once the filter was cleared");
    },
    app =>
    {
        ClearAnyFilter(app);
        // The suites after this one read the unified inbox, where a launch starts.
        if (app.UnifiedInboxRow() is { } inbox)
        {
            app.Agent.Invoke(inbox);
            app.Agent.Wait(Filter.ById("MailboxHeader") with { Name = Catalog.English("folder_inbox") }, App.Patience);
            app.Agent.Settle();
        }
    });

    /// <summary>The first account's Sent, through its row in the pane.</summary>
    private static void OpenSent(App app)
    {
        app.ShowMail();
        var account = app.Agent.Wait(Filter.Named(Account, "ListItem") with { Window = app.Mailbox.Hwnd }, App.Patience)
            ?? throw new InvalidOperationException($"the pane has no row for {Account}; did the showcase seed change?");
        app.Agent.Expand(account);
        var sent = Catalog.English("folder_sent");
        var row = app.Agent.Wait(Filter.Named(sent, "ListItem") with { Under = account }, App.Patience)
            ?? throw new InvalidOperationException($"{Account} shows no {sent} row");
        app.Agent.Invoke(row);
        if (app.Agent.Wait(Filter.ById("MailboxHeader") with { Name = sent }, App.Patience) is null)
        {
            throw new InvalidOperationException($"the list never became {sent}");
        }
        app.Agent.Settle();
    }

    /// <summary>Leaves no filter for the next case: a showcase launch is shared.</summary>
    private static void ClearAnyFilter(App app)
    {
        if (app.Agent.Find(Chip(app)) is { } chip)
        {
            app.Agent.Invoke(chip);
            app.Agent.WaitGone(Chip(app), App.Patience);
        }
    }
}
