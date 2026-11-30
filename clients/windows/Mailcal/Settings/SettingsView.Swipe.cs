// Settings → Reading → Swipe actions: the two per-direction pickers, as on macOS and Android
// Split into its own partial to keep SettingsView.cs under the 500-line limit.
//
// The two directions are set independently; the values and their defaults are the core's, so there
// is no client-side state to keep in step here: the picker reads the core and writes back to it.

using System.Linq;
using CommunityToolkit.WinUI.Controls;
using Allodia.Mailcal.Views;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    // The actions a direction can be bound to, in the order the picker lists them. The generated
    // enum carries no ordering of its own, so it lives here (as it does on Apple).
    private static readonly SwipeActionKind[] SwipeActionKinds =
    [
        SwipeActionKind.Delete,
        SwipeActionKind.Archive,
        SwipeActionKind.Star,
    ];

    private UIElement SwipeActionControls()
    {
        var items = new List<UIElement>();
        if (_model.SwipeActions is { } settings)
        {
            items.Add(SwipePicker(L10n.SettingsSwipeLeft(), SwipeDirection.Left, settings.Left));
            items.Add(SwipePicker(L10n.SettingsSwipeRight(), SwipeDirection.Right, settings.Right));
        }
        var expander = Expander("\uE7C9", L10n.SettingsSwipeHeading(), L10n.SettingsSwipeDescription(), items);
        expander.IsExpanded = true;
        return expander;
    }

    // One direction's picker. The icon beside each entry is the same symbol the swipe button shows,
    // so the setting and the gesture read as the one feature.
    private UIElement SwipePicker(string header, SwipeDirection direction, SwipeActionKind selected)
    {
        var box = new ComboBox { MinWidth = 260 };
        AutomationProperties.SetName(box, header);
        foreach (var action in SwipeActionKinds)
        {
            var content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            content.Children.Add(new SymbolIcon { Symbol = MailListView.SwipeActionSymbol(action) });
            content.Children.Add(new TextBlock
            {
                Text = MailListView.SwipeActionLabel(action),
                VerticalAlignment = VerticalAlignment.Center,
            });
            box.Items.Add(new ComboBoxItem { Content = content, Tag = action });
        }
        box.SelectedIndex = Array.IndexOf(SwipeActionKinds, selected);
        box.SelectionChanged += (_, _) =>
        {
            // The view rebuilds its detail panel on a category change, which re-selects each
            // picker programmatically; _rebuilding suppresses that so it isn't written back as a
            // user edit.
            if (_rebuilding || (box.SelectedItem as ComboBoxItem)?.Tag is not SwipeActionKind action)
            {
                return;
            }
            _model.SetSwipeAction(direction, action);
        };
        return new SettingsCard { Header = header, Content = box };
    }
}
