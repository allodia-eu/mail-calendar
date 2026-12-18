// The mail command bar under the caption (docs/command-bar.md): New Mail in a slot as wide as the
// folder pane, then the core's answer over the selection, drawn into a WinUI CommandBar whose
// dynamic overflow moves items from the end into its "More" menu when the row cannot hold them.
// The selection the bar acts on is the list's own (docs/list-selection.md, rule 1), and a pick runs
// through the row menu's path over it (MailListView.RowMenu.cs).

using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Allodia.Mailcal.Views;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;
using uniffi.mailcal_bindings;
using Windows.Foundation;

namespace Allodia.Mailcal;

public sealed partial class MainWindow
{
    private bool _commandsWired;

    // The bar as last drawn: each slot's button and the item it stands for, and the slots' ids in
    // order with the dividers, which decides whether an answer can be drawn into the buttons there.
    private readonly List<(AppBarButton Button, CommandItem Item)> _commandButtons = [];
    private string _commandShape = string.Empty;

    /// <summary>
    /// New Mail: the bar's head, and the one item on it that is not the core's: it names no
    /// selection.
    /// </summary>
    /// <remarks>
    /// The draft already open is left first, as every other route into the composer leaves it, so
    /// it is kept in Drafts. The composer takes the reading pane's place, which exists only on the
    /// mail surface, so the mailbox is shown before it opens.
    /// </remarks>
    private async void OnNewMail(object sender, RoutedEventArgs e)
    {
        await LeaveComposerAsync();
        Model.ShowMail();
        ComposeNew();
    }

    private void OnMailCommandsLoaded(object sender, RoutedEventArgs e)
    {
        CommandBarGroups.NameMore(MailCommands);
        if (_commandsWired)
        {
            return;
        }
        _commandsWired = true;
        Model.BarChanged += DrawCommandBar;
        Nav.RegisterPropertyChangedCallback(NavigationView.IsPaneOpenProperty, (_, _) => SizeNewMailSlot());
        Nav.RegisterPropertyChangedCallback(NavigationView.OpenPaneLengthProperty, (_, _) => SizeNewMailSlot());
        ComposeButton.SizeChanged += (_, _) => SizeNewMailSlot();
        CommandBarGroups.Follow(MailCommands);
        SizeNewMailSlot();
        DrawCommandBar();
    }

    /// <summary>
    /// New Mail's slot: as wide as the folder pane, so the actions start at the message list's
    /// leading edge and follow the pane's divider, and never narrower than New Mail itself, so a
    /// compact pane narrows it to the button and the actions follow (docs/command-bar.md, rule 2).
    /// </summary>
    private void SizeNewMailSlot()
    {
        var pane = Nav.IsPaneOpen ? Nav.OpenPaneLength : Nav.CompactPaneLength;
        ComposeButton.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        NewMailColumn.Width = new GridLength(Math.Max(pane, ComposeButton.DesiredSize.Width));
    }

    /// <summary>
    /// Draws the core's bar. An answer of the same shape as the last (the same slots between the
    /// same dividers) is drawn into the buttons already there, so a selection moving relabels and
    /// enables them without the overflow measuring a new set; any other shape is drawn afresh.
    /// </summary>
    private void DrawCommandBar()
    {
        var bar = Model.Bar;
        var shape = string.Join("|", bar.Sections.Select(section =>
            string.Join(",", section.Items.Select(item => CommandBarPresentation.AutomationId(item.Command)))))
            + "#" + string.Join(",", bar.Menu.Select(item => CommandBarPresentation.AutomationId(item.Command)));
        var items = bar.Sections.SelectMany(section => section.Items).Concat(bar.Menu).ToList();
        if (shape == _commandShape)
        {
            for (var i = 0; i < items.Count; i++)
            {
                _commandButtons[i] = (_commandButtons[i].Button, items[i]);
                DrawCommand(_commandButtons[i].Button, items[i]);
            }
            return;
        }
        _commandShape = shape;
        _commandButtons.Clear();
        MailCommands.PrimaryCommands.Clear();
        MailCommands.SecondaryCommands.Clear();
        foreach (var section in bar.Sections)
        {
            if (MailCommands.PrimaryCommands.Count > 0)
            {
                MailCommands.PrimaryCommands.Add(CommandBarGroups.Divider());
            }
            foreach (var item in section.Items)
            {
                MailCommands.PrimaryCommands.Add(CommandButton(item));
            }
        }
        CommandBarGroups.OrderOverflow(MailCommands);
        // What always stands in the overflow follows whatever overflowed; the CommandBar draws the
        // separator between the two itself.
        foreach (var item in bar.Menu)
        {
            MailCommands.SecondaryCommands.Add(CommandButton(item));
        }
    }

