// An event's time in the flyout, the editor window (docs/event-editor.md §2) and the scheduling
// assistant: the start's day and time, "to", and the end's, with All day under them where the view
// offers it. A time is picked from the core's lists, the end's each with how long the event would
// last, or typed and read by the core (event_time_parse); a text that names no time is marked and
// put back when the field is left. Every change goes to the core, which moves the end with the
// start. The compact flyout shows the end's day only when
// the event spans days or is all day.
using System;
using System.Globalization;
using System.Linq;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Controls;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Dialogs;

/// <summary>The time controls over one draft.</summary>
internal sealed class EventTimeRow
{
    private readonly EventDraftEditor _editor;
    private readonly bool _use24Hour;
    private readonly bool _compact;
    private readonly ToggleSwitch _allDay;
    private readonly CalendarDatePicker _startDate = DateEntry.Picker();
    private readonly CalendarDatePicker _endDate = DateEntry.Picker();
    private readonly ComboBox _startTime = new() { MinWidth = 110, IsEditable = true };
    private readonly ComboBox _endTime = new() { MinWidth = 170, IsEditable = true };
    private readonly TextBlock _to = new() { VerticalAlignment = VerticalAlignment.Center };
    private StackPanel? _view;

    // The lists as last filled, so a redraw that changes nothing in them keeps them as they are.
    private string _startKey = string.Empty;
    private string _endKey = string.Empty;

    // Set while the controls are written from the draft, so their change events send nothing back.
    private bool _drawing;

    internal EventTimeRow(EventDraftEditor editor, bool use24Hour, bool compact)
    {
        _editor = editor;
        _use24Hour = use24Hour;
        _compact = compact;
        _allDay = ControlComponents.BareSwitch(editor.View.AllDay);
        _allDay.OnContent = _allDay.OffContent = L10n.CalendarAllDay();
        AutomationProperties.SetName(_allDay, L10n.CalendarAllDay());
        AutomationProperties.SetAutomationId(_allDay, "EventAllDay");
        _to.Text = L10n.EventTimeTo();
        Name(_startDate, L10n.EventStartDate(), "EventStartDate");
        Name(_endDate, L10n.EventEndDate(), "EventEndDate");
        Name(_startTime, L10n.EventStartTime(), "EventStartTime");
        Name(_endTime, L10n.EventEndTime(), "EventEndTime");

        _allDay.Toggled += (_, _) => Send(new EventDraftChange.AllDay(_allDay.IsOn));
        _startDate.DateChanged += (_, e) => Picked(e.NewDate, day => new EventDraftChange.StartDate(day));
        _endDate.DateChanged += (_, e) => Picked(e.NewDate, day => new EventDraftChange.EndDate(day));
        _startTime.SelectionChanged += (_, _) =>
        {
            if (_editor.View.StartChoices.ElementAtOrDefault(_startTime.SelectedIndex) is { } choice)
            {
                Send(new EventDraftChange.StartTime(choice.Minutes));
            }
        };
        _endTime.SelectionChanged += (_, _) =>
        {
            if (_editor.View.EndChoices.ElementAtOrDefault(_endTime.SelectedIndex) is { DurationMinutes: { } after })
            {
                Send(new EventDraftChange.EndAfter(after));
            }
        };

        Typed(_startTime, minutes => new EventDraftChange.StartTime(minutes));
        Typed(_endTime, minutes => new EventDraftChange.EndTime(minutes));

        Span = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        Span.Children.Add(_startDate);
        Span.Children.Add(_startTime);
        Span.Children.Add(_to);
        Span.Children.Add(_endDate);
        Span.Children.Add(_endTime);
        editor.Changed += Draw;
        Draw();
    }

    /// <summary>The start and the end on one line, for a form that places All day itself.</summary>
    internal StackPanel Span { get; }

    /// <summary>The All day switch, for a form that places it itself.</summary>
    internal ToggleSwitch AllDaySwitch => _allDay;

    /// <summary>The span with All day under it, as the event forms place them. Use either this or
    /// <see cref="Span"/> and <see cref="AllDaySwitch"/>: a control has one parent.</summary>
    internal StackPanel View => _view ??= new StackPanel { Spacing = 8, Children = { Span, _allDay } };

    /// <summary>Stops following the draft: the form has closed.</summary>
    internal void Detach() => _editor.Changed -= Draw;

    private static void Name(FrameworkElement control, string name, string id)
    {
        AutomationProperties.SetName(control, name);
        AutomationProperties.SetAutomationId(control, id);
    }

