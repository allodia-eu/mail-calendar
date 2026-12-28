// The Labels submenu of the row menu and the command bar's overflow (docs/labels.md rule 27,
// docs/row-actions.md rule 11), drawn as the core built it: each label of the rows' account with its
// colour and its check, then New label… and Manage labels…. The core builds it from memory with the
// menu, so it is drawn as the menu opens; a pick does what the picker's would (LabelPickerFlyout,
// LabelDialogs) over the rows the menu was asked about.

using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Dialogs;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;
using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;
using Windows.Storage.Streams;

namespace Allodia.Mailcal.Views;

internal static class LabelsSubmenu
{
    /// <summary>The row menu's item: <paramref name="submenu"/> nested under the item's own words.</summary>
    internal static MenuFlyoutSubItem SubItem(
        string title, string glyph, string automationId, bool enabled,
        RowSubmenu submenu, MailboxModel model, SelectedRow[] rows, FrameworkElement anchor)
    {
        var item = new MenuFlyoutSubItem { Text = title, Icon = new FontIcon { Glyph = glyph }, IsEnabled = enabled };
        AutomationProperties.SetAutomationId(item, automationId);
        Fill(item.Items, submenu, model, rows, anchor);
        return item;
    }

    /// <summary>Draws <paramref name="submenu"/> into <paramref name="items"/>, a separator between
    /// its sections; a pick acts on <paramref name="rows"/>, and what New label… came to is said
    /// beside <paramref name="anchor"/>.</summary>
    internal static void Fill(
        IList<MenuFlyoutItemBase> items, RowSubmenu submenu, MailboxModel model, SelectedRow[] rows, FrameworkElement anchor)
    {
        items.Clear();
        var dark = anchor.ActualTheme == ElementTheme.Dark;
        foreach (var section in submenu.Sections)
        {
            if (items.Count > 0)
            {
                items.Add(new MenuFlyoutSeparator());
            }
            foreach (var entry in section.Items)
            {
                items.Add(Item(entry, dark, () => Run(LabelsSubmenuRules.Pick(entry, rows), model, rows, anchor)));
            }
        }
    }

    private static MenuFlyoutItem Item(SubmenuItem entry, bool dark, Action pick)
    {
        MenuFlyoutItem item = entry switch
        {
            SubmenuItem.Label label => new LabelMenuItem(label.LabelValue.State, pick)
            {
                Text = label.LabelValue.Look.Name,
                Icon = new ImageIcon { Source = Dot(LabelsPageRules.SwatchOf(label.LabelValue.Look, dark)) },
            },
            SubmenuItem.NewLabel => Plain(L10n.LabelsPickerNew(), LabelsSubmenuRules.NewGlyph, pick),
            _ => Plain(L10n.LabelsManage(), LabelsSubmenuRules.ManageGlyph, pick),
        };
        AutomationProperties.SetAutomationId(item, LabelsSubmenuRules.AutomationId(entry));
        return item;
    }

    private static MenuFlyoutItem Plain(string text, string glyph, Action pick)
    {
        var item = new MenuFlyoutItem { Text = text, Icon = new FontIcon { Glyph = glyph } };
        item.Click += (_, _) => pick();
        return item;
    }

    /// <summary>A label's dot, drawn as the picker draws it: an icon cannot hold a shape, so the dot
    /// is an image.</summary>
    private static SvgImageSource Dot(Swatch swatch)
    {
        var source = new SvgImageSource();
        var stream = new InMemoryRandomAccessStream();
        using (var writer = new StreamWriter(stream.AsStreamForWrite(), leaveOpen: true))
        {
            writer.Write(LabelsSubmenuRules.Dot(swatch));
        }
        stream.Seek(0);
        _ = source.SetSourceAsync(stream);
        return source;
    }

    private static void Run(SubmenuPick? pick, MailboxModel model, SelectedRow[] rows, FrameworkElement anchor)
    {
        switch (pick)
        {
            case SubmenuPick.Set set:
                model.SetLabels(rows, set.Add, set.Remove);
                break;
            case SubmenuPick.NewOn newOn:
                _ = LabelDialogs.NewOnAsync(model, rows, newOn.Account, anchor);
                break;
            case SubmenuPick.Manage manage:
                model.ChangeLabels(new LabelsIntent.SelectAccount(manage.Account));
                App.Shell?.ShowSettings("labels");
                break;
        }
    }
}
