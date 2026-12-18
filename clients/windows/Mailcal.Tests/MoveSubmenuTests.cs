// The Move submenu as this client draws it (docs/row-actions.md rule 11, docs/folder-pane.md
// rule 24): the core's flat list nested into the tree, each folder's words, path and ids, and what
// a pick sends over the rows the menu was asked about.

using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class MoveSubmenuTests
{
    private static readonly SelectedRow[] Rows =
        [new SelectedRow.Message("acc-1", "m-1"), new SelectedRow.Thread("acc-1", "t-1")];

    private static MoveFolder Folder(
        string key, string? parent = null, FolderRole? role = null, bool destination = true, bool enabled = true,
        params FolderStep[] path) =>
        new(key, key[..1].ToUpperInvariant() + key[1..], role, path, parent, destination, enabled);

    private static readonly FolderStep Projects = new("Projects", null);
    private static readonly FolderStep Clients = new("Clients", null);

    /// <summary>The recent folders, then a tree with a folder on screen that only holds others.</summary>
    private static RowSubmenu Submenu() => new(
    [
        new SubmenuSection([new SubmenuItem.RecentFolder(Folder("acme", "clients", path: [Projects, Clients]))]),
        new SubmenuSection(
        [
            new SubmenuItem.Folder(Folder("inbox", role: FolderRole.Inbox)),
            new SubmenuItem.Folder(Folder("projects", destination: false, enabled: false)),
            new SubmenuItem.Folder(Folder("clients", "projects", path: [Projects])),
            new SubmenuItem.Folder(Folder("acme", "clients", path: [Projects, Clients])),
            new SubmenuItem.Folder(Folder("internal", "projects", enabled: false, path: [Projects])),
        ]),
    ]);

    private static string Words(FolderRole? role, string name) => role is { } known ? $"[{known}]" : name;

    [Fact]
    public void TheRecentFoldersStayFlatAndTheTreeNestsByParentInTheCoresOrder()
    {
        var sections = MoveSubmenuRules.Sections(Submenu());

        Assert.Equal(2, sections.Count);
        var recent = Assert.Single(sections[0]);
        Assert.IsType<SubmenuItem.RecentFolder>(recent.Item);
        Assert.Equal("acme", recent.Folder.Key);
        Assert.Empty(recent.Inside);

        Assert.Equal(["inbox", "projects"], sections[1].Select(entry => entry.Folder.Key).ToList());
        var projects = sections[1][1];
        Assert.Equal(["clients", "internal"], projects.Inside.Select(entry => entry.Folder.Key).ToList());
        Assert.Equal(["acme"], projects.Inside[0].Inside.Select(entry => entry.Folder.Key).ToList());
    }

    [Fact]
    public void AFolderWhoseParentIsNotListedIsDrawnAtTheTopAndALoopEndsTheWalk()
    {
        var orphan = new RowSubmenu([new SubmenuSection([new SubmenuItem.Folder(Folder("acme", "gone"))])]);
        Assert.Equal("acme", Assert.Single(Assert.Single(MoveSubmenuRules.Sections(orphan))).Folder.Key);

        var looped = new RowSubmenu([new SubmenuSection(
            [new SubmenuItem.Folder(Folder("a", "b")), new SubmenuItem.Folder(Folder("b", "a"))])]);
        Assert.Empty(MoveSubmenuRules.Sections(looped));
        Assert.Empty(MoveSubmenuRules.Sections(new RowSubmenu([])));
    }

    [Fact]
    public void AFolderIsNamedAsThePaneNamesItAndReadAloudByItsPath()
    {
        var acme = Folder("acme", "clients", path: [new FolderStep("INBOX", FolderRole.Inbox), Clients]);

        Assert.Equal("Acme", MoveSubmenuRules.Name(acme, Words));
        Assert.Equal("[Inbox] / Clients / Acme", MoveSubmenuRules.Path(acme, Words));
        Assert.Equal("[Inbox]", MoveSubmenuRules.Path(Folder("inbox", role: FolderRole.Inbox), Words));
    }

    [Fact]
    public void ARecentFolderAndATreeFolderCarryIdsOfTheirOwn()
    {
        var sections = MoveSubmenuRules.Sections(Submenu());

        Assert.Equal("MoveMenuRecent_acme", MoveSubmenuRules.AutomationId(sections[0][0]));
        var clients = sections[1][1].Inside[0];
        Assert.Equal("MoveMenu_clients", MoveSubmenuRules.AutomationId(clients));
        Assert.Equal("MoveMenuOpen_clients", MoveSubmenuRules.OpensId(clients));
    }

    [Fact]
    public void APickMovesTheRowsIntoTheFolderInTheirAccountWhereTheCoreSaysItResponds()
    {
        var sections = MoveSubmenuRules.Sections(Submenu());
        var projects = sections[1][1];

        Assert.Equal(new MovePick("acc-1", "acme"), MoveSubmenuRules.Pick(sections[0][0], Rows));
        Assert.Equal(new MovePick("acc-1", "clients"), MoveSubmenuRules.Pick(projects.Inside[0], Rows));
        Assert.Null(MoveSubmenuRules.Pick(projects, Rows));
        Assert.Null(MoveSubmenuRules.Pick(projects.Inside[1], Rows));
        Assert.Null(MoveSubmenuRules.Pick(sections[0][0], []));
    }
}