    private AppBarButton CommandButton(CommandItem item)
    {
        var button = new AppBarButton { Icon = new FontIcon() };
        AutomationProperties.SetAutomationId(button, CommandBarPresentation.AutomationId(item.Command));
        button.Click += OnCommandClick;
        _commandButtons.Add((button, item));
        DrawCommand(button, item);
        return button;
    }

    private void DrawCommand(AppBarButton button, CommandItem item)
    {
        button.Label = item is { Submenu: not null, Command: Command.Act submenuAct }
            ? MailListView.SubmenuTitle(submenuAct.Action)
            : CommandLabel(item.Command);
        DrawSubmenu(button, item);
        var icon = (FontIcon)button.Icon;
        icon.Glyph = CommandBarPresentation.Glyph(item.Command);
        // The one irreversible item, in the critical colour as it is in the row menu.
        if (item.Command is Command.Act act && RowMenuPresentation.Critical(act.Action)
            && Application.Current.Resources.TryGetValue("SystemFillColorCriticalBrush", out var critical))
        {
            icon.Foreground = (Brush)critical;
        }
        else
        {
            icon.ClearValue(IconElement.ForegroundProperty);
        }
        if (item.Command is Command.Sync)
        {
            // Held while its refresh runs, with the words "Syncing" and a turning glyph.
            var refresh = Model.MailRefresh;
            ControlComponents.ShowRefresh(
                button, new ControlState(refresh.Enabled && item.Enabled, refresh.Running), CommandLabel(item.Command));
            return;
        }
        button.IsEnabled = item.Enabled;
    }

    /// <summary>
    /// An item with a submenu (docs/row-actions.md rule 11) opens it as its flyout, which the overflow
    /// draws nested; it is filled from the item as last drawn when it opens, over the selection.
    /// </summary>
    private void DrawSubmenu(AppBarButton button, CommandItem item)
    {
        if (item.Submenu is null)
        {
            button.Flyout = null;
            return;
        }
        if (button.Flyout is MenuFlyout)
        {
            return;
        }
        var menu = new MenuFlyout();
        menu.Opening += (_, _) =>
        {
            if (_commandButtons.FirstOrDefault(entry => ReferenceEquals(entry.Button, button)) is ({ } _, { Submenu: { } submenu } drawn))
            {
                var rows = SelectionActions.Rows(Model.SelectedRows);
                if (drawn.Command is Command.Act { Action: RowAction.MoveToFolder })
                {
                    MoveSubmenu.Fill(menu.Items, submenu, Model, rows);
                }
                else
                {
                    LabelsSubmenu.Fill(menu.Items, submenu, Model, rows, MailCommands);
                }
            }
        };
        button.Flyout = menu;
    }

    /// <summary>An item's label: the row menu's words for its action.</summary>
    private static string CommandLabel(Command command) => command switch
    {
        Command.Sync => L10n.ActionRefresh(),
        Command.Act act => MailListView.Label(act.Action),
        _ => string.Empty,
    };

    // Sync acts on the mailbox rather than on what is picked, so it never reaches the selection.
    private async void OnCommandClick(object sender, RoutedEventArgs e)
    {
        if (_commandButtons.FirstOrDefault(entry => ReferenceEquals(entry.Button, sender)) is not ({ } _, { } item))
        {
            return;
        }
        if (item.Command is Command.Sync)
        {
            Model.Refresh();
            return;
        }
        // Its submenu opens as the button's flyout; the click itself does nothing more.
        if (item.Submenu is not null)
        {
            return;
        }
        await MailView.RunCommandAsync(item, MailCommands);
    }
}
