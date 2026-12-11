// A CommandBar drawn in groups (docs/command-bar.md, rules 1 and 4), as the mail command bar and the
// event editor window's action bar are: a divider between groups, items leaving the bar from its
// end into the "More" menu, a divider leaving with the last item of the group before it, and the
// overflow button named as every client names it.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;

namespace Allodia.Mailcal.Controls;

/// <summary>Dividers, overflow order and the More button of a grouped CommandBar.</summary>
internal static class CommandBarGroups
{
    /// <summary>
    /// The divider between two groups: a line upright on the bar and across the menu. Not an
    /// AppBarSeparator, which the CommandBar never moves into the overflow: it keeps it on the bar
    /// and hides it there, and the groups would run together in the menu.
    /// </summary>
    internal static AppBarElementContainer Divider()
    {
        // Loaded from markup, so the brush is a theme resource that follows the window's appearance.
        var line = (Border)XamlReader.Load(
            "<Border xmlns=\"http://schemas.microsoft.com/winfx/2006/xaml/presentation\" "
            + "Background=\"{ThemeResource DividerStrokeColorDefaultBrush}\" />");
        var divider = new AppBarElementContainer
        {
            Content = line,
            IsTabStop = false,
            VerticalContentAlignment = VerticalAlignment.Center,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
        };
        AutomationProperties.SetAccessibilityView(divider, AccessibilityView.Raw);
        // Moving into the overflow re-parents it, so it loads again there.
        divider.Loaded += (_, _) => Shape(divider);
        Shape(divider);
        return divider;
    }

    /// <summary>
    /// Items leave the bar from its end, and a divider leaves with the last item of the group before
    /// it, so the overflow keeps the bar's dividers between groups (docs/command-bar.md, rule 4).
    /// </summary>
    internal static void OrderOverflow(CommandBar bar)
    {
        var order = 0;
        for (var i = bar.PrimaryCommands.Count - 1; i >= 0; i--)
        {
            if (bar.PrimaryCommands[i] is AppBarButton button)
            {
                button.DynamicOverflowOrder = ++order;
            }
        }
        for (var i = 1; i < bar.PrimaryCommands.Count; i++)
        {
            if (bar.PrimaryCommands[i] is AppBarElementContainer divider
                && bar.PrimaryCommands[i - 1] is AppBarButton before)
            {
                divider.DynamicOverflowOrder = before.DynamicOverflowOrder;
            }
        }
    }

    /// <summary>Reshapes the dividers whenever the bar moves items into or out of its overflow.</summary>
    internal static void Follow(CommandBar bar) =>
        bar.DynamicOverflowItemsChanging += (_, _) => bar.DispatcherQueue.TryEnqueue(() =>
        {
            foreach (var divider in bar.PrimaryCommands.OfType<AppBarElementContainer>())
            {
                Shape(divider);
            }
        });

    /// <summary>
    /// Names the overflow button "More actions", the name every client gives it
    /// (docs/command-bar.md, rule 4). It is the CommandBar's own template part, so it is reached
    /// once the template has been applied.
    /// </summary>
    internal static void NameMore(CommandBar bar)
    {
        if (Descendant(bar, "MoreButton") is { } more)
        {
            AutomationProperties.SetName(more, L10n.A11yMoreActions());
            ToolTipService.SetToolTip(more, L10n.A11yMoreActions());
        }
    }

    // Upright on the bar, across the menu. IsInOverflow raises no change of its own when the
    // CommandBar moves an item, so this runs as the item loads in its new place and as the bar's
    // overflow changes.
    private static void Shape(AppBarElementContainer divider)
    {
        if (divider.Content is not Border line)
        {
            return;
        }
        var across = divider.IsInOverflow;
        divider.Height = across ? 9 : double.NaN;
        divider.MinHeight = 0;
        line.Width = across ? double.NaN : 1;
        line.Height = across ? 1 : 20;
        line.Margin = across ? new Thickness(0, 4, 0, 4) : new Thickness(4, 0, 4, 0);
    }

    private static FrameworkElement? Descendant(DependencyObject root, string name)
    {
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(root); i++)
        {
            var child = VisualTreeHelper.GetChild(root, i);
            if (child is FrameworkElement { Name: var found } element && found == name)
            {
                return element;
            }
            if (Descendant(child, name) is { } deeper)
            {
                return deeper;
            }
        }
        return null;
    }
}
