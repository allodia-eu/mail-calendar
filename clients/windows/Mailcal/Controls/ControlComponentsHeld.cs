// The controls' held look (docs/waiting.md rule 8) and the controls Settings → Rules draws beside
// ControlComponents.cs, part of the same set: every control a page draws from a ControlState goes
// through them. A page that opts in follows its records with a QuietHold, and a held control on it
// keeps its usual look until the work has run longer than the core's threshold: it takes no press
// meanwhile, and a press that still reaches it (a key on a focused control) does nothing.

using System;
using System.Collections.Generic;
using System.Linq;
using Allodia.Mailcal.Services;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Controls;

/// <summary>One page's held look, followed on each of its draws: the threshold's timer here, and
/// which control looks free decided per control by <see cref="HeldLook"/>.</summary>
internal sealed class QuietHold
{
    private DispatcherQueueTimer? _timer;
    private bool _running;

    internal HeldLook Look { get; } = new();

    /// <summary>Follows the page as a draw of it starts: <paramref name="running"/> says work runs
    /// on it. Once it has run longer than <c>held_look_after_ms()</c>, <paramref name="late"/>
    /// draws the page again, held.</summary>
    internal void Follow(bool running, DispatcherQueue queue, Action late)
    {
        Look.Drawing(running);
        if (!running)
        {
            _running = false;
            Look.Quiet = false;
            _timer?.Stop();
            return;
        }
        if (_running)
        {
            return;
        }
        _running = true;
        Look.Quiet = true;
        _timer?.Stop();
        var timer = queue.CreateTimer();
        timer.Interval = TimeSpan.FromMilliseconds(MailcalBindingsMethods.HeldLookAfterMs());
        timer.IsRepeating = false;
        timer.Tick += (_, _) =>
        {
            timer.Stop();
            if (_timer != timer || !Look.Quiet)
            {
                return;
            }
            Look.Quiet = false;
            late();
        };
        _timer = timer;
        timer.Start();
    }

    /// <summary>Stops waiting: the page is gone.</summary>
    internal void Stop()
    {
        _timer?.Stop();
        _timer = null;
        _running = false;
        Look.Quiet = false;
    }
}

/// <summary>One entry of a <see cref="ControlComponents.MenuButton"/>: a pick, or the heading the
/// expert picks follow.</summary>
internal sealed record MenuEntry(string Label, bool Heading = false, int Indent = 0);

internal static partial class ControlComponents
{
    /// <summary>Draws <paramref name="control"/>, named <paramref name="id"/>, held; or, on a page
    /// that holds quietly, as it looks when free while it takes no press, where
    /// <see cref="HeldLook"/> says so.</summary>
    internal static void Look(Control control, ControlState state, QuietHold? quiet, string id)
    {
        control.IsEnabled = quiet is null ? state.Enabled : quiet.Look.LooksFree(id, state);
        control.IsHitTestVisible = state.Enabled;
    }

    /// <summary>Runs <paramref name="press"/> only while <paramref name="state"/> can be used.</summary>
    private static void Press(ControlState state, Action press)
    {
        if (state.Enabled)
        {
            press();
        }
    }

    /// <summary>
    /// A switch heading a row that stands for one thing (a mail rule): its title,
    /// <paramref name="off"/> beside the title where it is off, so the row keeps its height as it is
    /// switched, then the ring and the switch at the end. <paramref name="change"/> is told the
    /// person's flip, and only while it can be used.
    /// </summary>
    internal static Grid TitleSwitch(
        string title, string? off, bool on, ControlState control, string automationId, string rowId, Action change,
        QuietHold? quiet)
    {
        var row = new Grid { ColumnSpacing = 8, MinHeight = 40 };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.Children.Add(Titled(title, off, rowId));
        var ring = Running(control, automationId);
        ring.VerticalAlignment = VerticalAlignment.Center;
        ring.Margin = new Thickness(0);
        Grid.SetColumn(ring, 1);
        row.Children.Add(ring);
        var toggle = BareSwitch(on);
        Look(toggle, control, quiet, automationId);
        AutomationProperties.SetName(toggle, title);
        AutomationProperties.SetAutomationId(toggle, automationId);
        var restoring = false;
        toggle.Toggled += (_, _) =>
        {
            if (restoring)
            {
                return;
            }
            if (control.Enabled)
            {
                change();
                return;
            }
            restoring = true;
            toggle.IsOn = on;
            restoring = false;
        };
        Grid.SetColumn(toggle, 2);
        row.Children.Add(toggle);
        return row;
    }

