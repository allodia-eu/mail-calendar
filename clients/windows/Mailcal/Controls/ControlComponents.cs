// The controls a page draws from the core's ControlState (docs/waiting.md): a switch, a button, a
// text box, a combo box, a single choice, a row that opens another page and a confirmation. Each is held while it
// cannot be used and shows a ring beside it while work it started runs, so every page waits the
// same way.
//
// The confirmation is inline, beneath what it asks about: Settings is a ContentDialog, and a nested
// one is not allowed.

using System;
using System.Collections.Generic;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Controls;

internal static partial class ControlComponents
{
    /// <summary>The ring beside a control whose work is running; collapsed otherwise.</summary>
    internal static ProgressRing Running(ControlState control, string automationId)
    {
        var ring = new ProgressRing
        {
            IsActive = control.Running,
            Width = 16,
            Height = 16,
            VerticalAlignment = VerticalAlignment.Bottom,
            Margin = new Thickness(0, 0, 0, 8),
            Visibility = control.Running ? Visibility.Visible : Visibility.Collapsed,
        };
        AutomationProperties.SetAutomationId(ring, automationId + "_Running");
        return ring;
    }

    /// <summary>A control with its ring beside it.</summary>
    private static StackPanel Beside(UIElement control, ControlState state, string automationId)
    {
        var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        line.Children.Add(control);
        line.Children.Add(Running(state, automationId));
        return line;
    }

    /// <summary>A button, drawn with <paramref name="style"/> when one is given.
    /// <paramref name="click"/> runs only while it is enabled. With <paramref name="maxWidth"/>,
    /// a label wider than that wraps between words, never inside one. With <paramref name="quiet"/>,
    /// it keeps its usual look while held quietly (<see cref="QuietHold"/>).</summary>
    internal static StackPanel Button(
        string label, ControlState control, string automationId, Action click, Style? style = null,
        double? maxWidth = null, QuietHold? quiet = null)
    {
        object content = maxWidth is { } width
            ? new TextBlock { Text = label, TextWrapping = TextWrapping.WrapWholeWords, MaxWidth = width, TextAlignment = TextAlignment.Center }
            : label;
        var button = new Button { Content = content };
        Look(button, control, quiet, automationId);
        AutomationProperties.SetName(button, label);
        if (style is not null)
        {
            button.Style = style;
        }
        AutomationProperties.SetAutomationId(button, automationId);
        button.Click += (_, _) => Press(control, click);
        return Beside(button, control, automationId);
    }

    /// <summary>A button drawn as a glyph, named <paramref name="name"/> for assistive technology
    /// and in its tooltip. <paramref name="click"/> runs only while it is enabled; with
    /// <paramref name="quiet"/>, it keeps its usual look while held quietly.</summary>
    internal static StackPanel IconButton(
        string glyph, string name, ControlState control, string automationId, Action click, QuietHold? quiet = null)
    {
        var button = new Button
        {
            Content = new FontIcon { Glyph = glyph, FontSize = 12 },
            Padding = new Thickness(8),
            Background = new Microsoft.UI.Xaml.Media.SolidColorBrush(Microsoft.UI.Colors.Transparent),
            BorderThickness = new Thickness(0),
            VerticalAlignment = VerticalAlignment.Center,
        };
        Look(button, control, quiet, automationId);
        AutomationProperties.SetName(button, name);
        ToolTipService.SetToolTip(button, name);
        AutomationProperties.SetAutomationId(button, automationId);
        button.Click += (_, _) => Press(control, click);
        var line = Beside(button, control, automationId);
        line.VerticalAlignment = VerticalAlignment.Center;
        return line;
    }

    /// <summary>A row that opens another page and starts no work: its title, the line beneath and
    /// a chevron, held while <paramref name="enabled"/> is false. Assistive technology reads both
    /// lines as its name.</summary>
    internal static Button NavigationRow(string title, string subtitle, bool enabled, string automationId, Action open)
    {
        var text = new StackPanel { Spacing = 2 };
        text.Children.Add(new TextBlock { Text = title, TextWrapping = TextWrapping.Wrap });
        text.Children.Add(new TextBlock { Text = subtitle, TextWrapping = TextWrapping.Wrap, Opacity = 0.7 });
        var row = new Grid { ColumnSpacing = 12 };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.Children.Add(text);
        var chevron = new FontIcon { Glyph = "", FontSize = 12, VerticalAlignment = VerticalAlignment.Center };
        Grid.SetColumn(chevron, 1);
        row.Children.Add(chevron);
        var button = new Button
        {
            Content = row,
            IsEnabled = enabled,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Padding = new Thickness(12, 8, 12, 8),
        };
        AutomationProperties.SetName(button, $"{title}, {subtitle}");
        AutomationProperties.SetAutomationId(button, automationId);
        button.Click += (_, _) => open();
        return button;
    }

