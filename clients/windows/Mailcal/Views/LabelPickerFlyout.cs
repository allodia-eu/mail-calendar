// The label picker over a selection of one account (docs/labels.md rules 24 to 26): every label
// the core lists for it, each a check box ticked, clear or indeterminate as the core says, then
// New label…. The core is asked off the UI thread (docs/waiting.md rule 4), and asked again while
// the picker is open whenever it publishes, so a box shows the core's state and never a flip of
// its own: a press sends what the core says it does and the box goes back to the core's answer
// until the next one. An answer of the same labels updates the boxes in place, which keeps the
// keyboard focus where it was.

using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Dialogs;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

internal sealed class LabelPickerFlyout
{
    private readonly MailboxModel _model;
    private readonly SelectedRow[] _rows;
    private readonly FrameworkElement _anchor;
    private readonly Flyout _flyout = new() { Placement = Microsoft.UI.Xaml.Controls.Primitives.FlyoutPlacementMode.BottomEdgeAlignedLeft };
    private readonly StackPanel _list = new() { Spacing = 2 };
    private readonly Dictionary<string, (CheckBox Box, PickerLabel Label)> _boxes = [];
    private LabelPicker? _shown;
    private int _asked;
    private bool _drawing;
    private bool _open;

    private LabelPickerFlyout(MailboxModel model, SelectedRow[] rows, FrameworkElement anchor)
    {
        _model = model;
        _rows = rows;
        _anchor = anchor;
    }

    /// <summary>Opens the picker over <paramref name="rows"/> beside <paramref name="anchor"/>,
    /// once the core has answered; where it offers none, nothing opens.</summary>
    internal static void Show(MailboxModel model, SelectedRow[] rows, FrameworkElement anchor) =>
        _ = new LabelPickerFlyout(model, rows, anchor).OpenAsync();

    private async Task OpenAsync()
    {
        var picker = await _model.LabelPickerAsync(_rows);
        if (picker is null || _anchor.XamlRoot is null)
        {
            return;
        }
        var body = new StackPanel { Spacing = 8, MinWidth = 240 };
        var title = new TextBlock { Text = L10n.LabelsPickerTitle(), Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"] };
        AutomationProperties.SetHeadingLevel(title, AutomationHeadingLevel.Level2);
        body.Children.Add(title);
        AutomationProperties.SetAutomationId(_list, "LabelPickerList");
        body.Children.Add(new ScrollViewer { Content = _list, MaxHeight = 360, VerticalScrollBarVisibility = ScrollBarVisibility.Auto });
        var create = new Button { Content = L10n.LabelsPickerNew(), HorizontalAlignment = HorizontalAlignment.Stretch };
        AutomationProperties.SetAutomationId(create, "LabelPickerNew");
        create.Click += (_, _) =>
        {
            _flyout.Hide();
            if (_shown is { } shown)
            {
                _ = LabelDialogs.NewOnAsync(_model, _rows, shown.Account, _anchor);
            }
        };
        body.Children.Add(create);
        _flyout.Content = body;
        AutomationProperties.SetAutomationId(_flyout, "LabelPicker");
        Draw(picker);
        _model.RowLabelsMayHaveMoved += AskAgain;
        _model.LabelsChanged += AskAgain;
        _flyout.Closed += (_, _) =>
        {
            _open = false;
            _model.RowLabelsMayHaveMoved -= AskAgain;
            _model.LabelsChanged -= AskAgain;
        };
        _open = true;
        _flyout.ShowAt(_anchor);
    }

    private void AskAgain() => _ = AskAgainAsync();

    private async Task AskAgainAsync()
    {
        var asked = ++_asked;
        var picker = await _model.LabelPickerAsync(_rows);
        if (!_open || asked != _asked)
        {
            return;
        }
        if (picker is null)
        {
            _flyout.Hide();
            return;
        }
        Draw(picker);
    }

    /// <summary>Draws the core's answer: in place where it lists the same labels, else afresh with
    /// the focus put back on the label that held it.</summary>
    private void Draw(LabelPicker picker)
    {
        _shown = picker;
        _drawing = true;
        try
        {
            if (picker.Labels.Select(label => label.Look.Id).SequenceEqual(_boxes.Keys))
            {
                foreach (var label in picker.Labels)
                {
                    var (box, _) = _boxes[label.Look.Id];
                    _boxes[label.Look.Id] = (box, label);
                    Show(box, label);
                }
                return;
            }
            var focused = _boxes.FirstOrDefault(entry => entry.Value.Box.FocusState != FocusState.Unfocused).Key;
            _boxes.Clear();
            _list.Children.Clear();
            foreach (var label in picker.Labels)
            {
                var box = Box(label);
                _boxes[label.Look.Id] = (box, label);
                _list.Children.Add(box);
            }
            if (focused is not null && _boxes.TryGetValue(focused, out var again))
            {
                again.Box.Focus(FocusState.Programmatic);
            }
        }
        finally
        {
            _drawing = false;
        }
    }

    private CheckBox Box(PickerLabel label)
    {
        var dark = _anchor.ActualTheme == ElementTheme.Dark;
        var swatch = LabelsPageRules.SwatchOf(label.Look, dark);
        var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        var dot = new Ellipse
        {
            Width = 12,
            Height = 12,
            Fill = new SolidColorBrush(CalendarColors.Parse(swatch.Background)),
            Stroke = new SolidColorBrush(CalendarColors.Parse(swatch.Border)),
            StrokeThickness = 1,
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetAccessibilityView(dot, AccessibilityView.Raw);
        line.Children.Add(dot);
        line.Children.Add(new TextBlock { Text = label.Look.Name, TextTrimming = TextTrimming.CharacterEllipsis, MaxWidth = 260 });
        var box = new CheckBox { Content = line, IsThreeState = false };
        AutomationProperties.SetName(box, label.Look.Name);
        AutomationProperties.SetAutomationId(box, $"LabelPicker_{label.Look.Id}");
        Show(box, label);
        // Every change a person makes is a press, whichever state it went to: the core says what a
        // press does. Checked, Unchecked and Indeterminate rather than Click, so a toggle through
        // UI Automation, as assistive technology makes one, is a press too.
        box.Checked += (_, _) => Pressed(label.Look.Id);
        box.Unchecked += (_, _) => Pressed(label.Look.Id);
        box.Indeterminate += (_, _) => Pressed(label.Look.Id);
        return box;
    }

    /// <summary>Puts the core's state on <paramref name="box"/>; a mixed one is said as such.</summary>
    private static void Show(CheckBox box, PickerLabel label)
    {
        box.IsChecked = LabelsPageRules.Checked(label.State);
        AutomationProperties.SetHelpText(box, label.State == LabelState.Mixed ? L10n.LabelsMixed() : string.Empty);
    }

    private void Pressed(string id)
    {
        if (_drawing || !_boxes.TryGetValue(id, out var entry))
        {
            return;
        }
        var (add, remove) = LabelsPageRules.Press(entry.Label);
        _model.SetLabels(_rows, add, remove);
        // Back to the core's state until it answers again: never a flip of this box's own.
        _ = entry.Box.DispatcherQueue.TryEnqueue(() =>
        {
            if (_boxes.TryGetValue(id, out var now))
            {
                _drawing = true;
                Show(now.Box, now.Label);
                _drawing = false;
            }
        });
        AskAgain();
    }
}
