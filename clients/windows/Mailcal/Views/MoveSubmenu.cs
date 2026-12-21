// The Move submenu of the row menu and the command bar (docs/row-actions.md rule 11,
// docs/folder-pane.md rule 24), drawn as the core built it: the folders the account's mail last went
// to, then its tree, a folder holding others opening them with itself first. Each folder is named
// and drawn as the pane draws it; its accessible name is its path. What is offered and what responds
// is the core's (MoveSubmenuRules); this file draws it and sends the pick.

using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

internal static class MoveSubmenu
{
    /// <summary>The row menu's item: <paramref name="submenu"/> nested under the item's own words.</summary>
    internal static MenuFlyoutSubItem SubItem(
        string title, string glyph, string automationId, bool enabled,
        RowSubmenu submenu, MailboxModel model, SelectedRow[] rows)
    {
        var item = new MenuFlyoutSubItem { Text = title, Icon = new FontIcon { Glyph = glyph }, IsEnabled = enabled };
        AutomationProperties.SetAutomationId(item, automationId);
        Fill(item.Items, submenu, model, rows);
        return item;
    }

    /// <summary>Draws <paramref name="submenu"/> into <paramref name="items"/>, a separator between
    /// its sections; a pick moves <paramref name="rows"/>.</summary>
    internal static void Fill(IList<MenuFlyoutItemBase> items, RowSubmenu submenu, MailboxModel model, SelectedRow[] rows)
    {
        items.Clear();
        foreach (var section in MoveSubmenuRules.Sections(submenu))
        {
            if (items.Count > 0)
            {
                items.Add(new MenuFlyoutSeparator());
            }
            foreach (var entry in section)
            {
                items.Add(Entry(entry, model, rows));
            }
        }
    }

    /// <summary>A folder holding others opens them, itself first where mail may go there; any
    /// other folder is an item.</summary>
    private static MenuFlyoutItemBase Entry(MoveEntry entry, MailboxModel model, SelectedRow[] rows)
    {
        if (entry.Inside.Count == 0)
        {
            return Pick(entry, model, rows);
        }
        var opens = new MenuFlyoutSubItem { Text = Name(entry.Folder), Icon = Glyph(entry.Folder) };
        AutomationProperties.SetAutomationId(opens, MoveSubmenuRules.OpensId(entry));
        AutomationProperties.SetName(opens, Path(entry.Folder));
        if (entry.Folder.Destination)
        {
            opens.Items.Add(Pick(entry, model, rows));
            opens.Items.Add(new MenuFlyoutSeparator());
        }
        foreach (var inside in entry.Inside)
        {
            opens.Items.Add(Entry(inside, model, rows));
        }
        return opens;
    }

    private static MenuFlyoutItem Pick(MoveEntry entry, MailboxModel model, SelectedRow[] rows)
    {
        var path = Path(entry.Folder);
        var item = new MenuFlyoutItem
        {
            Text = Name(entry.Folder),
            Icon = Glyph(entry.Folder),
            IsEnabled = MoveSubmenuRules.Responds(entry.Folder),
        };
        AutomationProperties.SetAutomationId(item, MoveSubmenuRules.AutomationId(entry));
        AutomationProperties.SetName(item, path);
        // A recent folder stands apart from its parents, so its path is also shown on hover.
        if (entry.Item is SubmenuItem.RecentFolder)
        {
            ToolTipService.SetToolTip(item, path);
        }
        // The move goes through the drop's own path, which lets the reading pane go of a message
        // that leaves; the moved rows leave the list, and the selection with them.
        item.Click += (_, _) =>
        {
            if (MoveSubmenuRules.Pick(entry, rows) is { } pick)
            {
                model.MoveMessagesToFolder(rows, pick.Account, pick.Key);
            }
        };
        return item;
    }

    private static string Name(MoveFolder folder) => MoveSubmenuRules.Name(folder, FolderLabel.For);

    private static string Path(MoveFolder folder) => MoveSubmenuRules.Path(folder, FolderLabel.For);

    private static FontIcon Glyph(MoveFolder folder) =>
        new() { Glyph = MainWindow.RoleGlyph(MailboxModel.ToSidebarRole(folder.Role)) };
}
