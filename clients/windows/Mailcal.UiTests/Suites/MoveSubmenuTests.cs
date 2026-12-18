// The Move submenu of a message's row menu (docs/row-actions.md rule 11, docs/folder-pane.md
// rule 24, docs/list-selection.md rule 12).
//
// WHY HERE. Which folders the submenu holds and which respond is the core's, and how this client
// nests and names them is MoveSubmenuRules', both pinned without a window; but the items are drawn
// by the flyout's Opening handler and the move run by their Click, and neither is linked into
// Mailcal.Tests: an unwired handler leaves the submenu empty, or present and inert, with every unit
// test green. The harness moves the message on a real server and the list shows it.
//
// The seed's "Filed under Projects" travels to the Inbox and back, in the order written, so the
// suite leaves the mailbox as it found it.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(ImapHarnessCollection.Name)]
[Trait("Dataset", "harness")]
public sealed class MoveSubmenuTests(ImapHarnessApp harness)
{
    private const string Subject = "Filed under Projects";
    private const string Pick = "MoveMenu_";
    private const string Opens = "MoveMenuOpen_";
    private const string Recent = "MoveMenuRecent_";

    private static readonly TimeSpan Wait = TimeSpan.FromSeconds(10);
    private static readonly string Inbox = Catalog.English("folder_inbox");

    private void Case(string name, Action<App, FolderFlow> body) =>
        harness.Case(name, app => body(app, new FolderFlow(app)), app =>
        {
            CloseMenus(app);
            app.CloseDialogs();
        });

    /// <summary>Opens the fixture's row menu and its Move submenu.</summary>
    private static void OpenMove(App app)
    {
        app.ShowMailbox();
        Input.Click(app.RowTitled(Subject), right: true);
        var item = app.Agent.Wait(Filter.ById("RowMenuMoveToFolder", "MenuItem") with { Window = app.Mailbox.Hwnd }, Wait)
            ?? throw new InvalidOperationException("the row menu offers no Move");
        // A submenu's title carries no ellipsis (rule 11).
        Assert.Equal(Catalog.English("action_move"), item.Name);
        app.Agent.Expand(item);
    }

    /// <summary>The menu items on screen whose id starts with <paramref name="kind"/>, each read
    /// aloud by its folder's path.</summary>
    private static List<Element> Items(App app, string kind) =>
        app.Agent.FindAll(new Filter { Type = "MenuItem", Window = app.Mailbox.Hwnd, OnScreen = true })
            .Where(item => item.Id.StartsWith(kind, StringComparison.Ordinal) && !(kind == Pick && item.Id.StartsWith(Opens, StringComparison.Ordinal)))
            .ToList();

    private static Element Item(App app, string kind, string path)
    {
        Element? found = null;
        App.Eventually(() => (found = Items(app, kind).FirstOrDefault(item => item.Name == path)) is not null, Wait);
        return found ?? throw new InvalidOperationException(
            $"no {kind}… item reads '{path}'; on screen: {string.Join(" | ", Items(app, "MoveMenu").Select(item => $"#{item.Id} '{item.Name}'"))}");
    }

    /// <summary>Opens the submenu of the folder <paramref name="path"/> names and waits for what is
    /// inside it. A submenu still opening drops an Expand sent to an item in it, so one that has
    /// shown nothing is asked again, by Expand and then by the key a person would press.</summary>
    private static void Open(App app, string path)
    {
        bool Shown() => Items(app, "MoveMenu").Any(item =>
            item.Name.StartsWith(path + " / ", StringComparison.Ordinal) || (item.Name == path && item.Id.StartsWith(Pick, StringComparison.Ordinal)));
        var tries = 0;
        Assert.True(App.Eventually(() =>
        {
            if (Shown())
            {
                return true;
            }
            var holder = Item(app, Opens, path);
            if (tries++ % 2 == 0)
            {
                app.Agent.Expand(holder);
            }
            else
            {
                app.Agent.Focus(holder);
                Input.Press(Input.Right);
            }
            app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(300));
            return Shown();
        }, Wait), $"'{path}' opens the folders inside it");
    }

