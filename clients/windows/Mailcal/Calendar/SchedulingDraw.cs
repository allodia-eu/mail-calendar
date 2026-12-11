// The scheduling assistant's timeline, drawn (docs/scheduling-assistant.md, rules 4, 5, 10 and 16):
// the day and hour headings, the rows' blocks by kind, and the chosen time as one frame across every
// row. What is drawn where is the core's: a block is a day column and wall-clock minutes, placed by
// SchedulingLayout, and nothing here decides a kind, a free time or a clash.
//
// The drawing is quiet: how each kind looks is SchedulingLook's table, which the legend draws from
// too. Every kind is told apart by more than its colour: its fill's strength, its edge, the No
// information hatch, and the legend that names each.
using System;
using System.Collections.Generic;
using System.Globalization;
using Allodia.Mailcal.Services;
using Microsoft.Graphics.Canvas;
using Microsoft.Graphics.Canvas.Geometry;
using Microsoft.Graphics.Canvas.Text;
using Windows.Foundation;
using Windows.UI;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Calendar;

/// <summary>The colours of SchedulingLook's tones, in one theme.</summary>
internal sealed record SchedulingPalette(Color Accent, Color Away, Color Unavailable, Color Text)
{
    internal static SchedulingPalette Of(bool dark) => new(
        // The desktop's accent, stepped for legibility on this theme's ground: Busy's full-strength
        // edge is what has to hold 3:1 against the surface.
        ThemePalette.AccentText(dark),
        dark ? Color.FromArgb(255, 0xA5, 0x8B, 0xB0) : Color.FromArgb(255, 0x7D, 0x5F, 0x8C),
        Color.FromArgb(255, 128, 128, 128),
        dark ? Color.FromArgb(255, 230, 230, 235) : Color.FromArgb(255, 28, 28, 30));

    /// <summary>The colour of <paramref name="tone"/>.</summary>
    internal Color Of(SchedulingTone tone) => tone switch
    {
        SchedulingTone.Away => Away,
        SchedulingTone.Unavailable => Unavailable,
        SchedulingTone.Text => Text,
        _ => Accent,
    };

    /// <summary><paramref name="color"/> at <paramref name="share"/> of its strength.</summary>
    internal static Color Faded(Color color, float share) =>
        Color.FromArgb((byte)MathF.Round(Math.Clamp(share, 0f, 1f) * color.A), color.R, color.G, color.B);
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
    private const float FrameCorner = 4f;
    private const float ReasonIndent = 8f;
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
                ds.FillRectangle(new Rect(0, top + band.Top, width, band.Height), SchedulingPalette.Faded(theme.Line, 0.27f));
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
                Row(ds, frame, frame.Rows[band.Row], band, theme, palette, label, first, last, scrollX, width);
            }
        }

        Headings(ds, frame, theme, label, use24Hour, scrollX, width, pinned, first, last);

        if (frame.Chosen is { } chosen)
        {
            var rect = ChosenRect(chosen, frame.Bands, scrollX);
            var cut = Math.Min(pinned, (float)rect.Height - 1f);
            rect = new Rect(rect.X, rect.Y + cut, rect.Width, rect.Height - cut);
            ds.FillRoundedRectangle(rect, FrameCorner, FrameCorner, SchedulingPalette.Faded(palette.Accent, SchedulingLook.FrameFill));
            var edge = new Rect(rect.X + 0.5, rect.Y + 0.5, Math.Max(rect.Width - 1, 1), Math.Max(rect.Height - 1, 1));
            ds.DrawRoundedRectangle(edge, FrameCorner, FrameCorner, SchedulingPalette.Faded(palette.Accent, SchedulingLook.FrameEdge), 1f);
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

    /// <summary>A block's rectangle in viewport coordinates: two thirds of its row, centred.</summary>
    internal static Rect BlockRect(SchedulingBlock block, SchedulingBand band, float scrollX)
    {
        var left = SchedulingLayout.X((int)block.Day, block.StartMinutes) - scrollX;
        var right = SchedulingLayout.X((int)block.Day, block.EndMinutes) - scrollX;
        var (top, height) = SchedulingLook.BlockSpan(SchedulingLayout.HeaderHeight + band.Top, band.Height);
        return new Rect(left, top, Math.Max(right - left, 1f), height);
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
        float width)
    {
        foreach (var block in SchedulingLook.Blocks(row.State))
        {
            if (block.Day < first || block.Day > last)
            {
                continue;
            }
            Block(ds, BlockRect(block, band, scrollX), block.Kind, palette);
        }
        if (row.State is SchedulingRowState.Unknown unknown)
        {
            Reason(ds, frame.Unknown(unknown.Reason), band, theme, label, width);
        }
    }

    // An Unknown row draws no block, so it never reads as free or busy: only why nothing is known,
    // in secondary text from the visible left edge of its lane, clipped and ellipsised to it.
    private static void Reason(
        CanvasDrawingSession ds, string said, SchedulingBand band, SurfaceTheme theme, CanvasTextFormat label, float width)
    {
        var (top, height) = SchedulingLook.BlockSpan(SchedulingLayout.HeaderHeight + band.Top, band.Height);
        var available = width - (ReasonIndent * 2);
        if (available <= 0f || height <= 0f)
        {
            return;
        }
        using var layout = new CanvasTextLayout(ds, said, label, available, height)
        {
            WordWrapping = CanvasWordWrapping.NoWrap,
            TrimmingGranularity = CanvasTextTrimmingGranularity.Character,
            TrimmingSign = CanvasTrimmingSign.Ellipsis,
        };
        var lane = new Rect(ReasonIndent, top, available, height);
        using var clip = ds.CreateLayer(1f, lane);
        var y = top + ((height - (float)layout.LayoutBounds.Height) / 2f);
        ds.DrawTextLayout(layout, ReasonIndent, y, theme.Muted);
    }

    /// <summary>One block of <paramref name="kind"/> in <paramref name="rect"/>, with rounded ends: what
    /// the timeline and the legend both draw.</summary>
    internal static void Block(CanvasDrawingSession ds, Rect rect, SchedulingBlockKind kind, SchedulingPalette palette)
    {
        if (rect.Width <= 0 || rect.Height <= 0)
        {
            return;
        }
        var look = SchedulingLook.Of(kind);
        var colour = palette.Of(look.Tone);
        var radius = MathF.Min((float)rect.Width, (float)rect.Height) / 2f;
        if (look.Fill > 0f)
        {
            ds.FillRoundedRectangle(rect, radius, radius, SchedulingPalette.Faded(colour, look.Fill));
        }
        if (look.Hatch is { } hatch)
        {
            using var shape = CanvasGeometry.CreateRoundedRectangle(ds, rect, radius, radius);
            using var clip = ds.CreateLayer(1f, shape);
            CalendarHold.HatchArea(ds, rect, SchedulingPalette.Faded(colour, hatch));
        }
        if (look.Edge is { } edge)
        {
            // Inside the block, so the edge never makes it wider than its time.
            var inset = look.EdgeWidth / 2f;
            var inner = new Rect(
                rect.X + inset, rect.Y + inset,
                Math.Max(rect.Width - (inset * 2), 0), Math.Max(rect.Height - (inset * 2), 0));
            var round = MathF.Max(radius - inset, 0f);
            ds.DrawRoundedRectangle(inner, round, round, SchedulingPalette.Faded(colour, edge), look.EdgeWidth);
        }
    }
}
