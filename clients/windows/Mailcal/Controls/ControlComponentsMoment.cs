// A moment drawn from the core's ControlState (docs/waiting.md), part of the control components: a
// day that may be left empty and, beside a day, a time. The core holds both as wall-clock text
// (YYYY-MM-DD, HH:MM on the 24-hour clock); this draws them in the person's calendar and clock and
// sends back the text, never an instant, so no zone is decided here.

using System;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Controls;

internal static partial class ControlComponents
{
    /// <summary>
    /// One end of a window as a row: its title with a switch that gives it a day
    /// (<paramref name="today"/>) or takes the day away, the words for no day while it has none,
    /// and the day and time pickers while it has one, the time on the 12 or 24-hour clock the
    /// person chose. <paramref name="setDay"/> is told the day picked or null, and
    /// <paramref name="setTime"/> the time picked, each only when it differs from what is drawn and
    /// only while the moment can be used.
    /// </summary>
    internal static StackPanel Moment(
        MomentWords names, AutomaticReplyMoment moment, DateOnly today, bool use24Hour, string automationId,
        Action<string?> setDay, Action<string> setTime, QuietHold? quiet)
    {
        var control = moment.Control;
        var day = AutomaticRepliesPageRules.Day(moment.Date);
        var panel = new StackPanel { Spacing = 8 };

        var row = new Grid { ColumnSpacing = 8 };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var text = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        text.Children.Add(new TextBlock { Text = names.Title, TextWrapping = TextWrapping.Wrap });
        if (day is null)
        {
            var none = new TextBlock { Text = names.None, TextWrapping = TextWrapping.Wrap, Opacity = 0.7 };
            AutomationProperties.SetAutomationId(none, automationId + "_None");
            text.Children.Add(none);
        }
        row.Children.Add(text);
        var ring = Running(control, automationId);
        ring.VerticalAlignment = VerticalAlignment.Center;
        ring.Margin = new Thickness(0);
        Grid.SetColumn(ring, 1);
        row.Children.Add(ring);
        var toggle = new ToggleSwitch { IsOn = day is not null, OnContent = string.Empty, OffContent = string.Empty, MinWidth = 0 };
        Look(toggle, control, quiet, automationId);
        AutomationProperties.SetName(toggle, names.Title);
        AutomationProperties.SetAutomationId(toggle, automationId);
        var restoring = false;
        toggle.Toggled += (_, _) =>
        {
            if (restoring || toggle.IsOn == (day is not null))
            {
                return;
            }
            if (control.Enabled)
            {
                setDay(toggle.IsOn ? AutomaticRepliesPageRules.DayText(today) : null);
                return;
            }
            restoring = true;
            toggle.IsOn = day is not null;
            restoring = false;
        };
        Grid.SetColumn(toggle, 2);
        row.Children.Add(toggle);
        panel.Children.Add(row);

        if (day is { } shown)
        {
            panel.Children.Add(MomentPickers(names, shown, moment.Time, use24Hour, control, automationId, setDay, setTime, quiet));
        }
        return panel;
    }

    /// <summary>The day and the time of a moment that has a day.</summary>
    private static StackPanel MomentPickers(
        MomentWords names, DateOnly day, string? time, bool use24Hour, ControlState control, string automationId,
        Action<string?> setDay, Action<string> setTime, QuietHold? quiet)
    {
        var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        // At local midnight of the day shown, so the day the picker draws is the day the core holds:
        // nothing here converts it to another zone.
        var date = new CalendarDatePicker
        {
            Date = new DateTimeOffset(day.ToDateTime(TimeOnly.MinValue, DateTimeKind.Local)),
            MinWidth = 160,
        };
        Look(date, control, quiet, automationId + "_Day");
        AutomationProperties.SetName(date, names.Day);
        AutomationProperties.SetAutomationId(date, automationId + "_Day");
        date.DateChanged += (_, args) =>
        {
            if (args.NewDate is not { } picked)
            {
                return;
            }
            var next = DateOnly.FromDateTime(picked.DateTime);
            if (next != day && control.Enabled)
            {
                setDay(AutomaticRepliesPageRules.DayText(next));
            }
        };
        line.Children.Add(date);

        var shownTime = AutomaticRepliesPageRules.Time(time);
        var clock = new TimePicker
        {
            ClockIdentifier = use24Hour ? "24HourClock" : "12HourClock",
            Time = shownTime,
            MinWidth = 0,
        };
        Look(clock, control, quiet, automationId + "_Time");
        AutomationProperties.SetName(clock, names.Time);
        AutomationProperties.SetAutomationId(clock, automationId + "_Time");
        clock.SelectedTimeChanged += (_, args) =>
        {
            if (args.NewTime is not { } picked)
            {
                return;
            }
            var next = AutomaticRepliesPageRules.TimeText(picked);
            if (next != AutomaticRepliesPageRules.TimeText(shownTime) && control.Enabled)
            {
                setTime(next);
            }
        };
        line.Children.Add(clock);
        return line;
    }

    /// <summary>Holds an editor hosted in a web view, which has no held state of its own: while
    /// <paramref name="state"/> is held, <paramref name="input"/> takes no pointer, is no tab stop
    /// and gives up the keyboard where it holds it, and <paramref name="frame"/> is drawn dimmed
    /// once <paramref name="quiet"/> says the work has run long enough to show it.</summary>
    internal static void HoldEditor(
        FrameworkElement frame, FrameworkElement input, ControlState state, QuietHold? quiet, string automationId)
    {
        var looksFree = quiet is null ? state.Enabled : quiet.Look.LooksFree(automationId, state);
        input.IsHitTestVisible = state.Enabled;
        input.IsTabStop = state.Enabled;
        frame.Opacity = looksFree ? 1 : 0.5;
        if (!state.Enabled && input.XamlRoot is { } root && ReferenceEquals(FocusManager.GetFocusedElement(root), input))
        {
            FocusManager.TryMoveFocus(FocusNavigationDirection.Next, new FindNextElementOptions { SearchRoot = root.Content });
        }
    }
}
