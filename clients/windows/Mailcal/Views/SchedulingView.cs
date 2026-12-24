// The scheduling assistant (docs/scheduling-assistant.md, rule 14), the view a window of its own
// holds: the start and end (the event forms' own time row), all day and the time zone along the top, the people on the left, one
// timeline to their right, and the summary, legend and suggestions under them.
//
// It edits the editor's own draft (EventDraftEditor), so the editor shows what was chosen here as
// it is chosen. Every change is sent on as it is made (SchedulingSession); the core waits until
// the changes stop, and what is drawn is read from its snapshot on Surface.Scheduling.
using System;
using System.Linq;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Dialogs;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

/// <summary>The assistant over one editor's state.</summary>
internal sealed partial class SchedulingView : Grid
{
    private readonly MailboxModel _model;
    private readonly EventDraftEditor _state;
    private readonly SchedulingSession _session;
    private readonly ThemeBrushes _brushes;
    private readonly SchedulingPeople _people;
    private readonly SchedulingTimeline _timeline = new();
    private readonly SchedulingFooter _footer;
    private readonly QuietHold _hold = new();
    private readonly EventTimeRow _time;
    private readonly Grid _grid = new() { ColumnSpacing = 12 };
    private readonly TextBlock _notOffered = new() { TextWrapping = TextWrapping.Wrap };
    private readonly TextBlock _refusal = new() { TextWrapping = TextWrapping.Wrap };

    // The span last sent, so a change to the draft that leaves it (a person added) reveals nothing.
    private (DateTime Start, DateTime End, bool AllDay) _span;

    // Set while the timeline or a suggestion sets the span, which says itself whether to reveal it.
    private bool _spanning;

    // Set when the chosen time moved by a means other than the drag: the timeline brings it into view.
    private bool _reveal;

    // Set until a snapshot with days has been drawn: the timeline opens on the working day.
    private bool _opening = true;

    private readonly ScrollViewer _scroller = new() { VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
    private readonly Grid _top;

    internal SchedulingView(MailboxModel model, EventDraftEditor state, SchedulingSession session)
    {
        _model = model;
        _state = state;
        _session = session;
        _brushes = new ThemeBrushes(this);
        _people = new SchedulingPeople(model, state, _brushes);
        _footer = new SchedulingFooter(_brushes);
        _time = new EventTimeRow(state, model.Use24Hour, compact: false);
        _span = (state.Start, state.End, state.AllDay);
        Padding = new Thickness(20, 12, 20, 16);
        RowSpacing = 12;
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

        // The people scroll; the summary and the suggestions follow them directly and stay in view,
        // and the room the window has to spare is left under the suggestions.
        _top = TopRow();
        Children.Add(_top);
        var body = new StackPanel { Spacing = 8 };
        body.Children.Add(_notOffered);
        body.Children.Add(_grid);
        body.Children.Add(_refusal);
        _scroller.Content = body;
        _scroller.ViewChanged += (_, _) =>
            _timeline.Pin(_scroller.VerticalOffset - _timeline.TransformToVisual(body).TransformPoint(default).Y);
        SetRow(_scroller, 1);
        Children.Add(_scroller);
        SetRow(_footer.View, 2);
        Children.Add(_footer.View);
        SizeChanged += (_, _) => FitPeople();
        _top.SizeChanged += (_, _) => FitPeople();
        _footer.View.SizeChanged += (_, _) => FitPeople();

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
            CalendarFormat.ParseWall(suggestion.Start), CalendarFormat.ParseWall(suggestion.End), reveal: true);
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
        _state.Changed += OnDraftChanged;
        _model.SchedulingChanged += Redraw;
        Redraw();
    }

    /// <summary>Stops following the core and the roster: the window is closing.</summary>
    internal void Teardown()
    {
        _hold.Stop();
        _model.SchedulingChanged -= Redraw;
        _state.Roster.Changed -= OnRosterChanged;
        _state.Changed -= OnDraftChanged;
        _time.Detach();
    }

    private void OnRosterChanged() => _session.Changed(_state);

    // An Auto row measures the people at their full height, so they are capped at what the window
    // leaves beside the top row and the footer, and scroll beyond it.
    private void FitPeople() => _scroller.MaxHeight = Math.Max(
        ActualHeight - Padding.Top - Padding.Bottom - _top.ActualHeight - _footer.View.ActualHeight
            - (RowSpacing * (RowDefinitions.Count - 1)),
        0d);

    // A pick in the time row moved the span: the timeline brings it into view.
    private void OnDraftChanged()
    {
        if (!_spanning && (_state.Start, _state.End, _state.AllDay) != _span)
        {
            Changed(reveal: true);
        }
    }

    private Grid TopRow()
    {
        var row = new Grid { ColumnSpacing = 16, RowSpacing = 8 };
        row.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        row.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

        SetColumnSpan(_time.Span, 3);
        row.Children.Add(_time.Span);

        var zone = new TextBlock
        {
            Text = $"{L10n.TzPickerLabel()}: {_session.Zone}",
            VerticalAlignment = VerticalAlignment.Center,
            Foreground = _brushes.Of(ThemePalette.SecondaryText),
        };
        AutomationProperties.SetAutomationId(zone, "SchedulingZone");
        var options = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 16 };
        options.Children.Add(_time.AllDaySwitch);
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

        return row;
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

    private void SetSpan(DateTime start, DateTime end, bool reveal)
    {
        _spanning = true;
        try
        {
            _state.SetSpan(start, end);
        }
        finally
        {
            _spanning = false;
        }
        Changed(reveal);
    }

    // Sent only while the span runs forwards: the editor's Save says what is wrong with one that
    // does not.
    private void Changed(bool reveal)
    {
        _span = (_state.Start, _state.End, _state.AllDay);
        _reveal |= reveal;
        if (_state.AllDay ? _state.End.Date >= _state.Start.Date : _state.End > _state.Start)
        {
            _session.Changed(_state);
        }
    }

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
            _state.View.OffersInvitees,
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
            _reveal,
            _opening ? (uint?)snapshot.OpensAtMinutes : null);
        _reveal = false;
        _opening &= snapshot.Days.Length == 0;
        _footer.Draw(snapshot, _model.Use24Hour);
    }
}
