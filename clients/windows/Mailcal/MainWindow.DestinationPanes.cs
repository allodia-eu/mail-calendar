// The calendar and contacts panes in the folder pane's column (docs/calendar-pane.md, rule 1;
// docs/contacts-pane.md, rule 1). While the calendar or contacts are showing, the NavigationView's
// menu of accounts and folders steps aside and that destination's pane takes its height, above the
// destinations it pins, so the column is still the one pane with the splitter and the width the
// folder pane has.
//
// The panes are the NavigationView's PaneFooter, which the template places between the menu and the
// footer items, sized to an Auto row; the menu's own row takes whatever is left. So the pane showing
// is given that whole height by hand, measured from the template, and the menu is hidden while it
// shows. The accounts and folders are untouched underneath, expanded as the person left them, for
// mail to bring back.

using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Allodia.Mailcal;

public sealed partial class MainWindow
{
    // The template parts the pane is measured against, found once the template is applied.
    private FrameworkElement? _paneItems;
    private FrameworkElement? _paneMenu;
    private FrameworkElement? _paneFooterItems;
    private FrameworkElement? _paneSeparator;

    // The bottom margin the template puts on the PaneFooter's presenter.
    private const double PaneFooterMargin = 4;

    /// <summary>Wires the panes to their destinations and finds where they are to fit.</summary>
    private void InitDestinationPanes()
    {
        CalendarPaneView.Init(Model, CalendarDetail);
        ContactsPaneView.Init(Model);
        Nav.Loaded += (_, _) => FitDestinationPane();
        Nav.SizeChanged += (_, _) => FitDestinationPane();
        Model.PropertyChanged += (_, e) =>
        {
            if (e.PropertyName == nameof(MailboxModel.Destination))
            {
                FitDestinationPane();
            }
        };
    }

    /// <summary>Shows the destination's pane in place of the menu on the calendar and on contacts,
    /// the menu everywhere else, and gives the pane every pixel between the top of the menu and the
    /// destinations.</summary>
    private void FitDestinationPane()
    {
        FindPaneParts();
        FrameworkElement? pane = Model.Destination switch
        {
            AppDestination.Calendar => CalendarPaneView,
            AppDestination.Contacts => ContactsPaneView,
            _ => null,
        };
        CalendarPaneView.Visibility = pane == CalendarPaneView ? Visibility.Visible : Visibility.Collapsed;
        ContactsPaneView.Visibility = pane == ContactsPaneView ? Visibility.Visible : Visibility.Collapsed;
        if (_paneMenu is not null)
        {
            _paneMenu.Visibility = pane is null ? Visibility.Visible : Visibility.Collapsed;
        }
        if (pane is null || _paneItems is null || _paneFooterItems is null)
        {
            return;
        }
        var separator = _paneSeparator is { Visibility: Visibility.Visible } line
            ? line.ActualHeight + line.Margin.Top + line.Margin.Bottom
            : 0;
        var height = _paneItems.ActualHeight - _paneFooterItems.ActualHeight - separator - PaneFooterMargin;
        // Height starts as NaN, which compares unequal to nothing, so it is tested for first.
        if (height > 0 && (double.IsNaN(pane.Height) || Math.Abs(pane.Height - height) > 0.5))
        {
            pane.Height = height;
        }
    }

    // The template parts, looked for until they are there: a launch that boots the core first shows
    // the NavigationView only afterwards, and until then its template has drawn nothing to find.
    private void FindPaneParts()
    {
        if (_paneItems is not null)
        {
            return;
        }
        if (Part(Nav, "ItemsContainerGrid") is not { } items
            || Part(Nav, "MenuItemsScrollViewer") is not { } menu
            || Part(Nav, "FooterItemsScrollViewer") is not { } footer)
        {
            return;
        }
        _paneItems = items;
        _paneMenu = VisualTreeHelper.GetParent(menu) as FrameworkElement ?? menu;
        _paneFooterItems = VisualTreeHelper.GetParent(footer) as FrameworkElement ?? footer;
        _paneSeparator = Part(Nav, "VisualItemsSeparator");
        _paneItems.SizeChanged += (_, _) => FitDestinationPane();
        _paneFooterItems.SizeChanged += (_, _) => FitDestinationPane();
    }

    // The first element called `name` under `root`, or null.
    private static FrameworkElement? Part(DependencyObject root, string name)
    {
        var count = VisualTreeHelper.GetChildrenCount(root);
        for (var i = 0; i < count; i++)
        {
            var child = VisualTreeHelper.GetChild(root, i);
            if (child is FrameworkElement { Name: var found } element && found == name)
            {
                return element;
            }
            if (Part(child, name) is { } deeper)
            {
                return deeper;
            }
        }
        return null;
    }
}
