// The scheduling assistant (docs/scheduling-assistant.md, rule 14), the view a window of its own
// holds: the date, start, end, all day and time zone along the top, the people on the left, one
// timeline to their right, and the summary, legend and suggestions under them.
//
// It edits the editor's own EventEditorState, so the editor shows what was chosen here when the
// window closes. Every change is sent on as it is made (SchedulingSession); the core waits until
// the changes stop, and what is drawn is read from its snapshot on Surface.Scheduling.
using System;
using System.Linq;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

/// <summary>The assistant over one editor's state.</summary>
internal sealed class SchedulingView : Grid
{
    private readonly MailboxModel _model;
    private readonly EventEditorState _state;
    private readonly SchedulingSession _session;
    private readonly ThemeBrushes _brushes;
    private readonly SchedulingPeople _people;
    private readonly SchedulingTimeline _timeline = new();
    private readonly SchedulingFooter _footer;
    private readonly QuietHold _hold = new();
    private readonly DatePicker _startDate = new();
    private readonly TimePicker _startTime = new();
    private readonly DatePicker _endDate = new();
    private readonly TimePicker _endTime = new();
    private readonly ToggleSwitch _allDay;
    private readonly Grid _grid = new() { ColumnSpacing = 12 };
    private readonly TextBlock _notOffered = new() { TextWrapping = TextWrapping.Wrap };
    private readonly TextBlock _refusal = new() { TextWrapping = TextWrapping.Wrap };

    // Set while the pickers are written from the state, so their change events write nothing back.
    private bool _seeding;

    // Set when the chosen time moved by a means other than the drag: the timeline brings it into view.
    private bool _reveal = true;

    internal SchedulingView(MailboxModel model, EventEditorState state, SchedulingSession session)
    {
        _model = model;
        _state = state;
        _session = session;
        _brushes = new ThemeBrushes(this);
        _people = new SchedulingPeople(model, state, _brushes);
        _footer = new SchedulingFooter(_brushes);
        _allDay = ControlComponents.BareSwitch(state.AllDay);
        _allDay.OnContent = _allDay.OffContent = L10n.CalendarAllDay();
        AutomationProperties.SetName(_allDay, L10n.CalendarAllDay());
        _allDay.IsEnabled = state.CanEditForm;
        _startTime.ClockIdentifier = _endTime.ClockIdentifier = model.Use24Hour ? "24HourClock" : "12HourClock";
        Padding = new Thickness(20, 12, 20, 16);
        RowSpacing = 12;
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

        // The people scroll; the summary and the suggestions stay in view under them.
        Children.Add(TopRow());
        var body = new StackPanel { Spacing = 8 };
        body.Children.Add(_notOffered);
        body.Children.Add(_grid);
        body.Children.Add(_refusal);
        var scroller = new ScrollViewer { Content = body, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
        scroller.ViewChanged += (_, _) =>
            _timeline.Pin(scroller.VerticalOffset - _timeline.TransformToVisual(body).TransformPoint(default).Y);
        SetRow(scroller, 1);
        Children.Add(scroller);
        SetRow(_footer.View, 2);
        Children.Add(_footer.View);

        _grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(SchedulingPeople.Width) });
        _grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var people = new StackPanel();
        people.Children.Add(new Border { Height = SchedulingLayout.HeaderHeight });
        people.Children.Add(_people.View);
        _grid.Children.Add(people);
        SetColumn(_timeline, 1);
        _timeline.VerticalAlignment = VerticalAlignment.Top;
        _grid.Children.Add(_timeline);

        AutomationProperties.SetAutomationId(_notOffered, "SchedulingNotOffered");
        AutomationProperties.SetAutomationId(_refusal, "SchedulingRefusal");
        _refusal.Foreground = _brushes.Of(ThemePalette.Critical);
        _refusal.Visibility = Visibility.Collapsed;

