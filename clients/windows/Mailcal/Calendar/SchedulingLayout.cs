// The scheduling assistant's geometry (docs/scheduling-assistant.md, rule 14): the core's unit-free
// blocks (a day column and wall-clock minutes) multiplied by an hour width, the bands the people
// column and the timeline share, and where a drag or a click puts the chosen time.
//
// Pure, BCL only, so Mailcal.Tests links it: the people column is composed WinUI and the timeline is
// drawn, and the two line up only because both read their tops from Bands.
using System;
using System.Collections.Generic;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Calendar;

/// <summary>What a horizontal band of the assistant holds.</summary>
internal enum SchedulingBandKind
{
    /// <summary>A group's heading: Organiser, Required, Optional, Rooms.</summary>
    Heading,

    /// <summary>One person or room: <see cref="SchedulingBand.Row"/> indexes the snapshot's rows.</summary>
    Row,

    /// <summary>The field a group's people are added in.</summary>
    Add,
}

/// <summary>One band, its top measured from the first band's.</summary>
internal readonly record struct SchedulingBand(
    SchedulingBandKind Kind, SchedulingGroup Group, int Row, float Top, float Height)
{
    internal float Bottom => Top + Height;
}

/// <summary>The assistant's unit-free geometry, in DIPs.</summary>
internal static class SchedulingLayout
{
    /// <summary>One hour of the timeline.</summary>
    internal const float HourWidth = 48f;

    /// <summary>One day of the timeline.</summary>
    internal const float DayWidth = HourWidth * 24f;

    /// <summary>The two lines over the rows: the day, then the hours.</summary>
    internal const float HeaderHeight = 44f;

    internal const float HeadingHeight = 32f;
    internal const float RowHeight = 44f;
    internal const float AddHeight = 44f;

    /// <summary>The note under the Rooms field about how complete the listing is.</summary>
    internal const float RoomsNoteHeight = 52f;

    /// <summary>Where a drag or a click lands: on the quarter hour.</summary>
    internal const int SnapMinutes = 15;

    /// <summary>How many days the timeline shows at once; a week, well inside the core's month.</summary>
    internal const int WindowDays = 7;

    private static readonly SchedulingGroup[] Order =
        [SchedulingGroup.Organiser, SchedulingGroup.Required, SchedulingGroup.Optional, SchedulingGroup.Rooms];

    /// <summary>Where minute <paramref name="minutes"/> of day column <paramref name="day"/> is.</summary>
    internal static float X(int day, uint minutes) => (day * DayWidth) + (minutes * HourWidth / 60f);

    /// <summary>The width of <paramref name="days"/> day columns.</summary>
    internal static float ContentWidth(int days) => Math.Max(days, 0) * DayWidth;

    /// <summary>
    /// The bands, in drawing order. A group is drawn when it has a row, and, where people can be
    /// invited, every group but the organiser's is drawn with its field even while it is empty;
    /// with <paramref name="roomsNote"/>, the Rooms field has a note under it.
    /// </summary>
    internal static IReadOnlyList<SchedulingBand> Bands(
        IReadOnlyList<SchedulingGroup> rows, bool canInvite, bool roomsNote = false)
    {
        var bands = new List<SchedulingBand>();
        var top = 0f;
        void Add(SchedulingBandKind kind, SchedulingGroup group, int row, float height)
        {
            bands.Add(new SchedulingBand(kind, group, row, top, height));
            top += height;
        }
        foreach (var group in Order)
        {
            var addable = canInvite && group != SchedulingGroup.Organiser;
            var any = false;
            for (var i = 0; i < rows.Count; i++)
            {
                any |= rows[i] == group;
            }
            if (!any && !addable)
            {
                continue;
            }
            Add(SchedulingBandKind.Heading, group, -1, HeadingHeight);
            for (var i = 0; i < rows.Count; i++)
            {
                if (rows[i] == group)
                {
                    Add(SchedulingBandKind.Row, group, i, RowHeight);
                }
            }
            if (addable)
            {
                var note = roomsNote && group == SchedulingGroup.Rooms ? RoomsNoteHeight : 0f;
                Add(SchedulingBandKind.Add, group, -1, AddHeight + note);
            }
        }
        return bands;
    }

    /// <summary>The height <paramref name="bands"/> take together.</summary>
    internal static float Height(IReadOnlyList<SchedulingBand> bands) =>
        bands.Count == 0 ? 0f : bands[^1].Bottom;

    /// <summary>
    /// The chosen time moved by a drag of <paramref name="dx"/>: its start lands on the quarter hour
    /// nearest to where the drag put it, and it keeps its length.
    /// </summary>
    internal static (DateTime Start, DateTime End) Moved(DateTime start, DateTime end, float dx)
    {
        var moved = start.AddMinutes(dx / HourWidth * 60f);
        var snapped = Snap(moved);
        return (snapped, snapped + (end - start));
    }

    /// <summary>
    /// The chosen time put where a click at <paramref name="x"/> landed, on the timeline whose first
    /// day is <paramref name="first"/>: its start on the quarter hour at or before the click, its
    /// length kept.
    /// </summary>
    internal static (DateTime Start, DateTime End) PlacedAt(DateOnly first, float x, TimeSpan length)
    {
        var minutes = Math.Max(0, (int)MathF.Floor(x / HourWidth * 60f));
        minutes -= minutes % SnapMinutes;
        var start = first.ToDateTime(TimeOnly.MinValue, DateTimeKind.Unspecified).AddMinutes(minutes);
        return (start, start + length);
    }

    /// <summary>
    /// The first day the timeline shows for a meeting starting on <paramref name="day"/>: the one it
    /// shows already, <paramref name="first"/>, while the day is in it, else the meeting's own day.
    /// </summary>
    internal static DateOnly WindowFor(DateOnly day, DateOnly? first)
    {
        if (first is { } shown && day >= shown && day < shown.AddDays(WindowDays))
        {
            return shown;
        }
        return day;
    }

    /// <summary>
    /// The scroll offset that brings the chosen time into a viewport <paramref name="viewport"/>
    /// wide, starting an hour before it; <paramref name="current"/> is kept while the time is
    /// already in view.
    /// </summary>
    internal static float ScrollToShow(float start, float end, float viewport, float content, float current)
    {
        var max = Math.Max(content - viewport, 0f);
        if (start >= current && end <= current + viewport)
        {
            return Math.Clamp(current, 0f, max);
        }
        return Math.Clamp(start - HourWidth, 0f, max);
    }

    /// <summary>
    /// The scroll offset the timeline opens at (rule 14): <paramref name="opens"/>, the core's
    /// opening minute on the meeting's first day, at the left edge; further only when the meeting's
    /// end would be out of view, and then no further than an hour before its start.
    /// </summary>
    internal static float OpenAt(float opens, float start, float end, float viewport, float content)
    {
        var at = end > opens + viewport ? Math.Max(opens, Math.Min(end - viewport, start - HourWidth)) : opens;
        return Math.Clamp(at, 0f, Math.Max(content - viewport, 0f));
    }

    private static DateTime Snap(DateTime at)
    {
        var minutes = (at.Hour * 60) + at.Minute + (at.Second / 60d);
        var snapped = Math.Round(minutes / SnapMinutes, MidpointRounding.AwayFromZero) * SnapMinutes;
        return at.Date.AddMinutes(snapped);
    }
}