    private void Send(EventDraftChange change)
    {
        if (!_drawing)
        {
            _editor.Apply(change);
        }
    }

    // A typed time goes to the core as the minutes it reads; one it cannot read marks the field
    // until the field is left, when what the draft holds is put back.
    private void Typed(ComboBox box, Func<uint, EventDraftChange> change)
    {
        var normal = box.BorderBrush;
        box.TextSubmitted += (_, e) =>
        {
            e.Handled = true;
            if (MailcalBindingsMethods.EventTimeParse(e.Text) is { } minutes)
            {
                box.BorderBrush = normal;
                Send(change(minutes));
                Draw();
                box.Text = box.SelectedItem as string ?? box.Text;
            }
            else if (box.Resources.TryGetValue("SystemFillColorCriticalBrush", out var critical)
                || Application.Current.Resources.TryGetValue("SystemFillColorCriticalBrush", out critical))
            {
                box.BorderBrush = (Microsoft.UI.Xaml.Media.Brush)critical;
            }
        };
        // A text the core could not read is handed in before the field reports leaving it, so this
        // runs after it. Opening the list moves the keyboard into it, which is not leaving.
        box.LostFocus += (_, _) =>
        {
            if (box.IsDropDownOpen)
            {
                return;
            }
            box.BorderBrush = normal;
            box.Text = box.SelectedItem as string ?? string.Empty;
        };
    }

    // A cleared picker says nothing to the core and is drawn back.
    private void Picked(DateTimeOffset? date, Func<string, EventDraftChange> change)
    {
        if (_drawing)
        {
            return;
        }
        if (date is { } day)
        {
            _editor.Apply(change(EventDraftEditor.Day(new DateTime(day.Year, day.Month, day.Day))));
        }
        else
        {
            Draw();
        }
    }

    private void Draw()
    {
        _drawing = true;
        try
        {
            var view = _editor.View;
            _allDay.IsOn = view.AllDay;
            _allDay.Visibility = view.OffersAllDay ? Visibility.Visible : Visibility.Collapsed;
            _startDate.Date = Offset(view.StartDate);
            _endDate.Date = Offset(view.EndDate);
            var endDay = !_compact || view.SpansDays || view.AllDay;
            _endDate.Visibility = endDay ? Visibility.Visible : Visibility.Collapsed;
            var times = view.AllDay ? Visibility.Collapsed : Visibility.Visible;
            _startTime.Visibility = _endTime.Visibility = times;
            _to.Visibility = view.AllDay && !endDay ? Visibility.Collapsed : Visibility.Visible;
            if (view.AllDay)
            {
                return;
            }
            var culture = CultureInfo.CurrentCulture;
            Fill(_startTime, ref _startKey, [.. view.StartChoices.Select(c => Clock(c.Minutes, culture))]);
            _startTime.SelectedIndex = Array.FindIndex(view.StartChoices, c => c.Minutes == view.StartMinutes);
            // An end the list does not hold (before the start, or more than a day after) is listed
            // as it is, after the choices.
            var ends = view.EndChoices.Select(c => Entry(c, culture)).ToList();
            if (view.EndChoice is null)
            {
                ends.Add(Clock(view.EndMinutes, culture));
            }
            Fill(_endTime, ref _endKey, [.. ends]);
            _endTime.SelectedIndex = view.EndChoice is { } index ? (int)index : ends.Count - 1;
        }
        finally
        {
            _drawing = false;
        }
    }

    private static void Fill(ComboBox box, ref string key, string[] labels)
    {
        var next = string.Join('\n', labels);
        if (next == key)
        {
            return;
        }
        key = next;
        box.SelectedIndex = -1;
        box.Items.Clear();
        foreach (var label in labels)
        {
            box.Items.Add(label);
        }
    }

    private string Clock(uint minutes, CultureInfo culture) =>
        CalendarFormat.ClockTime((int)minutes, _use24Hour, culture);

    private string Entry(EventTimeChoice choice, CultureInfo culture) => choice.DurationMinutes is { } length
        ? $"{Clock(choice.Minutes, culture)} ({CalendarFormat.Duration(length, L10n.EventDurationMinutes, L10n.EventDurationHours, L10n.EventDurationHoursMinutes)})"
        : Clock(choice.Minutes, culture);

    // The picker shows the day the draft holds: midnight of it in the local offset, never converted.
    private static DateTimeOffset Offset(string day)
    {
        var at = EventDraftEditor.Wall(day, 0);
        return new DateTimeOffset(at, TimeZoneInfo.Local.GetUtcOffset(at));
    }
}
