// The scheduling assistant's timeline: one canvas the width of the viewport, drawn scrolled along
// the week the core was told the timeline shows, with a scroll bar under it (rule 14). The canvas is
// never wider than the window, so no surface grows with the days shown.
//
// The chosen time is dragged sideways and lands on the quarter hour, keeping its length; a click
// elsewhere puts its start there (rule 10). Both only tell the view, which sets the editor's start
// and end and sends them on: the frame drawn is the core's, except under a drag, where the frame
// follows the pointer until the core's answer catches up.
using System;
using System.Collections.Generic;
using System.Globalization;
using Microsoft.Graphics.Canvas.Text;
using Microsoft.Graphics.Canvas.UI.Xaml;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Calendar;

/// <summary>The drawn timeline beside the people column.</summary>
internal sealed partial class SchedulingTimeline : Grid
{
    private readonly CanvasControl _canvas = new();
    private readonly ScrollBar _scroll = new()
    {
        Orientation = Orientation.Horizontal,
        IndicatorMode = ScrollingIndicatorMode.MouseIndicator,
        SmallChange = SchedulingLayout.HourWidth,
    };
    private readonly CanvasTextFormat _label = new() { FontSize = 11f, WordWrapping = CanvasWordWrapping.NoWrap };
    private SurfaceTheme _theme;
    private SchedulingPalette _palette;
    private SchedulingFrame? _frame;
    private readonly List<AutomationPeer> _spoken = [];

    // A press on the canvas, and the editor's span when it began.
    private (float X, DateTime Start, DateTime End, bool OnFrame)? _press;
    private bool _dragged;
    private (int Day, uint Start, int EndDay, uint End)? _preview;

    internal SchedulingTimeline()
    {
        AutomationProperties.SetAutomationId(this, "SchedulingTimeline");
        RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        Children.Add(_canvas);
        SetRow(_scroll, 1);
        Children.Add(_scroll);
        AutomationProperties.SetAutomationId(_scroll, "SchedulingScroll");
        _theme = new SurfaceTheme(ActualTheme == ElementTheme.Dark);
        _palette = SchedulingPalette.Of(ActualTheme == ElementTheme.Dark);
        ActualThemeChanged += (_, _) =>
        {
            _theme.Dispose();
            _theme = new SurfaceTheme(ActualTheme == ElementTheme.Dark);
            _palette = SchedulingPalette.Of(ActualTheme == ElementTheme.Dark);
            _canvas.Invalidate();
        };
        _canvas.Draw += (sender, args) =>
        {
            if (_frame is { } frame)
            {
                var drawn = _preview is null ? frame : frame with { Chosen = _preview };
                SchedulingDraw.Frame(
                    args.DrawingSession, drawn, _theme, _palette, _label, Use24Hour, Offset,
                    (float)sender.ActualWidth, (float)sender.ActualHeight, _pinned);
            }
        };
        _scroll.ValueChanged += (_, _) => _canvas.Invalidate();
        SizeChanged += (_, _) => Resize();
        _canvas.PointerPressed += OnPressed;
        _canvas.PointerMoved += OnMoved;
        _canvas.PointerReleased += OnReleased;
        _canvas.PointerCaptureLost += (_, _) => EndPress();
        _canvas.PointerWheelChanged += OnWheel;
        Unloaded += (_, _) => _canvas.RemoveFromVisualTree();
    }

    /// <summary>The editor's span as it stands, which a drag moves and a click places.</summary>
    internal Func<(DateTime Start, DateTime End)>? Span { get; set; }

    /// <summary>Whether the chosen time can be dragged: not for an all-day event.</summary>
    internal bool Movable { get; set; }

    internal bool Use24Hour { get; set; } = true;

    /// <summary>The first day the timeline shows.</summary>
    internal DateOnly FirstDay { get; private set; }

    /// <summary>The chosen time was dragged or placed: the editor's new start and end.</summary>
    internal event Action<DateTime, DateTime>? Moved;

    private float Offset => (float)_scroll.Value;