        _timeline.Use24Hour = model.Use24Hour;
        _timeline.Span = () => (_state.Start, _state.End);
        _timeline.Moved += (start, end) => SetSpan(start, end, reveal: false);
        _footer.Chosen += suggestion => SetSpan(
            EventEditorState.ParseWall(suggestion.Start), EventEditorState.ParseWall(suggestion.End), reveal: true);
        _people.Refused += check =>
        {
            var said = check switch
            {
                InviteeCheck.NotAnAddress => L10n.EventInviteeNotAnAddress(),
                InviteeCheck.AlreadyInvited => L10n.EventInviteeAlreadyInvited(),
                InviteeCheck.Organiser => L10n.EventInviteeOrganiser(),
                _ => null,
            };
            _refusal.Text = said ?? string.Empty;
            _refusal.Visibility = said is null ? Visibility.Collapsed : Visibility.Visible;
        };
        _people.RoomsWanted += _session.ListRooms;
        _state.Roster.Changed += OnRosterChanged;
        _model.SchedulingChanged += Redraw;
        Seed();
        Redraw();
    }

    /// <summary>Stops following the core and the roster: the window is closing.</summary>
    internal void Teardown()
    {
        _hold.Stop();
        _model.SchedulingChanged -= Redraw;
        _state.Roster.Changed -= OnRosterChanged;
    }

    private void OnRosterChanged() => _session.Changed(_state);

    private Grid TopRow()
    {
        var row = new Grid { ColumnSpacing = 16, RowSpacing = 8 };
        row.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        row.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

        AutomationProperties.SetName(_startDate, L10n.EventStartDate());
        AutomationProperties.SetName(_startTime, L10n.EventStartTime());
        AutomationProperties.SetName(_endDate, L10n.EventEndDate());
        AutomationProperties.SetName(_endTime, L10n.EventEndTime());
        AutomationProperties.SetAutomationId(_startDate, "SchedulingStartDate");
        AutomationProperties.SetAutomationId(_startTime, "SchedulingStartTime");
        AutomationProperties.SetAutomationId(_endDate, "SchedulingEndDate");
        AutomationProperties.SetAutomationId(_endTime, "SchedulingEndTime");
        AutomationProperties.SetAutomationId(_allDay, "SchedulingAllDay");
        row.Children.Add(Labelled(L10n.EventStart(), _startDate, _startTime));
        var end = Labelled(L10n.EventEnd(), _endDate, _endTime);
        SetColumn(end, 1);
        row.Children.Add(end);

        var zone = new TextBlock
        {
            Text = $"{L10n.TzPickerLabel()}: {_session.Zone}",
            VerticalAlignment = VerticalAlignment.Center,
            Foreground = _brushes.Of(ThemePalette.SecondaryText),
        };
        AutomationProperties.SetAutomationId(zone, "SchedulingZone");
        var options = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 16 };
        options.Children.Add(_allDay);
        options.Children.Add(zone);
        SetRow(options, 1);
        SetColumnSpan(options, 3);
        row.Children.Add(options);

        // The pickers take the full width, so the week buttons share the second line, at its end.
        var weeks = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            Spacing = 4,
            VerticalAlignment = VerticalAlignment.Center,
            HorizontalAlignment = HorizontalAlignment.Right,
        };
        SetRow(weeks, 1);
        SetColumnSpan(weeks, 3);
        weeks.Children.Add(WeekButton("", L10n.CalendarPrevWeek(), -SchedulingLayout.WindowDays, "SchedulingPreviousWeek"));
        weeks.Children.Add(WeekButton("", L10n.CalendarNextWeek(), SchedulingLayout.WindowDays, "SchedulingNextWeek"));
        row.Children.Add(weeks);

        _startDate.DateChanged += (_, _) => StartChanged();
        _startTime.TimeChanged += (_, _) => StartChanged();
        _endDate.DateChanged += (_, _) => EndChanged();
        _endTime.TimeChanged += (_, _) => EndChanged();
        _allDay.Toggled += (_, _) =>
        {
            if (_seeding)
            {
                return;
            }
            _state.AllDay = _allDay.IsOn;
            Seed();
            Changed(reveal: true);
        };
        return row;
    }

    private static StackPanel Labelled(string label, DatePicker date, TimePicker time)
    {
        var panel = new StackPanel { Spacing = 4 };
        panel.Children.Add(new TextBlock
        {
            Text = label,
            Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
        });
        var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        line.Children.Add(date);
        line.Children.Add(time);
        panel.Children.Add(line);
        return panel;
    }

    private Button WeekButton(string glyph, string name, int days, string id)
    {
        var button = new Button { Content = new FontIcon { Glyph = glyph, FontSize = 14 } };
        AutomationProperties.SetName(button, name);
        AutomationProperties.SetAutomationId(button, id);
        ToolTipService.SetToolTip(button, name);
        button.Click += (_, _) =>
        {
            if (_session.FirstDay is { } first)
            {
                _session.Show(first.AddDays(days));
            }
        };
        return button;
    }

    // A new start keeps the meeting's length, as dragging it does.
    private void StartChanged()
    {
        if (_seeding)
        {
            return;
        }
        var start = Wall(_startDate.Date, _state.AllDay ? TimeSpan.Zero : _startTime.Time);
        var length = _state.End - _state.Start;
        SetSpan(start, start + length, reveal: true);
    }

    private void EndChanged()
    {
        if (_seeding)
        {
            return;
        }
        _state.End = Wall(_endDate.Date, _state.AllDay ? TimeSpan.Zero : _endTime.Time);
        Changed(reveal: true);
    }

    private void SetSpan(DateTime start, DateTime end, bool reveal)
    {
        _state.Start = start;
        _state.End = end;
        Seed();
        Changed(reveal);
    }

    // Sent only while the span runs forwards: the editor's Save says what is wrong with one that
    // does not.
    private void Changed(bool reveal)
    {
        _reveal |= reveal;
        if (_state.AllDay ? _state.End.Date >= _state.Start.Date : _state.End > _state.Start)
        {
            _session.Changed(_state);
        }
    }

    private void Seed()
    {
        _seeding = true;
        _startDate.Date = new DateTimeOffset(_state.Start.Date, TimeZoneInfo.Local.GetUtcOffset(_state.Start.Date));
        _endDate.Date = new DateTimeOffset(_state.End.Date, TimeZoneInfo.Local.GetUtcOffset(_state.End.Date));
        _startTime.Time = _state.Start.TimeOfDay;
        _endTime.Time = _state.End.TimeOfDay;
        _startTime.Visibility = _endTime.Visibility = _state.AllDay ? Visibility.Collapsed : Visibility.Visible;
        _allDay.IsOn = _state.AllDay;
        _seeding = false;
    }

    private static DateTime Wall(DateTimeOffset date, TimeSpan time) =>
        new DateTime(date.Year, date.Month, date.Day, 0, 0, 0, DateTimeKind.Unspecified) + time;

    private void Redraw()
    {
        if (_model.SchedulingSnapshot() is not { } snapshot)
        {
            return;
        }
        if (snapshot.NotOffered is { } why)
        {
            _notOffered.Text = why == SchedulingNotOffered.ServerCannot
                ? L10n.SchedulingNotOfferedServer()
                : L10n.SchedulingNotOfferedAccount();
            _notOffered.Visibility = Visibility.Visible;
            _grid.Visibility = Visibility.Collapsed;
            _footer.View.Visibility = Visibility.Collapsed;
            return;
        }
        _notOffered.Visibility = Visibility.Collapsed;
        _grid.Visibility = Visibility.Visible;
        _footer.View.Visibility = Visibility.Visible;

        var loading = snapshot.Rows.Any(row => row.State is SchedulingRowState.Loading);
        _hold.Follow(loading, DispatcherQueue, Redraw);
        var rooms = _model.SchedulingRooms();
        var bands = SchedulingLayout.Bands(
            [.. snapshot.Rows.Select(row => row.Group)],
            _state.CanInvite,
            SchedulingPeople.RoomsNote(rooms) is not null);
        _people.Draw(snapshot.Rows, bands, rooms, held: !_hold.Look.Quiet, SchedulingSpoken.Unknown);

        var first = snapshot.Days.Length > 0
            ? DateOnly.ParseExact(snapshot.Days[0].Date, "yyyy-MM-dd", System.Globalization.CultureInfo.InvariantCulture)
            : DateOnly.FromDateTime(_state.Start);
        var chosen = snapshot.Chosen;
        _timeline.Movable = !_state.AllDay;
        _timeline.Show(
            new SchedulingFrame(
                SchedulingTimeline.DayLabels(snapshot.Days),
                snapshot.Rows,
                bands,
                (chosen.StartDay, chosen.StartMinutes, chosen.EndDay, chosen.EndMinutes),
                SchedulingSpoken.Unknown),
            first,
            _reveal);
        _reveal = false;
        _footer.Draw(snapshot, _state.AllDay, _model.Use24Hour, settled: !loading);
    }
}