    /// <summary>Holds a form's <paramref name="fields"/> while <paramref name="control"/> is
    /// held, without a ring: the ring is the form's send button's.</summary>
    internal static void HoldFields(ControlState control, params Control?[] fields)
    {
        foreach (var field in fields)
        {
            if (field is not null)
            {
                field.IsEnabled = control.Enabled;
            }
        }
    }

    /// <summary>
    /// The button that sends a form's fields together, under a line saying what the fields still
    /// leave out. Held while <paramref name="control"/> is, and while the fields leave something
    /// out (<see cref="FormSend.Ready"/>); a ring beside it while the work it started runs.
    /// </summary>
    internal static FormSend FormButton(
        string label, ControlState control, string automationId, Style? style, Action click)
    {
        var button = new Button { Content = label, IsEnabled = control.Enabled };
        if (style is not null)
        {
            button.Style = style;
        }
        AutomationProperties.SetAutomationId(button, automationId);
        button.Click += (_, _) => click();
        var missing = new TextBlock { TextWrapping = TextWrapping.Wrap, Visibility = Visibility.Collapsed };
        AutomationProperties.SetAutomationId(missing, automationId + "_Missing");
        var element = new StackPanel { Spacing = 4 };
        element.Children.Add(missing);
        element.Children.Add(Beside(button, control, automationId));
        return new FormSend(element, button, missing, control);
    }

    /// <summary>A form's send button, from <see cref="FormButton"/>.</summary>
    internal sealed class FormSend(StackPanel element, Button button, TextBlock missing, ControlState control)
    {
        internal StackPanel Element { get; } = element;

        /// <summary>The fields as they stand: <paramref name="leftOut"/> says what they leave
        /// out, null when they can be sent; empty holds the button and says nothing, for a field
        /// with nothing typed yet.</summary>
        internal void Ready(string? leftOut)
        {
            missing.Text = leftOut ?? string.Empty;
            missing.Visibility = string.IsNullOrEmpty(leftOut) ? Visibility.Collapsed : Visibility.Visible;
            button.IsEnabled = control.Enabled && leftOut is null;
        }
    }

    /// <summary>
    /// Whether a form whose fields a button sends together holds edits it has not sent. Kept on the
    /// form's panel (<see cref="FrameworkElement.Tag"/>) so the page can ask it: a redraw waits
    /// while it does, wherever the keyboard is, and <see cref="Sent"/> says when it no longer does.
    /// </summary>
    internal sealed class FormState
    {
        private bool _unsent;

        internal bool Unsent
        {
            get => _unsent;
            set
            {
                var sent = _unsent && !value;
                _unsent = value;
                if (sent)
                {
                    Sent?.Invoke();
                }
            }
        }

        internal event Action? Sent;
    }

    /// <summary>The form state kept on <paramref name="form"/>, made there the first time.</summary>
    internal static FormState Form(FrameworkElement form)
    {
        if (form.Tag is not FormState state)
        {
            state = new FormState();
            form.Tag = state;
        }
        return state;
    }