    // How far the people column has scrolled the canvas up: the headings are drawn there.
    private float _pinned;

    /// <summary>Keeps the hour and day headings at the top of the view when the column holding
    /// this timeline has scrolled <paramref name="offset"/> down.</summary>
    internal void Pin(double offset)
    {
        var pinned = (float)Math.Clamp(offset, 0d, Math.Max(_canvas.ActualHeight - SchedulingLayout.HeaderHeight, 0d));
        if (pinned != _pinned)
        {
            _pinned = pinned;
            _canvas.Invalidate();
        }
    }

    /// <summary>Draws <paramref name="frame"/>, whose first day is <paramref name="first"/>; with
    /// <paramref name="reveal"/>, scrolled so the chosen time is in view. With
    /// <paramref name="opensAt"/>, the assistant has just opened: the view starts that many minutes
    /// into the chosen time's first day (rule 14).</summary>
    internal void Show(SchedulingFrame frame, DateOnly first, bool reveal, uint? opensAt = null)
    {
        var moved = first != FirstDay;
        FirstDay = first;
        _frame = frame;
        _canvas.Height = SchedulingLayout.HeaderHeight + SchedulingLayout.Height(frame.Bands) + 1;
        // A week the timeline had not shown starts at the chosen time; within one, the view moves
        // only when the chosen time has left it. An opening not yet laid out waits for its width.
        if (opensAt is { } opens)
        {
            _reveal = Reveal.Open;
            _opensAt = opens;
        }
        else if (reveal || (moved && _reveal != Reveal.Open))
        {
            _reveal = moved ? Reveal.Always : Reveal.IfHidden;
        }
        Resize();
        _spoken.Clear();
        _canvas.Invalidate();
    }

    private enum Reveal
    {
        None,
        IfHidden,
        Always,
        Open,
    }

    // Kept until the canvas has a width to reveal it in: the first snapshot arrives before layout.
    private Reveal _reveal;

    // Where the view opens, in minutes into the chosen time's first day.
    private uint _opensAt;

    private void Resize()
    {
        var content = SchedulingLayout.ContentWidth(_frame?.Days.Count ?? 0);
        var viewport = Math.Max(ActualWidth, 0);
        _scroll.Maximum = Math.Max(content - viewport, 0);
        _scroll.ViewportSize = viewport;
        _scroll.LargeChange = Math.Max(viewport - SchedulingLayout.HourWidth, SchedulingLayout.HourWidth);
        if (viewport > 0 && _reveal != Reveal.None && _frame?.Chosen is { } chosen)
        {
            var start = SchedulingLayout.X(chosen.Day, chosen.Start);
            var end = SchedulingLayout.X(chosen.EndDay, chosen.End);
            _scroll.Value = _reveal == Reveal.Open
                ? SchedulingLayout.OpenAt(SchedulingLayout.X(chosen.Day, _opensAt), start, end, (float)viewport, content)
                : SchedulingLayout.ScrollToShow(
                    start, end, (float)viewport, content, _reveal == Reveal.Always ? float.MinValue : Offset);
            _reveal = Reveal.None;
        }
        _canvas.Invalidate();
    }

    private void OnPressed(object sender, PointerRoutedEventArgs e)
    {
        if (!Movable || Span is null || _frame?.Chosen is not { } chosen)
        {
            return;
        }
        var x = (float)e.GetCurrentPoint(_canvas).Position.X;
        var rect = SchedulingDraw.ChosenRect(chosen, _frame.Bands, Offset);
        var (start, end) = Span();
        _press = (x, start, end, x >= rect.Left && x <= rect.Right);
        _dragged = false;
        _canvas.CapturePointer(e.Pointer);
        e.Handled = true;
    }

    private void OnMoved(object sender, PointerRoutedEventArgs e)
    {
        var x = (float)e.GetCurrentPoint(_canvas).Position.X;
        if (_press is not { OnFrame: true } press)
        {
            ProtectedCursor = InputSystemCursor.Create(OverFrame(x) ? InputSystemCursorShape.SizeWestEast : InputSystemCursorShape.Arrow);
            return;
        }
        if (!_dragged && MathF.Abs(x - press.X) < 4f)
        {
            return;
        }
        _dragged = true;
        var (start, end) = SchedulingLayout.Moved(press.Start, press.End, x - press.X);
        Follow(start, end);
        e.Handled = true;
    }

