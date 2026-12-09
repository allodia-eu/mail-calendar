// What the event editor tells the scheduling assistant's session (docs/scheduling-assistant.md,
// rule 8): Open with the calendar's account, the calendar and the zone, Update with the time and
// the people on every change, ShowDays with the days the timeline shows, ListRooms, and Close when
// the editor closes. The core waits until the changes stop before it asks, so nothing here waits.
//
// A plain class over a send delegate, for the reason EventEditorState is one: Mailcal.Tests reads
// what it sends without the native library.
using System;
using System.Globalization;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Calendar;

/// <summary>One editor's scheduling session.</summary>
internal sealed class SchedulingSession(Action<SchedulingIntent> send)
{
    // The calendar the session was opened for: another calendar is another session (rule 1).
    private (string Account, string Calendar)? _opened;

    // The day the meeting started on when the timeline last followed it: a change of people
    // leaves the week the person moved to alone, a change of day brings the meeting back into view.
    private DateOnly? _followed;

    /// <summary>The first day the timeline shows, once it has said.</summary>
    internal DateOnly? FirstDay { get; private set; }

    /// <summary>The zone the session asks in, once it is open.</summary>
    internal string Zone { get; private set; } = string.Empty;

    /// <summary>Whether a session is open.</summary>
    internal bool IsOpen => _opened is not null;

    /// <summary>
    /// Opens the session for the editor's calendar, or opens it again when the calendar changed
    /// since, then sends what the editor holds. Nothing is sent without a calendar.
    /// </summary>
    /// <param name="fallbackZone">The zone to ask in when the event has none of its own (a
    /// floating event): the app's.</param>
    internal void Begin(EventEditorState state, string fallbackZone)
    {
        if (state.Calendar is not { } calendar)
        {
            return;
        }
        var key = (calendar.Account, calendar.Id);
        if (_opened != key)
        {
            var open = Open(state, fallbackZone);
            send(open);
            Zone = open.Zone;
            _opened = key;
            FirstDay = null;
            _followed = null;
        }
        Changed(state);
    }

    /// <summary>The editor's time or people changed.</summary>
    internal void Changed(EventEditorState state)
    {
        if (_opened is null)
        {
            return;
        }
        send(Update(state));
        var day = DateOnly.FromDateTime(state.Start);
        if (day == _followed)
        {
            return;
        }
        _followed = day;
        var first = SchedulingLayout.WindowFor(day, FirstDay);
        if (first != FirstDay)
        {
            Show(first);
        }
    }

    /// <summary>The timeline shows the week from <paramref name="first"/>.</summary>
    internal void Show(DateOnly first)
    {
        if (_opened is null)
        {
            return;
        }
        FirstDay = first;
        send(new SchedulingIntent.ShowDays(
            first.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture), SchedulingLayout.WindowDays));
    }

    /// <summary>The rooms the account can book are wanted.</summary>
    internal void ListRooms()
    {
        if (_opened is not null)
        {
            send(new SchedulingIntent.ListRooms());
        }
    }

    /// <summary>The editor closed: the core drops everything it held.</summary>
    internal void End()
    {
        if (_opened is null)
        {
            return;
        }
        send(new SchedulingIntent.Close());
        _opened = null;
        FirstDay = null;
        _followed = null;
    }

    /// <summary>The Open for <paramref name="state"/>: an existing timed meeting carries the time it
    /// had when the editor opened, so its own busy period is drawn as the meeting (rule 7).</summary>
    internal static SchedulingIntent.Open Open(EventEditorState state, string fallbackZone)
    {
        var calendar = state.Calendar ?? throw new InvalidOperationException("an editor with no calendar");
        var opened = state.Opened;
        return new SchedulingIntent.Open(
            calendar.Account,
            calendar.Id,
            string.IsNullOrEmpty(state.Zone) ? fallbackZone : state.Zone,
            opened is { } a ? Wall(a.Start) : null,
            opened is { } b ? Wall(b.End) : null);
    }

    /// <summary>The Update for <paramref name="state"/>: an all-day event in whole days, its end
    /// the day after its last; everyone invited, rooms as rooms.</summary>
    internal static SchedulingIntent.Update Update(EventEditorState state) =>
        state.AllDay
            ? new SchedulingIntent.Update(
                Day(state.Start), Day(state.End.AddDays(1)), true, [.. state.Roster.Invitees])
            : new SchedulingIntent.Update(
                Wall(state.Start), Wall(state.End), false, [.. state.Roster.Invitees]);

    private static string Wall(DateTime at) => at.ToString("yyyy-MM-ddTHH:mm:ss", CultureInfo.InvariantCulture);

    private static string Day(DateTime at) => at.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture);
}
