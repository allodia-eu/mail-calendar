// The month grid, a different layout, not the time grid with more columns (docs/calendar.md §2).
//
// A month cell has no hour axis and no overlap solving, only a list of what happens that day. So,
// exactly as Android's month is a *composed* grid rather than the drawn canvas, this is plain WinUI:
// a 6×7 grid of cells, composed once per month (and re-laid on resize). The per-frame budget §7
// guards is a property of the TIME grid's pinch and fling; the month has neither, so composition is
// the right tool and it comes with hit-testing, theming and accessibility for free.
//
// The core owns everything but the height: it returns exactly 42 cells (six weeks, so the grid never
// changes height as you page), each cell's events already ordered, and the calendar colours resolved.
// The one client decision is how many chips fit before "+N more", a question of how tall a cell is
// on THIS window, and the overflow row only earns its place when it stands for more than it displaces
// (§4): with capacity C and more than C events it draws C-1 and counts the rest, never a "+1" that
// hides one event.
using System;
using System.Globalization;
using Microsoft.UI;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.UI;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Calendar;

/// <summary>The drawn-once month grid: 6×7 cells, "+N more", and the loading pill.</summary>
internal sealed partial class MonthGridView : UserControl
{
    private const int WeekRows = 6; // always six weeks, so the grid does not change height as you page
    private const int Cols = CalendarUnits.DaysInWeek;
    private const double HeaderRowHeight = 24;
    private const double DateNumberHeight = 22;
    private const double ChipHeight = 18;

    private readonly Grid _host = new();
    private readonly Grid _root = new();
    // Over the weekday headings' row and the first week, as the time grid's sits over its hours. The
    // month has no spoken summary, so the pill is what a screen reader hears.
    private readonly CalendarLoadingPill _loading = new(L10n.CalendarLoadingRange(), spoken: true, "CalendarMonthLoading")
    {
        Margin = new Thickness(0, HeaderRowHeight + CalendarLoading.PillGap, 0, 0),
    };

    private MonthPage? _page;
    private DateOnly _today;
    private CultureInfo _culture = CultureInfo.CurrentCulture;
    private bool _use24Hour = true;

    /// <summary>Raised when a day cell's own space is tapped, with the cell, so the host can move the
    /// focus there and offer a new event on it.</summary>
    internal Action<DateOnly, FrameworkElement>? DayPicked { get; set; }

    /// <summary>Raised when an event chip is tapped, with its <c>(account, event)</c>, opens the
    /// detail. A chip tap is handled before it can also fire the cell's <see cref="DayPicked"/>.</summary>
    internal Action<EventOpen, FrameworkElement>? EventPicked { get; set; }

    internal MonthGridView()
    {
        _host.Children.Add(_root);
        _host.Children.Add(_loading);
        Content = _host;
        SizeChanged += (_, _) => Render();
        ActualThemeChanged += (_, _) => Render();
    }

    /// <summary>Shows <paramref name="page"/>, the month containing its anchor.</summary>
    internal void Apply(MonthPage page, DateOnly today, CultureInfo culture, bool use24Hour)
    {
        _page = page;
        _today = today;
        _culture = culture;
        _use24Hour = use24Hour;
        Render();
    }

    // How many chips fit in a cell on this window, the client's one decision (§4). A sensible default
    // before the first layout (ActualHeight is still zero then); SizeChanged re-renders with the real
    // height a frame later.
    private int ChipCapacity()
    {
        if (ActualHeight <= 0)
        {
            return 3;
        }
        var cellHeight = (ActualHeight - HeaderRowHeight) / WeekRows;
        var chipArea = cellHeight - DateNumberHeight - 4;
        return Math.Max(0, (int)(chipArea / ChipHeight));
    }

    // The contract's rule: show everything if it fits, else draw capacity-1 and count the rest, the
    // "+N more" row must stand for more than the one slot it costs (§4).
    private static int ChipsShown(int total, int capacity) =>
        total <= capacity ? total : Math.Max(capacity - 1, 0);

