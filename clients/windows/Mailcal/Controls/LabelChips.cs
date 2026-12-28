// A message's labels as chips (docs/labels.md rules 21 and 29): each in the swatch the core gave it
// for the theme the chip is in, then "+N" for the labels the core left out. The look is the core's;
// only the shape is decided here, and it is redrawn when the theme changes.
//
// On a list row a chip is a pointer target and no tab stop: a stop per label on every row would bury
// the list's own keyboard path, so its press is taken from the row (the row neither selects nor
// opens) and the keyboard reaches a label's search from the reading header. In the header each chip
// is a button, a tab stop at full target size for touch.

using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;

namespace Allodia.Mailcal.Controls;

/// <summary>A row of label chips; pressing one searches for the mail carrying it.</summary>
public sealed partial class LabelChips : StackPanel
{
    /// <summary>Identifies the <see cref="Labels"/> property.</summary>
    public static readonly DependencyProperty LabelsProperty = DependencyProperty.Register(
        nameof(Labels), typeof(object), typeof(LabelChips), new PropertyMetadata(null, OnChanged));

    /// <summary>Identifies the <see cref="InHeader"/> property.</summary>
    public static readonly DependencyProperty InHeaderProperty = DependencyProperty.Register(
        nameof(InHeader), typeof(bool), typeof(LabelChips), new PropertyMetadata(false, OnChanged));

    // The height a header chip's button reaches, the platform's touch target.
    private const double HeaderTarget = 40;

    private bool _drawnDark;

    /// <summary>Creates an empty row of chips.</summary>
    public LabelChips()
    {
        Orientation = Orientation.Horizontal;
        Spacing = 4;
        VerticalAlignment = VerticalAlignment.Center;
        ActualThemeChanged += (_, _) => Draw();
        // A row's template fills its bindings before the container joins the tree, where the theme
        // is still the default rather than the window's.
        Loaded += (_, _) =>
        {
            if (_drawnDark != (ActualTheme == ElementTheme.Dark))
            {
                Draw();
            }
        };
    }

    /// <summary>The labels to draw: a <see cref="RowLabels"/>, or nothing.</summary>
    public object? Labels
    {
        get => GetValue(LabelsProperty);
        set => SetValue(LabelsProperty, value);
    }

    /// <summary>Whether these are a reading header's chips, each a button, rather than a row's.</summary>
    public bool InHeader
    {
        get => (bool)GetValue(InHeaderProperty);
        set => SetValue(InHeaderProperty, value);
    }

    private static void OnChanged(DependencyObject sender, DependencyPropertyChangedEventArgs e) =>
        ((LabelChips)sender).Draw();

    private void Draw()
    {
        Children.Clear();
        _drawnDark = ActualTheme == ElementTheme.Dark;
        if (Labels is not RowLabels { IsEmpty: false } labels)
        {
            Visibility = Visibility.Collapsed;
            return;
        }
        Visibility = Visibility.Visible;
        var words = new LabelsWords(LabelsCatalog.App());
        foreach (var look in labels.Shown)
        {
            var chip = Chip(look.Name, LabelsPageRules.SwatchOf(look, _drawnDark));
            Children.Add(InHeader ? HeaderChip(chip, labels.Account, look, words) : RowChip(chip, labels.Account, look));
        }
        if (labels.More > 0)
        {
            Children.Add(Chip(words.More(labels.More), null));
        }
    }

    /// <summary>A chip in a swatch, or in the theme's neutral fill where it has none.</summary>
    private Border Chip(string text, Swatch? swatch)
    {
        var label = new TextBlock
        {
            Text = text,
            FontSize = 11,
            MaxWidth = 140,
            TextTrimming = TextTrimming.CharacterEllipsis,
            Foreground = swatch is null
                ? new SolidColorBrush(ThemePalette.SecondaryText(_drawnDark))
                : new SolidColorBrush(CalendarColors.Parse(swatch.Text)),
        };
        return new Border
        {
            Child = label,
            Padding = new Thickness(6, 1, 6, 1),
            CornerRadius = new CornerRadius(4),
            BorderThickness = new Thickness(1),
            VerticalAlignment = VerticalAlignment.Center,
            Background = swatch is null
                ? new SolidColorBrush(ThemePalette.CardBackground(_drawnDark))
                : new SolidColorBrush(CalendarColors.Parse(swatch.Background)),
            BorderBrush = swatch is null
                ? new SolidColorBrush(ThemePalette.ControlStroke(_drawnDark))
                : new SolidColorBrush(CalendarColors.Parse(swatch.Border)),
        };
    }

    /// <summary>A row's chip: pressed with the pointer, the press kept from the row beneath. The
    /// row says its labels in its own name, so the chip adds nothing for assistive technology.</summary>
    private static Border RowChip(Border chip, string account, LabelLook look)
    {
        var pressed = false;
        chip.PointerPressed += (_, e) =>
        {
            if (e.GetCurrentPoint(chip).Properties.IsLeftButtonPressed)
            {
                pressed = chip.CapturePointer(e.Pointer);
                e.Handled = true;
            }
        };
        chip.PointerReleased += (_, e) =>
        {
            if (!pressed)
            {
                return;
            }
            pressed = false;
            chip.ReleasePointerCapture(e.Pointer);
            e.Handled = true;
            var at = e.GetCurrentPoint(chip).Position;
            if (at.X >= 0 && at.Y >= 0 && at.X <= chip.ActualWidth && at.Y <= chip.ActualHeight)
            {
                App.Shell?.SearchLabel(account, look.Id);
            }
        };
        chip.PointerCaptureLost += (_, _) => pressed = false;
        // The row's double-click and right-click stay the row's: only a left press is the chip's.
        chip.DoubleTapped += (_, e) => e.Handled = true;
        return chip;
    }

    /// <summary>A header's chip: a button at full target size that the keyboard reaches.</summary>
    private static Button HeaderChip(Border chip, string account, LabelLook look, LabelsWords words)
    {
        var button = new Button
        {
            Content = chip,
            Padding = new Thickness(0),
            MinHeight = HeaderTarget,
            MinWidth = HeaderTarget,
            Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
            BorderThickness = new Thickness(0),
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetName(button, look.Name);
        AutomationProperties.SetHelpText(button, words.Search(look.Name));
        AutomationProperties.SetAutomationId(button, $"HeaderLabel_{look.Id}");
        ToolTipService.SetToolTip(button, words.Search(look.Name));
        button.Click += (_, _) => App.Shell?.SearchLabel(account, look.Id);
        // The chip inside says nothing of its own: the button carries the name.
        AutomationProperties.SetAccessibilityView(chip, AccessibilityView.Raw);
        return button;
    }
}