    /// <summary>A title with <paramref name="off"/> beside it where it is given, the two named
    /// after the row's <paramref name="rowId"/>.</summary>
    internal static StackPanel Titled(string title, string? off, string rowId)
    {
        var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, VerticalAlignment = VerticalAlignment.Center };
        var text = new TextBlock { Text = title, TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetAutomationId(text, rowId + "_Title");
        line.Children.Add(text);
        if (off is not null)
        {
            var said = new TextBlock { Text = off, Opacity = 0.7, VerticalAlignment = VerticalAlignment.Center };
            AutomationProperties.SetAutomationId(said, rowId + "_Off");
            line.Children.Add(said);
        }
        return line;
    }

    /// <summary>
    /// The one place a <see cref="ToggleSwitch"/> is made. Left at its defaults it draws "On" and "Off"
    /// in the Windows display language, which can differ from the app's; every other client draws no word.
    /// </summary>
    internal static ToggleSwitch BareSwitch(bool on = false, string? header = null) => new()
    {
        Header = header,
        IsOn = on,
        OnContent = string.Empty,
        OffContent = string.Empty,
        MinWidth = 0,
    };

    /// <summary>
    /// A switch under its header, for a field of a form held while the form's save runs.
    /// <paramref name="change"/> is told the person's flip, and only while it can be used.
    /// </summary>
    internal static ToggleSwitch Switch(
        string header, bool on, ControlState control, string automationId, Action<bool> change, QuietHold? quiet)
    {
        var toggle = BareSwitch(on, header);
        Look(toggle, control, quiet, automationId);
        AutomationProperties.SetName(toggle, header);
        AutomationProperties.SetAutomationId(toggle, automationId);
        var restoring = false;
        toggle.Toggled += (_, _) =>
        {
            if (restoring)
            {
                return;
            }
            if (control.Enabled)
            {
                change(toggle.IsOn);
                return;
            }
            restoring = true;
            toggle.IsOn = on;
            restoring = false;
        };
        return toggle;
    }