    private void Render()
    {
        _root.Children.Clear();
        _root.ColumnDefinitions.Clear();
        _root.RowDefinitions.Clear();

        if (_page is not { } page)
        {
            return;
        }

        // `false` does not mean "no events", it means the engine has not looked yet (§4). The month
        // is drawn as usual, with whatever it holds, and the pill over it says the rest is coming.
        _loading.Show(!page.IsMaterialized);

        if (page.Cells.Length < WeekRows * Cols)
        {
            return; // the core guarantees 42; guard rather than throw on a malformed page
        }

        for (var c = 0; c < Cols; c++)
        {
            _root.ColumnDefinitions.Add(new ColumnDefinition());
        }
        _root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        for (var r = 0; r < WeekRows; r++)
        {
            _root.RowDefinitions.Add(new RowDefinition());
        }

        var dark = ActualTheme == ElementTheme.Dark;

        // Weekday headings taken from the first row's own dates, so they cannot disagree with the
        // columns the core laid out (which start on the persisted week-start day).
        for (var c = 0; c < Cols; c++)
        {
            var d = ParseDate(page.Cells[c].Date);
            var head = new TextBlock
            {
                Text = _culture.DateTimeFormat.AbbreviatedDayNames[(int)d.DayOfWeek],
                HorizontalAlignment = HorizontalAlignment.Center,
                Opacity = 0.7,
                FontSize = 12,
                Margin = new Thickness(0, 0, 0, 4),
            };
            Grid.SetRow(head, 0);
            Grid.SetColumn(head, c);
            _root.Children.Add(head);
        }

        var capacity = ChipCapacity();
        for (var i = 0; i < WeekRows * Cols; i++)
        {
            var el = BuildCell(page, page.Cells[i], dark, capacity);
            Grid.SetRow(el, 1 + (i / Cols));
            Grid.SetColumn(el, i % Cols);
            _root.Children.Add(el);
        }
    }

    private FrameworkElement BuildCell(MonthPage page, MonthCell cell, bool dark, int capacity)
    {
        var date = ParseDate(cell.Date);
        var isToday = date == _today;

        var stack = new StackPanel { Spacing = 2 };
        stack.Children.Add(Ringed(DateNumber(date, cell.InMonth, isToday), cell.IsFocus));

        var total = cell.Chips.Length;
        var shown = ChipsShown(total, capacity);
        for (var j = 0; j < shown; j++)
        {
            stack.Children.Add(Chip(page, cell.Chips[j], dark));
        }

        var hidden = total - shown;
        if (hidden > 0)
        {
            stack.Children.Add(new TextBlock
            {
                Text = L10n.CalendarAllDayMore(hidden),
                FontSize = 11,
                Opacity = 0.7,
                Margin = new Thickness(2, 0, 0, 0),
            });
        }

        var border = new Border
        {
            BorderBrush = new SolidColorBrush(dark
                ? Color.FromArgb(255, 48, 48, 52)
                : Color.FromArgb(255, 232, 232, 236)),
            BorderThickness = new Thickness(0.5),
            Padding = new Thickness(4, 3, 4, 3),
            Child = stack,
        };

        // Tappable: the focus moves to this day. Tapped (not a Button) keeps the today highlight and
        // the dim-out reading cleanly, without a control template fighting them.
        border.Tapped += (_, _) => DayPicked?.Invoke(date, border);
        var name = total > 0 ? $"{date:D}, {total}" : $"{date:D}";
        AutomationProperties.SetName(border, cell.IsFocus ? $"{name}, {L10n.A11yCalendarFocusDay()}" : name);
        return border;
    }

    // The focus date, the day every view is drawn around (docs/calendar.md, "The focus date"): a ring
    // round the day's number, outside today's disc so the two read together.
    private static UIElement Ringed(UIElement number, bool focus)
    {
        if (!focus || number is not FrameworkElement inner)
        {
            return number;
        }
        inner.HorizontalAlignment = HorizontalAlignment.Center;
        inner.VerticalAlignment = VerticalAlignment.Center;
        return new Border
        {
            Width = 24,
            Height = 24,
            CornerRadius = new CornerRadius(12),
            BorderThickness = new Thickness(1.5),
            BorderBrush = new SolidColorBrush((Color)Application.Current.Resources["SystemAccentColor"]),
            HorizontalAlignment = HorizontalAlignment.Left,
            Child = inner,
        };
    }

    private UIElement DateNumber(DateOnly date, bool inMonth, bool isToday)
    {
        var text = new TextBlock
        {
            Text = date.Day.ToString(_culture),
            FontSize = 12,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
            // Dim the leading/trailing days of the neighbouring months, so the 1st of next month does
            // not look like part of this one (§ the core's `in_month`).
            Opacity = inMonth ? 1.0 : 0.4,
        };

        if (!isToday)
        {
            text.HorizontalAlignment = HorizontalAlignment.Left;
            return text;
        }

        // Today: a filled accent disc, the same attention the time grid gives the current column.
        text.FontWeight = FontWeights.SemiBold;
        text.Foreground = new SolidColorBrush(Colors.White);
        return new Border
        {
            Width = 20,
            Height = 20,
            CornerRadius = new CornerRadius(10),
            HorizontalAlignment = HorizontalAlignment.Left,
            Background = new SolidColorBrush((Color)Application.Current.Resources["SystemAccentColor"]),
            Child = text,
        };
    }

