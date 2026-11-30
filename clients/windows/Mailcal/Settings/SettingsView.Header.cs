// The page's header and the ways out of a sub-page: the title drawn as a breadcrumb, the command
// area an open editor puts its Cancel and Save in, and Back, Escape, Alt+Left and the mouse's back
// button, which all do what the sub-page's own way out does. Escape never closes the window; the
// window's own close button is how Settings is left.

using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Linq;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Markup;
using uniffi.mailcal_bindings;
using Windows.System;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    // The page keeps to a readable line on a wide window, left-aligned as Windows' own Settings is.
    private const double PageMaxWidth = 1000;
    private const double PageSide = 36;

    private readonly BreadcrumbBar _crumbs = new();

    // Beside the title: the open editor's Cancel and Save; collapsed otherwise.
    private readonly StackPanel _detailBar = new()
    {
        Orientation = Orientation.Horizontal,
        Spacing = 8,
        VerticalAlignment = VerticalAlignment.Center,
        Visibility = Visibility.Collapsed,
    };

    // Under the title: a question the editor asks before it saves.
    private readonly StackPanel _detailAsks = new();

    private Grid? _pageColumn;

    // Whether the page shows a sub-page, which is when Back and Escape have somewhere to go.
    private bool _inSubPage;

    /// <summary>The page column: the title and the editor's commands above the scrolling detail,
    /// and the passing notice over the detail's foot.</summary>
    private Grid DetailColumn(ScrollViewer scroller)
    {
        var column = new Grid();
        column.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        column.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        column.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

        _crumbs.ItemTemplate = (DataTemplate)XamlReader.Load(CrumbTemplate);
        var header = new Grid { ColumnSpacing = 16 };
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        _crumbs.ItemClicked += (_, args) =>
        {
            if (args.Index == 0 && _inSubPage)
            {
                StepOut();
            }
        };
        header.Children.Add(_crumbs);
        AutomationProperties.SetAutomationId(_detailBar, "SettingsDetailBar");
        Grid.SetColumn(_detailBar, 1);
        header.Children.Add(_detailBar);
        var top = Constrained(header, bottom: 0);
        top.Margin = new Thickness(0, 20, 0, 8);
        column.Children.Add(top);

        var asks = Constrained(_detailAsks, bottom: 0);
        Grid.SetRow(asks, 1);
        column.Children.Add(asks);

        Grid.SetRow(scroller, 2);
        column.Children.Add(scroller);
        AutomationProperties.SetAutomationId(_passing, "SettingsPassingNotice");
        Grid.SetRow(_passing, 2);
        column.Children.Add(_passing);
        _pageColumn = column;
        return column;
    }

    // `content` in a column of at most the page's width, kept to the left, with the page's sides.
    // One column: a second star column beside it would take half of every width below the cap.
    private static Grid Constrained(FrameworkElement content, double bottom = 24)
    {
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition
        {
            Width = new GridLength(1, GridUnitType.Star),
            MaxWidth = PageMaxWidth + (2 * PageSide),
        });
        content.Margin = new Thickness(PageSide, 0, PageSide, bottom);
        grid.Children.Add(content);
        return grid;
    }

    private void ClearDetailBar()
    {
        _detailBar.Children.Clear();
        _detailBar.Visibility = Visibility.Collapsed;
        _detailAsks.Children.Clear();
        _passing.IsOpen = false;
    }

    /// <summary>One crumb of the title. Its text can change under the page, which the rule editor's
    /// title does while its record is read again.</summary>
    private sealed class Crumb(string text, string id, double opacity = 1) : INotifyPropertyChanged
    {
        private string _text = text;

        public event PropertyChangedEventHandler? PropertyChanged;

        public string Text
        {
            get => _text;
            set
            {
                _text = value;
                PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Text)));
            }
        }

        public string Id { get; } = id;

        public double Opacity { get; } = opacity;

        // The name assistive technology and tests read the crumb by.
        public override string ToString() => _text;
    }

    // A crumb drawn at the size Windows' own Settings gives its page titles.
    private static readonly string CrumbTemplate =
        "<DataTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation'>"
        + "<TextBlock Text='{Binding Text}' Opacity='{Binding Opacity}' Style='{StaticResource TitleTextBlockStyle}' "
        + "VerticalAlignment='Center' AutomationProperties.AutomationId='{Binding Id}' /></DataTemplate>";

    /// <summary>Draws the title for <paramref name="tag"/>'s page: its name alone, or, on a
    /// sub-page, its name and then <paramref name="sub"/>, which the editor keeps current.</summary>
    private void SetHeader(string tag, Crumb? sub = null)
    {
        var label = Categories().FirstOrDefault(entry => entry.Tag == tag).Label ?? tag;
        // The way out reads as a link; the page being shown is the last crumb.
        var items = new List<Crumb> { new(label, "SettingsPageTitle", sub is null ? 1 : 0.7) };
        if (sub is not null)
        {
            items.Add(sub);
        }
        _crumbs.ItemsSource = items;
        _inSubPage = sub is not null;
        _nav.IsBackButtonVisible = sub is null ? NavigationViewBackButtonVisible.Collapsed : NavigationViewBackButtonVisible.Visible;
    }

    /// <summary>Steps out of the open sub-page, as its own way out does; false on a top page.</summary>
    internal bool StepOut()
    {
        if (_rebuilding)
        {
            return false;
        }
        switch (CurrentCategory())
        {
            case "accounts" when _accountPage is not null:
                OpenAccountPage(null);
                return true;
            case RulesTag when _ruleEditor is not null:
                _model.ChangeRules(new RulesIntent.Cancel());
                return true;
            case "signatures" when _editingSignature is not null:
                Apply(() => _editingSignature = null);
                return true;
            default:
                return false;
        }
    }

    /// <summary>Escape, Alt+Left and the mouse's back button, on <paramref name="surface"/>: the
    /// window's whole content, because a page redrawn under the keyboard leaves it with no focus
    /// inside the view. A key a control handled itself (an open ComboBox, flyout or menu closing on
    /// Escape) never arrives here.</summary>
    internal void WatchStepOut(UIElement surface)
    {
        surface.KeyDown += (_, args) =>
        {
            var alt = args.KeyStatus.IsMenuKeyDown;
            if (((args.Key == VirtualKey.Escape && !alt) || (args.Key == VirtualKey.Left && alt)) && StepOut())
            {
                args.Handled = true;
            }
        };
        surface.PointerPressed += (_, args) =>
        {
            if (args.GetCurrentPoint(surface).Properties.IsXButton1Pressed && StepOut())
            {
                args.Handled = true;
            }
        };
    }

    /// <summary>Shows <paramref name="category"/>, and within Accounts <paramref name="account"/>'s
    /// page with <paramref name="notice"/> said over it, as switching category does: whatever the
    /// category being left had open is left with it.</summary>
    internal void Navigate(string category, string? account, (string Title, string Message)? notice)
    {
        var tag = Categories().Any(entry => entry.Tag == category) ? category : "general";
        if (tag != "accounts")
        {
            if (CurrentCategory() != tag)
            {
                SelectCategory(tag);
            }
            return;
        }
        _rebuilding = true;
        SelectCategory(tag);
        _rebuilding = false;
        _accountPage = account;
        _confirmOpen = null;
        _serverChangeOpen = null;
        if (account is not null)
        {
            _model.AccountPageOpened(account);
        }
        _accountNotice = notice is { } said ? new AccountNotice(InfoBarSeverity.Warning, said.Title, said.Message) : null;
        ShowCategory(tag);
    }
}