    /// <summary>
    /// A button that opens a list of picks, showing <paramref name="shown"/>: what is chosen, or
    /// what to do while nothing is. A heading entry is drawn as a heading and is not a pick.
    /// <paramref name="pick"/> is told the position of the entry picked, and only while it can be
    /// used.
    /// </summary>
    internal static DropDownButton MenuButton(
        string name, string shown, IReadOnlyList<MenuEntry> entries, ControlState control, string automationId,
        Action<int> pick, QuietHold? quiet)
    {
        var menu = new MenuFlyout { Placement = Microsoft.UI.Xaml.Controls.Primitives.FlyoutPlacementMode.BottomEdgeAlignedLeft };
        var nested = entries.Any(entry => entry.Indent > 0);
        for (var at = 0; at < entries.Count; at++)
        {
            var entry = entries[at];
            if (entry.Heading)
            {
                menu.Items.Add(new MenuFlyoutSeparator());
                var heading = new MenuFlyoutItem { Text = entry.Label, IsHitTestVisible = false, Opacity = 0.7 };
                AutomationProperties.SetAccessibilityView(heading, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
                menu.Items.Add(heading);
                continue;
            }
            var position = at;
            var item = new MenuFlyoutItem { Text = entry.Label };
            if (nested)
            {
                Indent(item, entry.Indent);
                AutomationProperties.SetLevel(item, entry.Indent + 1);
            }
            AutomationProperties.SetAutomationId(item, $"{automationId}_Pick_{position}");
            item.Click += (_, _) => Press(control, () => pick(position));
            menu.Items.Add(item);
        }
        var button = new DropDownButton
        {
            Content = new TextBlock { Text = shown, TextTrimming = TextTrimming.CharacterEllipsis },
            Flyout = menu,
            MinWidth = 160,
            HorizontalContentAlignment = HorizontalAlignment.Left,
        };
        Look(button, control, quiet, automationId);
        AutomationProperties.SetName(button, $"{name}, {shown}");
        AutomationProperties.SetAutomationId(button, automationId);
        return button;
    }

    /// <summary>How far one level of a nested list steps in, as a TreeView's does.</summary>
    private const double IndentStep = 16;

    /// <summary>Steps <paramref name="item"/>'s text in by <paramref name="depth"/> levels, the
    /// highlight still spanning the row. On the text, since the item's own padding is replaced by
    /// its template whenever the menu opens by mouse.</summary>
    private static void Indent(MenuFlyoutItem item, int depth)
    {
        if (depth == 0)
        {
            return;
        }
        item.Loaded += (_, _) =>
        {
            var pending = new Stack<DependencyObject>([item]);
            while (pending.TryPop(out var node))
            {
                if (node is TextBlock { Name: "TextBlock" } text)
                {
                    text.Margin = new Thickness(IndentStep * depth, 0, 0, 0);
                    return;
                }
                for (var i = 0; i < Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChildrenCount(node); i++)
                {
                    pending.Push(Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChild(node, i));
                }
            }
        };
    }

    /// <summary>
    /// A text box named <paramref name="name"/> that tells <paramref name="type"/> each edit as it
    /// is made (a rule editor's field, which the core holds as it is typed), and follows the
    /// record's text without moving what is typed (<see cref="RuleFieldText"/>). Enter is kept from
    /// the dialog the page sits in, whose default button would close Settings.
    /// </summary>
    internal static LiveText LiveTextBox(
        string name, string? header, string text, ControlState control, string automationId, Action<string> type,
        QuietHold? quiet)
    {
        var box = new TextBox { Header = header, PlaceholderText = header is null ? name : null, Text = text, MinWidth = 220 };
        AutomationProperties.SetName(box, name);
        AutomationProperties.SetAutomationId(box, automationId);
        var live = new LiveText(box, new RuleFieldText(text));
        // What the box made of the text: a single-line box can change it (a line break).
        live.Field.Shown(box.Text);
        live.Hold(control, quiet);
        // TextChanging, raised as the text changes, rather than TextChanged, which WinUI raises
        // later: a Save pressed in between would be sent before the edit it should carry.
        box.TextChanging += (_, _) =>
        {
            if (!live.Following && control.Enabled && live.Field.Type(box.Text))
            {
                type(box.Text);
            }
        };
        box.KeyDown += (_, e) =>
        {
            if (e.Key == Windows.System.VirtualKey.Enter)
            {
                e.Handled = true;
            }
        };
        return live;
    }
}

/// <summary>A text box from <see cref="ControlComponents.LiveTextBox"/>, and what it has sent.</summary>
internal sealed class LiveText(TextBox box, RuleFieldText field)
{
    internal TextBox Box { get; } = box;

    internal RuleFieldText Field { get; } = field;

    /// <summary>Set while the box takes the record's text, which is not an edit to send.</summary>
    internal bool Following { get; private set; }

    /// <summary>Follows the record's <paramref name="text"/>, moving the box only to a text it
    /// never sent; the caret goes to the end of a text put there.</summary>
    internal void Follow(string text)
    {
        if (!Field.Follow(text))
        {
            return;
        }
        Following = true;
        Box.Text = Field.Text;
        Field.Shown(Box.Text);
        Box.SelectionStart = Box.Text.Length;
        Following = false;
    }

    /// <summary>Holds the box as <paramref name="control"/> says: read-only while held quietly.</summary>
    internal void Hold(ControlState control, QuietHold? quiet)
    {
        ControlComponents.Look(Box, control, quiet, AutomationProperties.GetAutomationId(Box));
        Box.IsReadOnly = !control.Enabled;
    }
}