    private void OnReleased(object sender, PointerRoutedEventArgs e)
    {
        if (_press is { } press && !_dragged && !press.OnFrame)
        {
            var x = (float)e.GetCurrentPoint(_canvas).Position.X;
            var (start, end) = SchedulingLayout.PlacedAt(FirstDay, x + Offset, press.End - press.Start);
            Moved?.Invoke(start, end);
        }
        _canvas.ReleasePointerCapture(e.Pointer);
        EndPress();
        e.Handled = true;
    }

    private void EndPress()
    {
        _press = null;
        _dragged = false;
        if (_preview is not null)
        {
            _preview = null;
            _canvas.Invalidate();
        }
    }

    // The frame drawn where the drag put it, and the editor told once per quarter hour crossed.
    private void Follow(DateTime start, DateTime end)
    {
        var day = start.Date - FirstDay.ToDateTime(TimeOnly.MinValue);
        var endDay = end.Date - FirstDay.ToDateTime(TimeOnly.MinValue);
        var endMinutes = (uint)((end.Hour * 60) + end.Minute);
        var next = endMinutes == 0
            ? ((int)day.TotalDays, (uint)((start.Hour * 60) + start.Minute), (int)endDay.TotalDays - 1, 1440u)
            : ((int)day.TotalDays, (uint)((start.Hour * 60) + start.Minute), (int)endDay.TotalDays, endMinutes);
        if (_preview == next)
        {
            return;
        }
        _preview = next;
        _canvas.Invalidate();
        Moved?.Invoke(start, end);
    }

    private bool OverFrame(float x) =>
        Movable && _frame?.Chosen is { } chosen
        && SchedulingDraw.ChosenRect(chosen, _frame.Bands, Offset) is var rect
        && x >= rect.Left && x <= rect.Right;

    // A sideways wheel or touchpad pan scrolls the days; an upright wheel scrolls them only with
    // Shift, and otherwise goes on to the window, which scrolls the rows.
    private void OnWheel(object sender, PointerRoutedEventArgs e)
    {
        var point = e.GetCurrentPoint(_canvas);
        var sideways = point.Properties.IsHorizontalMouseWheel;
        if (!sideways && (e.KeyModifiers & Windows.System.VirtualKeyModifiers.Shift) == 0)
        {
            return;
        }
        var delta = point.Properties.MouseWheelDelta;
        _scroll.Value = Math.Clamp(_scroll.Value + (sideways ? delta : -delta), 0, _scroll.Maximum);
        e.Handled = true;
    }

    /// <summary>The day headings, worded once per snapshot.</summary>
    internal static IReadOnlyList<string> DayLabels(IReadOnlyList<GridDay> days)
    {
        var labels = new string[days.Count];
        for (var i = 0; i < days.Count; i++)
        {
            var date = DateOnly.ParseExact(days[i].Date, "yyyy-MM-dd", CultureInfo.InvariantCulture);
            labels[i] = date.ToString("dddd d MMMM", CultureInfo.CurrentCulture);
        }
        return labels;
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new SchedulingTimelinePeer(this);

    /// <summary>The spoken nodes, built once per snapshot and kept: UIA walks a tree by asking for
    /// siblings, which re-enters the children, and fresh nodes each time lose its place
    /// (CalendarSurfaceAutomation.cs).</summary>
    internal IList<AutomationPeer> Spoken(FrameworkElementAutomationPeer parent)
    {
        if (_spoken.Count == 0 && _frame is { } frame)
        {
            SchedulingSpoken.Build(_spoken, frame, parent, () => Offset, () => XamlRoot?.RasterizationScale ?? 1d,
                () => _preview ?? _frame?.Chosen, Use24Hour);
        }
        return _spoken;
    }
}