    /// <summary>
    /// A text box named <paramref name="name"/>, which the page's own heading stands above, and
    /// which tells <paramref name="commit"/> what was typed on Enter,
    /// when it loses focus and when the page is redrawn without it, and only when it differs from
    /// what it last told, starting from <paramref name="text"/>: never on every keystroke, which
    /// would store a half-typed value and redraw the page under the cursor, and never twice for
    /// one edit, as Enter and then the focus leaving would. A redraw for another change takes the
    /// box away; the core runs what was typed once that change ends.
    /// </summary>
    /// <remarks>With <paramref name="wraps"/>, the box takes the page's width and wraps a long text
    /// over several lines rather than cutting it off; Enter still sends it rather than starting a
    /// new line, so it is one paragraph however long.</remarks>
    internal static StackPanel TextBox(
        string name, string text, ControlState control, string automationId, Action<string> commit, bool wraps = false)
    {
        var box = new TextBox
        {
            PlaceholderText = name,
            Text = text,
            MinWidth = 260,
            HorizontalAlignment = HorizontalAlignment.Left,
            IsEnabled = control.Enabled,
        };
        if (wraps)
        {
            box.TextWrapping = TextWrapping.Wrap;
            box.MinHeight = 72;
            box.HorizontalAlignment = HorizontalAlignment.Stretch;
        }
        AutomationProperties.SetName(box, name);
        AutomationProperties.SetAutomationId(box, automationId);
        var sent = new SentText { Text = text };
        box.Tag = sent;
        void Send()
        {
            if (box.Text != sent.Text)
            {
                sent.Text = box.Text;
                commit(sent.Text);
            }
        }
        box.LostFocus += (_, _) => Send();
        box.Unloaded += (_, _) => Send();
        box.KeyDown += (_, e) =>
        {
            if (e.Key == Windows.System.VirtualKey.Enter)
            {
                // Unhandled, Enter goes on to the dialog the page sits in and presses its default
                // button, which closes Settings.
                e.Handled = true;
                Send();
            }
        };
        return Beside(box, control, automationId);
    }

    /// <summary>The text box in a line <see cref="TextBox"/> drew.</summary>
    internal static TextBox BoxIn(StackPanel line) => (TextBox)line.Children[0];

    /// <summary>
    /// A check box over <paramref name="label"/>, ticked as <paramref name="done"/> says, held
    /// while <paramref name="control"/> is. <paramref name="tick"/> is told the person's tick, and
    /// only when it differs from what was drawn; the record's next answer draws it again.
    /// </summary>
    internal static StackPanel CheckBox(
        string label, bool done, ControlState control, string automationId, Action<bool> tick)
    {
        var box = new CheckBox
        {
            Content = new TextBlock { Text = label, TextWrapping = TextWrapping.Wrap },
            IsChecked = done,
            IsEnabled = control.Enabled,
        };
        AutomationProperties.SetName(box, label);
        AutomationProperties.SetAutomationId(box, automationId);
        // Checked and Unchecked rather than Click, so a toggle through UI Automation, as assistive
        // technology makes one, reaches the page as a click does.
        void Ticked()
        {
            if ((box.IsChecked == true) != done)
            {
                tick(box.IsChecked == true);
            }
        }
        box.Checked += (_, _) => Ticked();
        box.Unchecked += (_, _) => Ticked();
        return Beside(box, control, automationId);
    }

    /// <summary>Whether <paramref name="box"/>, a text box drawn here, holds text it has not sent,
    /// which a redraw of its page would take away.</summary>
    internal static bool HoldsUnsentText(Microsoft.UI.Xaml.Controls.TextBox box) =>
        box.Tag is SentText sent && box.Text != sent.Text;

    /// <summary>What a text box last told its page, kept on the box so the page can ask.</summary>
    private sealed class SentText
    {
        internal required string Text { get; set; }
    }

    /// <summary>
    /// A combo box under its header: <paramref name="labels"/> listed, <paramref name="selected"/>
    /// shown. <paramref name="pick"/> is told the position the person picked, and only when it
    /// differs from <paramref name="selected"/>, and only while it is enabled; with
    /// <paramref name="quiet"/>, it keeps its usual look while held quietly.
    /// </summary>
    internal static StackPanel ComboBox(
        string header, IReadOnlyList<string> labels, int selected, ControlState control, string automationId,
        Action<int> pick, QuietHold? quiet = null)
    {
        var box = new ComboBox { Header = header, MinWidth = 260 };
        Look(box, control, quiet, automationId);
        AutomationProperties.SetName(box, header);
        AutomationProperties.SetAutomationId(box, automationId);
        foreach (var label in labels)
        {
            box.Items.Add(label);
        }
        box.SelectedIndex = selected;
        box.SelectionChanged += (_, _) =>
        {
            if (box.SelectedIndex < 0 || box.SelectedIndex == selected)
            {
                return;
            }
            if (control.Enabled)
            {
                pick(box.SelectedIndex);
            }
            else
            {
                box.SelectedIndex = selected;
            }
        };
        return Beside(box, control, automationId);
    }