    private UIElement Chip(MonthPage page, MonthChip chip, bool dark)
    {
        var colors = CalendarColors.EventColorsFor(page.Calendars, chip.Account, chip.Calendar, dark);
        var title = string.IsNullOrEmpty(chip.Title) ? L10n.EventNoTitle() : chip.Title;
        // An invitation nobody has answered is a hold, not a commitment: faded, dashed and hatched
        // (CalendarHold), and its spoken label says so, the drawing alone is invisible to a screen
        // reader (docs/calendar.md §4).
        var awaiting = InvitationFormat.IsAwaitingResponse(chip.Participation);
        // A timed event leads with its start time; an all-day one is its title alone.
        var text = chip.AllDay
            ? title
            : $"{CalendarFormat.ClockTime((int)chip.StartMinutes, _use24Hour, _culture)} {title}";

        // The grid's block in miniature, so an event looks the same in every view (§1): the tint, the
        // calendar's colour down the leading edge, and a semibold title in the deep shade. A border
        // on the leading side alone follows the chip's rounded corners, as the grid's bar does.
        var shape = new Border
        {
            Height = ChipHeight - 2,
            CornerRadius = new CornerRadius(3),
            Padding = new Thickness(CalendarBlocks.BarWidth + 2, 0, 3, 0),
            Background = new SolidColorBrush(CalendarHold.Fade(colors.Fill, awaiting)),
            Child = TitleLine(text, chip.HasConference, new SolidColorBrush(colors.Text)),
        };
        if (!awaiting)
        {
            shape.Padding = new Thickness(2, 0, 3, 0);
            shape.BorderBrush = new SolidColorBrush(colors.Accent);
            shape.BorderThickness = new Thickness(CalendarBlocks.BarWidth, 0, 0, 0);
        }
        var element = CalendarHold.Compose(shape, colors.Accent, corner: 3, awaiting, ChipHeight - 2);

        // A tap opens the event's detail, and is marked handled so it does not also fire the cell's
        // DayPicked and move the focus instead.
        element.Tapped += (_, e) =>
        {
            e.Handled = true;
            EventPicked?.Invoke(new EventOpen(chip.Account, chip.Event, chip.OccurrenceStart), element);
        };
        AutomationProperties.SetName(
            element,
            Dialogs.CalendarEventText.Spoken(title, chip.Participation, chip.HasConference));
        return element;
    }
    // A chip's text, with the camera after it when the event has a video meeting
    // (docs/conferencing.md). Left-aligned with the text in a star column, so the grid is as wide
    // as its content until the chip runs out of room, and then the text trims and the camera stays.
    // The camera is hidden from UI Automation: the chip's name says "video meeting".
    private static FrameworkElement TitleLine(string text, bool meeting, Brush? foreground)
    {
        var block = new TextBlock
        {
            Text = text,
            FontSize = 11,
            FontWeight = FontWeights.SemiBold,
            MaxLines = 1,
            TextTrimming = TextTrimming.CharacterEllipsis,
            VerticalAlignment = VerticalAlignment.Center,
        };
        if (foreground is not null)
        {
            block.Foreground = foreground;
        }
        if (!meeting)
        {
            return block;
        }
        var line = new Grid { ColumnSpacing = 3, HorizontalAlignment = HorizontalAlignment.Left };
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        line.Children.Add(block);
        var camera = new FontIcon
        {
            Glyph = EventMeeting.CameraGlyph,
            FontSize = 10,
            VerticalAlignment = VerticalAlignment.Center,
        };
        if (foreground is not null)
        {
            camera.Foreground = foreground;
        }
        AutomationProperties.SetAccessibilityView(camera, AccessibilityView.Raw);
        Grid.SetColumn(camera, 1);
        line.Children.Add(camera);
        return line;
    }

    private static DateOnly ParseDate(string iso) =>
        DateOnly.TryParseExact(iso, "yyyy-MM-dd", CultureInfo.InvariantCulture, DateTimeStyles.None, out var d)
            ? d
            : DateOnly.FromDateTime(DateTime.Now);
}
