// The scheduling assistant's timeline, drawn (docs/scheduling-assistant.md, rules 4, 5 and 10): the
// day and hour headings, the rows' blocks by kind, and the chosen time as one frame across every
// row. What is drawn where is the core's: a block is a day column and wall-clock minutes, placed by
// SchedulingLayout, and nothing here decides a kind, a free time or a clash.
//
// Every kind is told apart by more than its colour: tentative and unknown time are hatched (the
// calendar's hold diagonals, CalendarHold), this meeting is outlined, and the legend names each.
using System;
using System.Collections.Generic;
using System.Globalization;
using Microsoft.Graphics.Canvas;
using Microsoft.Graphics.Canvas.Text;
using Windows.Foundation;
using Windows.UI;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Calendar;

/// <summary>The colours of the block kinds, in one theme.</summary>
internal sealed record SchedulingPalette(
    Color Busy, Color OutOfOffice, Color WorkingElsewhere, Color Unavailable, Color Chosen, Color Unknown)
{
    internal static SchedulingPalette Of(bool dark) => dark
        ? new(
            Color.FromArgb(255, 96, 150, 220),
            Color.FromArgb(255, 176, 122, 208),
            Color.FromArgb(255, 95, 193, 174),
            Color.FromArgb(255, 112, 112, 120),
            Color.FromArgb(255, 240, 128, 80),
            Color.FromArgb(255, 130, 130, 138))
        : new(
            Color.FromArgb(255, 47, 109, 181),
            Color.FromArgb(255, 138, 75, 175),
            Color.FromArgb(255, 46, 139, 122),
            Color.FromArgb(255, 150, 150, 158),
            Color.FromArgb(255, 232, 106, 51),
            Color.FromArgb(255, 150, 150, 158));

    /// <summary>The colour a block of <paramref name="kind"/> is drawn in.</summary>
    internal Color Of(SchedulingBlockKind kind) => kind switch
    {
        SchedulingBlockKind.OutOfOffice => OutOfOffice,
        SchedulingBlockKind.WorkingElsewhere => WorkingElsewhere,
        SchedulingBlockKind.Unavailable => Unavailable,
        SchedulingBlockKind.ThisMeeting => Chosen,
        SchedulingBlockKind.NoInformation => Unknown,
        _ => Busy,
    };

    /// <summary>A block's fill: solid where it says busy, faint where it says something softer.</summary>
    internal Color Fill(SchedulingBlockKind kind) => kind switch
    {
        SchedulingBlockKind.Busy or SchedulingBlockKind.OutOfOffice => Of(kind),
        SchedulingBlockKind.Unavailable => Faded(Unavailable, 150),
        SchedulingBlockKind.NoInformation => Faded(Unknown, 24),
        _ => Faded(Of(kind), 60),
    };

    /// <summary>Whether a block of <paramref name="kind"/> is hatched.</summary>
    internal static bool Hatched(SchedulingBlockKind kind) =>
        kind is SchedulingBlockKind.Tentative or SchedulingBlockKind.NoInformation;

    /// <summary>Whether a block of <paramref name="kind"/> is outlined.</summary>
    internal static bool Outlined(SchedulingBlockKind kind) =>
        kind is SchedulingBlockKind.Tentative or SchedulingBlockKind.WorkingElsewhere
            or SchedulingBlockKind.ThisMeeting;

    internal static Color Faded(Color color, byte alpha) => Color.FromArgb(alpha, color.R, color.G, color.B);
}

/// <summary>What one frame of the timeline draws: the day headings already worded.</summary>
internal sealed record SchedulingFrame(
    IReadOnlyList<string> Days,
    IReadOnlyList<SchedulingRow> Rows,
    IReadOnlyList<SchedulingBand> Bands,
    (int Day, uint Start, int EndDay, uint End)? Chosen,
    Func<SchedulingUnknownReason, string> Unknown);