    /// <summary>Opens the folders <paramref name="path"/> sits in, then picks it: itself first in
    /// its own submenu where it holds others.</summary>
    private static void Choose(App app, string path)
    {
        var steps = path.Split(" / ");
        for (var depth = 1; depth < steps.Length; depth++)
        {
            Open(app, string.Join(" / ", steps[..depth]));
        }
        Element? entry = null;
        App.Eventually(() => (entry = Items(app, Pick).Concat(Items(app, Opens)).FirstOrDefault(item => item.Name == path)) is not null, Wait);
        if (entry?.Id.StartsWith(Opens, StringComparison.Ordinal) == true)
        {
            Open(app, path);
        }
        app.Agent.Invoke(Item(app, Pick, path));
    }

    private static void CloseMenus(App app)
    {
        for (var left = 0; left < 5 && app.Agent.Find(Filter.ById("RowMenuMoveToFolder") with { Window = app.Mailbox.Hwnd, OnScreen = true }) is not null; left++)
        {
            Input.BringToFront(app.Mailbox.Hwnd);
            Input.Press(Input.Escape);
            app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(200));
        }
    }

    [HarnessFact]
    public void TheSubmenuNestsTheTreeOfferingTheFoldersThatTakeMailAndNotTheOneOnScreen() =>
        Case(nameof(TheSubmenuNestsTheTreeOfferingTheFoldersThatTakeMailAndNotTheOneOnScreen), (app, folders) =>
        {
            folders.OpenAndSync("Projects");
            if (!folders.WaitRow(Subject))
            {
                throw new InvalidOperationException($"Projects does not show '{Subject}'; was the harness reseeded?");
            }
            OpenMove(app);
            Assert.True(Item(app, Pick, Inbox).Enabled, "the Inbox is offered");
            // The folder on screen is no destination, but holds one, so it opens what is inside it
            // and offers no pick of its own (rule 24).
            Open(app, "Projects");
            Open(app, "Projects / Clients");
            Assert.True(Item(app, Pick, "Projects / Clients").Enabled, "Clients, holding Acme, offers itself first");
            Assert.True(Item(app, Pick, "Projects / Clients / Acme").Enabled, "and Acme inside it");
            var picks = Items(app, Pick).Select(item => item.Name).ToList();
            var offered = picks.Concat(Items(app, Opens).Select(item => item.Name)).ToList();
            CloseMenus(app);
            Assert.DoesNotContain("Projects", picks);
            // Both are in the pane, so leaving them out of the submenu is the rule and not the seed.
            foreach (var key in new[] { "folder_junk", "folder_drafts" })
            {
                var folder = Catalog.English(key);
                folders.Row(folder);
                Assert.False(offered.Contains(folder), $"{folder} takes no move (rule 24); offered: {string.Join(" | ", offered)}");
            }
        });

    [HarnessFact]
    public void MovedToTheInboxItLeavesProjectsAndArrivesThere() => Case(nameof(MovedToTheInboxItLeavesProjectsAndArrivesThere), (app, folders) =>
    {
        folders.OpenAndSync("Projects");
        if (!folders.WaitRow(Subject))
        {
            throw new InvalidOperationException($"Projects does not show '{Subject}'");
        }
        OpenMove(app);
        Choose(app, Inbox);
        Assert.True(folders.WaitRow(Subject, absent: true), "the message left the folder it was moved from");
        folders.OpenAndSync(Inbox);
        Assert.True(folders.WaitRow(Subject), "and the Inbox shows it");
    });

    [HarnessFact]
    public void MovedBackToProjectsItReturnsThereAndTheInboxHeadsTheRecentFolders() =>
        Case(nameof(MovedBackToProjectsItReturnsThereAndTheInboxHeadsTheRecentFolders), (app, folders) =>
        {
            folders.OpenAndSync(Inbox);
            if (!folders.WaitRow(Subject))
            {
                throw new InvalidOperationException($"the Inbox does not show '{Subject}'; the case before this one did not land");
            }
            OpenMove(app);
            Choose(app, "Projects");
            Assert.True(folders.WaitRow(Subject, absent: true), "the message left the Inbox");
            folders.OpenAndSync("Projects");
            Assert.True(folders.WaitRow(Subject), "and Projects holds it again");
            // Projects, the newest, is on screen and left out, so the Inbox heads the recent folders.
            OpenMove(app);
            Assert.True(App.Eventually(() => Items(app, Recent).Count > 0, Wait), "the submenu lists recent folders");
            var first = Items(app, Recent)[0];
            Assert.Equal(Inbox, first.Name);
            Assert.True(first.Enabled, "and a move there takes the message");
        });
}
