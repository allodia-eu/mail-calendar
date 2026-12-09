// Under the scheduling assistant's timeline (docs/scheduling-assistant.md, rules 5, 11 and 12): the
// line saying whether everyone is free, the legend naming every kind the timeline draws, and the
// suggested times, each of which sets the editor's start and end. Every answer is the core's; this
// file words it.
using System;
using System.Globalization;
using System.Linq;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

/// <summary>The summary, the legend and the suggestions.</summary>
internal sealed class SchedulingFooter
{
    private static readonly SchedulingBlockKind[] Kinds =
    [
        SchedulingBlockKind.Busy,
        SchedulingBlockKind.Tentative,
        SchedulingBlockKind.OutOfOffice,
        SchedulingBlockKind.WorkingElsewhere,
        SchedulingBlockKind.Unavailable,
        SchedulingBlockKind.ThisMeeting,
        SchedulingBlockKind.NoInformation,
    ];

    private readonly ThemeBrushes _brushes;
    private readonly StackPanel _panel = new() { Spacing = 12, Margin = new Thickness(0, 12, 0, 0) };
    private readonly TextBlock _summary = new()
    {
        Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"],
        TextWrapping = TextWrapping.Wrap,
    };
    private readonly FlowPanel _legend = new() { Spacing = 16, LineSpacing = 6 };
    private readonly FlowPanel _suggestions = new() { Spacing = 8, LineSpacing = 8 };

    internal SchedulingFooter(ThemeBrushes brushes)
    {
        _brushes = brushes;
        AutomationProperties.SetAutomationId(_summary, "SchedulingSummary");
        AutomationProperties.SetAutomationId(_legend, "SchedulingLegend");
        AutomationProperties.SetAutomationId(_suggestions, "SchedulingSuggestions");
        _panel.Children.Add(_summary);
        _panel.Children.Add(_legend);
        _panel.Children.Add(new TextBlock
        {
            Text = L10n.SchedulingSuggestionsTitle(),
            Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"],
            Margin = new Thickness(0, 4, 0, 0),
        });
        _panel.Children.Add(_suggestions);
        _legend.ActualThemeChanged += (_, _) => DrawLegend();
        DrawLegend();
    }

    internal FrameworkElement View => _panel;

    /// <summary>A suggested time was chosen: its start and end, as the editor's wall clock.</summary>
    internal event Action<SchedulingSuggestion>? Chosen;

    /// <summary>Draws what <paramref name="snapshot"/> says. <paramref name="settled"/> is false while
    /// a row is still being asked about, when no suggestion can be made yet.</summary>
    internal void Draw(SchedulingSnapshot snapshot, bool allDay, bool use24Hour, bool settled)
    {
        _summary.Text = snapshot.EveryoneFree switch
        {
            true => L10n.SchedulingEveryoneFree(),
            false => L10n.SchedulingSomeoneBusy(),
            null => L10n.SchedulingNotEveryoneChecked(),
        };
        _suggestions.Children.Clear();
        for (var i = 0; i < snapshot.Suggestions.Length; i++)
        {
            _suggestions.Children.Add(Suggestion(snapshot.Suggestions[i], i, use24Hour));
        }
        // Said only where an answer could rule times out: with no required person or room
        // answered, the core looks for no time (rule 12) and the summary already says why.
        var decided = snapshot.Rows.Any(row =>
            row.Group is SchedulingGroup.Required or SchedulingGroup.Rooms
            && row.State is SchedulingRowState.Answered);
        if (snapshot.Suggestions.Length == 0 && settled && !allDay && decided)
        {
            var none = Secondary(L10n.SchedulingSuggestionsNone());
            AutomationProperties.SetAutomationId(none, "SchedulingSuggestionsNone");
            _suggestions.Children.Add(none);
        }
    }

    private Button Suggestion(SchedulingSuggestion suggestion, int index, bool use24Hour)
    {
        var culture = CultureInfo.CurrentCulture;
        var start = EventEditorState.ParseWall(suggestion.Start);
        var when = $"{start.ToString("dddd d MMMM", culture)}, "
            + CalendarFormat.TimeRange(suggestion.StartMinutes, suggestion.EndMinutes, use24Hour, culture);
        var content = new StackPanel { Spacing = 1 };
        content.Children.Add(new TextBlock { Text = when });
        var notes = new System.Collections.Generic.List<string>();
        if (suggestion.OptionalBusy > 0)
        {
            notes.Add(L10n.SchedulingSuggestionOptionalBusy((int)suggestion.OptionalBusy));
        }
        if (suggestion.NotChecked > 0)
        {
            notes.Add(L10n.SchedulingSuggestionNotChecked((int)suggestion.NotChecked));
        }
        if (notes.Count > 0)
        {
            content.Children.Add(Secondary(string.Join(" · ", notes)));
        }
        var button = new Button
        {
            Content = content,
            HorizontalAlignment = HorizontalAlignment.Left,
            HorizontalContentAlignment = HorizontalAlignment.Left,
            MaxWidth = 420,
        };
        AutomationProperties.SetAutomationId(button, $"SchedulingSuggestion:{index}");
        AutomationProperties.SetName(button, notes.Count > 0 ? $"{when}, {string.Join(", ", notes)}" : when);
        button.Click += (_, _) => Chosen?.Invoke(suggestion);
        return button;
    }

    // Every kind the timeline draws, drawn the way it draws it: the same palette, the same hatch.
    private void DrawLegend()
    {
        var palette = SchedulingPalette.Of(_legend.ActualTheme == ElementTheme.Dark);
        _legend.Children.Clear();
        foreach (var kind in Kinds)
        {
            var colour = palette.Of(kind);
            var swatch = new Grid { Width = 22, Height = 14, VerticalAlignment = VerticalAlignment.Center };
            swatch.Children.Add(new Border
            {
                Background = new SolidColorBrush(palette.Fill(kind)),
                BorderBrush = SchedulingPalette.Outlined(kind) ? new SolidColorBrush(colour) : null,
                BorderThickness = new Thickness(SchedulingPalette.Outlined(kind) ? 1.5 : 0),
                CornerRadius = new CornerRadius(3),
            });
            if (SchedulingPalette.Hatched(kind))
            {
                swatch.Children.Add(CalendarHold.HatchSwatch(
                    new SolidColorBrush(kind == SchedulingBlockKind.NoInformation ? SchedulingPalette.Faded(colour, 140) : colour),
                    22, 14));
            }
            var entry = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            entry.Children.Add(swatch);
            entry.Children.Add(new TextBlock { Text = SchedulingSpoken.Kind(kind), VerticalAlignment = VerticalAlignment.Center });
            AutomationProperties.SetAutomationId(entry, $"SchedulingLegend:{kind}");
            _legend.Children.Add(entry);
        }
    }

    private TextBlock Secondary(string text) => new()
    {
        Text = text,
        Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
        Foreground = _brushes.Of(ThemePalette.SecondaryText),
        TextWrapping = TextWrapping.Wrap,
    };
}