/// <summary>Draws the timeline.</summary>
internal static class SchedulingDraw
{
    private const float BlockInset = 6f;
    private const float Corner = 3f;
    private const float FrameThickness = 2f;
    private const float DayHeadingRoom = 220f;

    /// <summary>One frame, scrolled <paramref name="scrollX"/> along, in a viewport
    /// <paramref name="width"/> wide, with the hour and day headings drawn at <paramref name="pinned"/>:
    /// the top of the part of the canvas in view, so they stay while the people scroll.</summary>
    internal static void Frame(
        CanvasDrawingSession ds,
        SchedulingFrame frame,
        SurfaceTheme theme,
        SchedulingPalette palette,
        CanvasTextFormat label,
        bool use24Hour,
        float scrollX,
        float width,
        float height,
        float pinned)
    {
        ds.Clear(theme.Surface);
        var top = SchedulingLayout.HeaderHeight;
        var first = Math.Max(0, (int)MathF.Floor(scrollX / SchedulingLayout.DayWidth));
        var last = Math.Min(frame.Days.Count - 1, (int)MathF.Floor((scrollX + width) / SchedulingLayout.DayWidth));

        foreach (var band in frame.Bands)
        {
            if (band.Kind == SchedulingBandKind.Heading)
            {
                ds.FillRectangle(new Rect(0, top + band.Top, width, band.Height), SchedulingPalette.Faded(theme.Line, 70));
            }
            ds.DrawLine(0, top + band.Bottom, width, top + band.Bottom, theme.HourLine, 1f);
        }
        for (var day = first; day <= last; day++)
        {
            var left = SchedulingLayout.X(day, 0) - scrollX;
            for (var hour = 1; hour < 24; hour++)
            {
                var x = left + (hour * SchedulingLayout.HourWidth);
                ds.DrawLine(x, top, x, height, theme.HourLine, 1f);
            }
            ds.DrawLine(left, 0, left, height, theme.Line, 1f);
        }

        foreach (var band in frame.Bands)
        {
            if (band.Kind == SchedulingBandKind.Row)
            {
                Row(ds, frame, frame.Rows[band.Row], band, theme, palette, label, first, last, scrollX, top);
            }
        }

        Headings(ds, frame, theme, label, use24Hour, scrollX, width, pinned, first, last);

        if (frame.Chosen is { } chosen)
        {
            var rect = ChosenRect(chosen, frame.Bands, scrollX);
            var cut = Math.Min(pinned, (float)rect.Height - 1f);
            rect = new Rect(rect.X, rect.Y + cut, rect.Width, rect.Height - cut);
            ds.FillRectangle(rect, SchedulingPalette.Faded(palette.Chosen, 28));
            ds.DrawRectangle(rect, palette.Chosen, FrameThickness);
        }
    }

    // The hour and day headings over whatever has scrolled under them.
    private static void Headings(
        CanvasDrawingSession ds,
        SchedulingFrame frame,
        SurfaceTheme theme,
        CanvasTextFormat label,
        bool use24Hour,
        float scrollX,
        float width,
        float pinned,
        int first,
        int last)
    {
        var top = pinned + SchedulingLayout.HeaderHeight;
        ds.FillRectangle(new Rect(0, pinned, width, SchedulingLayout.HeaderHeight), theme.Surface);
        for (var day = first; day <= last; day++)
        {
            var left = SchedulingLayout.X(day, 0) - scrollX;
            for (var hour = 1; hour < 24; hour++)
            {
                var x = left + (hour * SchedulingLayout.HourWidth);
                ds.DrawLine(x, top - 6f, x, top, theme.HourLine, 1f);
                ds.DrawText(
                    CalendarFormat.HourLabel(hour, use24Hour, CultureInfo.CurrentCulture),
                    x + 3f, top - 20f, theme.Muted, label);
            }
            ds.DrawLine(left, pinned, left, top, theme.Line, 1f);
            // A day scrolled partly out of view keeps its heading at the left edge, until the next
            // day's heading pushes it out.
            var heading = Math.Min(Math.Max(left, 0f), left + SchedulingLayout.DayWidth - DayHeadingRoom) + 6f;
            ds.DrawText(frame.Days[day], heading, pinned + 4f, theme.Text, label);
        }
        ds.DrawLine(0, top, width, top, theme.Line, 1f);
    }