    /// <summary>
    /// A single choice under its header, <paramref name="labels"/> side by side in one row, the
    /// segmented control's equivalent. <paramref name="pick"/> is told the position the person
    /// picked, and only when it differs from <paramref name="selected"/>.
    /// </summary>
    internal static StackPanel RadioButtons(
        string header, IReadOnlyList<string> labels, int selected, ControlState control, string automationId,
        Action<int> pick)
    {
        var choice = new RadioButtons { Header = header, MaxColumns = labels.Count, IsEnabled = control.Enabled };
        AutomationProperties.SetName(choice, header);
        AutomationProperties.SetAutomationId(choice, automationId);
        foreach (var label in labels)
        {
            choice.Items.Add(label);
        }
        choice.SelectedIndex = selected;
        choice.SelectionChanged += (_, _) =>
        {
            if (choice.SelectedIndex >= 0 && choice.SelectedIndex != selected)
            {
                pick(choice.SelectedIndex);
            }
        };
        return Beside(choice, control, automationId);
    }
}

/// <summary>A switch with its note beneath. The person's flip is told to the page, which answers
/// by drawing the core's next record, or by asking first.</summary>
internal sealed class ControlToggle
{
    private readonly ToggleSwitch _toggle;
    private readonly bool _on;
    private readonly ControlState _control;
    private bool _restoring;

    internal ControlToggle(
        string header, string? note, bool on, ControlState control, string automationId, Action<bool> change)
    {
        _on = on;
        _control = control;
        _toggle = new ToggleSwitch { Header = header, IsOn = on, IsEnabled = control.Enabled };
        AutomationProperties.SetAutomationId(_toggle, automationId);
        var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        line.Children.Add(_toggle);
        line.Children.Add(ControlComponents.Running(control, automationId));
        Element = new StackPanel { Spacing = 2 };
        Element.Children.Add(line);
        if (note is not null)
        {
            Element.Children.Add(new TextBlock { Text = note, TextWrapping = TextWrapping.Wrap, Opacity = 0.7 });
        }
        _toggle.Toggled += (_, _) =>
        {
            if (!_restoring)
            {
                change(_toggle.IsOn);
            }
        };
    }

    internal StackPanel Element { get; }

    /// <summary>Holds the switch where the person left it while a question about it is open.</summary>
    internal void Hold() => _toggle.IsEnabled = false;

    /// <summary>Draws the switch off and held: a question about switching it off is still open
    /// from before the page was drawn again.</summary>
    internal void HoldOff()
    {
        _restoring = true;
        _toggle.IsOn = false;
        _restoring = false;
        Hold();
    }

    /// <summary>Puts the switch back where the core drew it: the question was answered no.</summary>
    internal void Restore()
    {
        _restoring = true;
        _toggle.IsOn = _on;
        _restoring = false;
        _toggle.IsEnabled = _control.Enabled;
    }
}

/// <summary>Asks before a change that deletes something or moves a charge: <paramref name="action"/>
/// does it, <paramref name="dismiss"/> (Cancel unless given) does not. Collapsed until
/// <see cref="Show"/>; either answer collapses it again.</summary>
internal sealed class ConfirmPanel
{
    private readonly Button _confirm;

    internal ConfirmPanel(
        string title, string message, string action, string automationId, Action<bool> answer, string? dismiss = null)
    {
        Element = new StackPanel { Spacing = 8, Visibility = Visibility.Collapsed };
        Element.Children.Add(new TextBlock { Text = title, FontWeight = FontWeights.SemiBold });
        var text = new TextBlock { Text = message, TextWrapping = TextWrapping.Wrap };
        AutomationProperties.SetAutomationId(text, automationId + "Message");
        Element.Children.Add(text);
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        var cancel = new Button { Content = dismiss ?? L10n.ActionCancel() };
        AutomationProperties.SetAutomationId(cancel, automationId + "Cancel");
        _confirm = new Button { Content = action };
        AutomationProperties.SetAutomationId(_confirm, automationId + "Confirm");
        buttons.Children.Add(cancel);
        buttons.Children.Add(_confirm);
        Element.Children.Add(buttons);
        cancel.Click += (_, _) =>
        {
            Element.Visibility = Visibility.Collapsed;
            answer(false);
        };
        _confirm.Click += (_, _) =>
        {
            Element.Visibility = Visibility.Collapsed;
            answer(true);
        };
    }

    internal StackPanel Element { get; }

    /// <summary>Whether the action can be pressed: held while another change runs, as the control
    /// it asks about is. Cancel always can.</summary>
    internal bool Enabled
    {
        set => _confirm.IsEnabled = value;
    }

    internal void Show() => Element.Visibility = Visibility.Visible;
}
