// The display pickers, first day of the week, the 12/24-hour clock, and the default horizon,
// the Windows twin of Android's SettingsCalendar.kt. The week start, the horizon and the default
// calendar fill Settings → Calendar; the clock is built here beside them (the three are one family) but drawn by
// BuildGeneral, because it spans mail AND calendar and every platform files it under General
// (docs/settings.md). Split into its own partial to keep SettingsView.cs under the 500-line
// limit.
//
// All three are persisted in the **core**, not here: three clients disagreeing about which day a week
// starts on silently shifts every column of the grid (docs/calendar.md §3), and the clock must read
// the same in mail and calendar. This file only draws the pickers; the core owns the values, the
// defaults, the clamps and the horizons offered. Each pick writes back through the model,
// the core re-signals Settings + Calendar, and the calendar re-applies (CalendarView reacts to
// MailboxModel.DisplaySettingsVersion).
using System.Globalization;
using Allodia.Mailcal.Services;
using CommunityToolkit.WinUI.Controls;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    private UIElement BuildCalendar()
    {
        if (_model.CalendarDisplaySettings() is not { } display)
        {
            // No core yet (no account connected), nothing to configure.
            return new TextBlock
            {
                Text = L10n.SettingsAccountsEmpty(),
                TextWrapping = TextWrapping.Wrap,
                Opacity = 0.7,
            };
        }

        // First day of the week, the one setting that shifts every column of the grid if wrong.
        var week = "week-start";
        var weekRadios = new List<RadioButton>
        {
            Radio(
                L10n.SettingsWeekStartMonday(), week, display.WeekStart == WeekStart.Monday,
                () => _model.SetWeekStart(WeekStart.Monday)),
            Radio(
                L10n.SettingsWeekStartSunday(), week, display.WeekStart == WeekStart.Sunday,
                () => _model.SetWeekStart(WeekStart.Sunday)),
        };

        // The default horizon, the same number a settled pinch lands on, so the two controls are one
        // setting rather than two that drift apart. The core lists the choices, the one a pinch left
        // between two stops included.
        var horizon = "horizon";
        var horizonRadios = new List<RadioButton>();
        foreach (var hours in display.VisibleHoursChoices)
        {
            horizonRadios.Add(Radio(
                L10n.SettingsHorizonHours(hours.ToString(CultureInfo.InvariantCulture)),
                horizon,
                display.VisibleHours == hours,
                () => _model.SetCalendarVisibleHours(hours)));
        }

        return Section(
            null,
            ChoiceExpander("\uE787", L10n.SettingsWeekStartHeading(), L10n.SettingsWeekStartDescription(), weekRadios),
            ChoiceExpander("\uE71E", L10n.SettingsHorizonHeading(), L10n.SettingsHorizonDescription(), horizonRadios),
            DefaultCalendarExpander());
    }

    // The default-calendar group, refilled when the calendars a new event can go on change. A
    // change of default alone moves the check in place: a redraw would take the radio from under
    // the person who just pressed it, with their keyboard focus.
    private StackPanel? _defaultCalendars;
    private string? _defaultCalendarsDrawn;
    private readonly Dictionary<(string Account, string Id), RadioButton> _defaultCalendarRadios = [];

    private TextBlock? _defaultCalendarValue;

    // The card shows the checked calendar's name in its header, refilled with the list.
    private SettingsExpander DefaultCalendarExpander()
    {
        _defaultCalendars = new StackPanel();
        _defaultCalendarsDrawn = null;
        _defaultCalendarValue = ValueText();
        var expander = Expander(
            "\uE8BF", L10n.SettingsDefaultCalendarHeading(), L10n.SettingsDefaultCalendarDescription(),
            [Item(_defaultCalendars)], _defaultCalendarValue);
        RefreshDefaultCalendars();
        return expander;
    }

    private void ShowDefaultCalendar()
    {
        if (_defaultCalendarValue is { } value)
        {
            value.Text = _defaultCalendarRadios.Values.FirstOrDefault(radio => radio.IsChecked == true)?.Content as string
                ?? string.Empty;
        }
    }

    // Which calendar a new event is filed on. The checked row is the core's IsDefault, which it
    // resolves against the calendars that exist and can be written, so no fallback is kept here.
    private void RefreshDefaultCalendars()
    {
        if (_defaultCalendars is not { } host)
        {
            return;
        }
        var offered = _model.NewEventCalendars();
        var drawn = SettingsCalendarPages.DefaultCalendarsFingerprint(offered);
        if (drawn == _defaultCalendarsDrawn)
        {
            MoveDefaultCalendar(offered);
            ShowDefaultCalendar();
            return;
        }
        _defaultCalendarsDrawn = drawn;
        _defaultCalendarRadios.Clear();
        host.Children.Clear();
        if (offered is not { Groups.Length: > 0 })
        {
            host.Children.Add(Description(L10n.SettingsDefaultCalendarNone()));
            ShowDefaultCalendar();
            return;
        }
        var stack = new StackPanel { Spacing = 4 };
        foreach (var group in offered.Groups)
        {
            if (offered.Named)
            {
                stack.Children.Add(new TextBlock { Text = group.Address, Margin = new Thickness(0, 8, 0, 0) });
            }
            foreach (var calendar in group.Calendars)
            {
                var radio = Radio(
                    calendar.Name, "default-calendar", calendar.IsDefault,
                    () => _model.SetDefaultCalendar(calendar.Account, calendar.Id));
                AutomationProperties.SetAutomationId(radio, $"DefaultCalendar_{calendar.Account}_{calendar.Id}");
                radio.Checked += (_, _) => ShowDefaultCalendar();
                _defaultCalendarRadios[(calendar.Account, calendar.Id)] = radio;
                stack.Children.Add(radio);
            }
        }
        host.Children.Add(stack);
        ShowDefaultCalendar();
    }

    /// <summary>Checks the core's default without storing it again: it is what the core already
    /// holds.</summary>
    private void MoveDefaultCalendar(NewEventCalendars? offered)
    {
        var was = _rebuilding;
        _rebuilding = true;
        try
        {
            foreach (var calendar in (offered?.Groups ?? []).SelectMany(group => group.Calendars))
            {
                if (_defaultCalendarRadios.TryGetValue((calendar.Account, calendar.Id), out var radio)
                    && radio.IsChecked != calendar.IsDefault)
                {
                    radio.IsChecked = calendar.IsDefault;
                }
            }
        }
        finally
        {
            _rebuilding = was;
        }
    }

    // The 12/24-hour clock group, drawn by BuildGeneral, under General, not Calendar, because it
    // spans mail AND calendar (one app must not disagree with itself) and macOS/Android file it
    // the same way. Null until a core exists (no account connected), in which case General simply
    // omits it.
    private UIElement? TimeFormatGroup()
    {
        if (_model.CalendarDisplaySettings() is not { } display)
        {
            return null;
        }
        var clock = "time-format";
        var clockRadios = new List<RadioButton>
        {
            Radio(
                L10n.SettingsTimeFormat24(), clock, display.TimeFormat == TimeFormat.TwentyFourHour,
                () => _model.SetTimeFormat(TimeFormat.TwentyFourHour)),
            Radio(
                L10n.SettingsTimeFormat12(), clock, display.TimeFormat == TimeFormat.TwelveHour,
                () => _model.SetTimeFormat(TimeFormat.TwelveHour)),
        };
        return ChoiceExpander("\uE823", L10n.SettingsTimeFormatHeading(), L10n.SettingsTimeFormatDescription(), clockRadios);
    }
}