    /// <summary>The chosen time's frame, from the day headings to the last band, in viewport
    /// coordinates.</summary>
    internal static Rect ChosenRect((int Day, uint Start, int EndDay, uint End) chosen, IReadOnlyList<SchedulingBand> bands, float scrollX)
    {
        var left = SchedulingLayout.X(chosen.Day, chosen.Start) - scrollX;
        var right = SchedulingLayout.X(chosen.EndDay, chosen.End) - scrollX;
        var bottom = SchedulingLayout.HeaderHeight + SchedulingLayout.Height(bands);
        return new Rect(left, SchedulingLayout.HeaderHeight - 24f, Math.Max(right - left, 2f), bottom - SchedulingLayout.HeaderHeight + 24f);
    }

    /// <summary>A block's rectangle in viewport coordinates.</summary>
    internal static Rect BlockRect(SchedulingBlock block, SchedulingBand band, float scrollX)
    {
        var left = SchedulingLayout.X((int)block.Day, block.StartMinutes) - scrollX;
        var right = SchedulingLayout.X((int)block.Day, block.EndMinutes) - scrollX;
        return new Rect(
            left,
            SchedulingLayout.HeaderHeight + band.Top + BlockInset,
            Math.Max(right - left, 1f),
            band.Height - (BlockInset * 2));
    }

    private static void Row(
        CanvasDrawingSession ds,
        SchedulingFrame frame,
        SchedulingRow row,
        SchedulingBand band,
        SurfaceTheme theme,
        SchedulingPalette palette,
        CanvasTextFormat label,
        int first,
        int last,
        float scrollX,
        float top)
    {
        switch (row.State)
        {
            case SchedulingRowState.Answered answered:
                foreach (var block in answered.Blocks)
                {
                    if (block.Day < first || block.Day > last)
                    {
                        continue;
                    }
                    Block(ds, BlockRect(block, band, scrollX), block.Kind, palette);
                }
                break;
            case SchedulingRowState.Unknown unknown:
                // Never drawn as free: the shown days are No information, and the row says in words
                // why nothing is known.
                var left = SchedulingLayout.X(first, 0) - scrollX;
                var span = new Rect(
                    left, top + band.Top + BlockInset,
                    SchedulingLayout.X(last + 1, 0) - scrollX - left, band.Height - (BlockInset * 2));
                Block(ds, span, SchedulingBlockKind.NoInformation, palette);
                var said = frame.Unknown(unknown.Reason);
                using (var layout = new CanvasTextLayout(ds, said, label, 1000f, 20f))
                {
                    var bounds = layout.LayoutBounds;
                    var y = top + band.Top + ((band.Height - (float)bounds.Height) / 2f);
                    ds.FillRoundedRectangle(
                        new Rect(4f, y - 2f, bounds.Width + 8f, bounds.Height + 4f), Corner, Corner, theme.Surface);
                    ds.DrawTextLayout(layout, 8f, y, theme.Muted);
                }
                break;
        }
    }

    private static void Block(CanvasDrawingSession ds, Rect rect, SchedulingBlockKind kind, SchedulingPalette palette)
    {
        var colour = palette.Of(kind);
        ds.FillRoundedRectangle(rect, Corner, Corner, palette.Fill(kind));
        if (SchedulingPalette.Hatched(kind))
        {
            CalendarHold.HatchArea(ds, rect, kind == SchedulingBlockKind.NoInformation
                ? SchedulingPalette.Faded(colour, 140)
                : colour);
        }
        if (SchedulingPalette.Outlined(kind))
        {
            ds.DrawRoundedRectangle(rect, Corner, Corner, colour, 1.5f);
        }
    }

}
