// The list header's filter and sort menu and the chip beside it (docs/list-view.md).
//
// The menu is built from the core's as it opens, so it always shows the snapshot's marks: a pick
// closes it, and the snapshot the pick answers is the one the next opening reads. Which item says
// what and sends what is ListViewChoices; this half only turns its lines into flyout items.

using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Allodia.Mailcal.Views;

public sealed partial class MailListView
{
    private void OnListViewMenuOpening(object? sender, object e)
    {
        ListViewFlyout.Items.Clear();
        if (Model?.ListMenu is not { } menu)
        {
            return;
        }
        ListViewEntry? previous = null;
        foreach (var entry in ListViewChoices.Entries(menu, MailboxModel.ListViewWords()))
        {
            if (ListViewChoices.SeparatesFrom(previous, entry))
            {
                ListViewFlyout.Items.Add(new MenuFlyoutSeparator());
            }
            ListViewFlyout.Items.Add(Item(entry));
            previous = entry;
        }
    }

    private MenuFlyoutItemBase Item(ListViewEntry entry)
    {
        if (entry.Choose is not { } intent)
        {
            // A section heading: WinUI's menu has no heading item, so a disabled one stands in,
            // drawn in the disabled colour a heading reads as.
            return new MenuFlyoutItem { Text = entry.Label, IsEnabled = false };
        }
        var item = new RadioMenuFlyoutItem
        {
            Text = entry.Label,
            GroupName = entry.Group,
            IsChecked = entry.Checked,
        };
        item.Click += (_, _) => Model?.SetListView(intent);
        return item;
    }

    private void OnClearListFilter(object sender, RoutedEventArgs e) =>
        Model?.SetListView(ListViewChoices.ClearFilter());
}
