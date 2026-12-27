// A stand-in for the core's event draft, for tests of what the client does with one: the change
// sets the field it names and nothing else, and the view says who organises and whether people can
// be invited. What the real core decides (defaults, time lists, the meeting, problems, scope) is
// tested in `mailcal-bindings`; nothing in this assembly loads the cdylib.
using System;
using System.Collections.Generic;
using System.Linq;
using Allodia.Mailcal.Calendar;
using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;

namespace Allodia.Mailcal.Tests;

internal static class DraftStub
{
    private static readonly Swatch Plain = new("#ffffff", "#000000", "#cccccc");

    internal static CalendarRow Calendar(
        string account = "acct", string id = "work", string address = "me@example.org", bool canInvite = true) =>
        new(account, address, id, id, new CalendarColor("#336699", Plain, Plain), true, true, canInvite, true,
            CanCheckAvailability: canInvite);

    /// <summary>A new event on <paramref name="calendars"/>, the first picked.</summary>
    internal static EventDraft New(
        CalendarRow[]? calendars = null,
        string zone = "Europe/Amsterdam",
        string date = "2026-08-01",
        uint start = 600,
        uint end = 660,
        bool allDay = false)
    {
        var values = Values(date, start, end, allDay, []);
        return new EventDraft(EventDraftScope.New, null, calendars ?? [Calendar()], false, zone, values, values);
    }

    /// <summary>An edit of a meeting with <paramref name="attendees"/>, opened on the invitees an
    /// organiser may change.</summary>
    internal static EventDraft Edit(
        EventAttendee[] attendees,
        MeetingInvitee[] invitees,
        bool canEditInvitees = true,
        bool allDay = false,
        EventDraftScope scope = EventDraftScope.Event)
    {
        var values = allDay ? Values("2026-08-03", 0, 0, true, invitees) : Values("2026-08-03", 600, 660, false, invitees);
        var origin = new EventDraftOrigin(
            "acct", "/cal/m.ics", string.Empty, attendees, canEditInvitees, null, false, false, null);
        return new EventDraft(scope, origin, [Calendar()], false, "Europe/Amsterdam", values, values);
    }

    internal static EventDraftEditor Editor(EventDraft draft, InviteeCheckOf check) => new(draft, Change, View, check);

    internal static EventDraft Change(EventDraft draft, EventDraftChange change)
    {
        var v = draft.Values;
        var values = change switch
        {
            EventDraftChange.Title c => v with { Title = c.TitleValue },
            EventDraftChange.Calendar c => v with { Calendar = c.Index },
            EventDraftChange.AllDay c => v with { AllDay = c.AllDayValue },
            EventDraftChange.StartDate c => v with { StartDate = c.Date },
            EventDraftChange.StartTime c => v with { StartMinutes = c.Minutes },
            EventDraftChange.EndDate c => v with { EndDate = c.Date },
            EventDraftChange.EndTime c => v with { EndMinutes = c.Minutes },
            EventDraftChange.Location c => v with { Location = c.LocationValue },
            EventDraftChange.Notes c => v with { Notes = c.NotesValue },
            EventDraftChange.Repeat c => v with { Repeat = c.RepeatValue },
            EventDraftChange.Invitees c => v with { Invitees = c.InviteesValue },
            EventDraftChange.Meeting c => v with { Meeting = c.Pick, MeetingChosen = true },
            _ => throw new ArgumentOutOfRangeException(nameof(change)),
        };
        return draft with { Values = values };
    }

    internal static EventDraftView View(EventDraft draft)
    {
        var v = draft.Values;
        var calendar = draft.Calendars.ElementAtOrDefault((int)v.Calendar);
        var offersInvitees = draft.Origin is { } origin
            ? origin.CanEditInvitees && draft.Scope != EventDraftScope.Occurrence
            : calendar?.CanInvite == true;
        return new EventDraftView(
            draft.Scope, calendar, draft.Origin is null, v.Title, v.AllDay, draft.Origin is null, v.StartDate, v.StartMinutes,
            v.EndDate, v.EndMinutes, v.StartDate != v.EndDate, [], [], null, v.Location, v.Notes,
            draft.Scope != EventDraftScope.Occurrence, offersInvitees, calendar?.AccountAddress ?? string.Empty,
            calendar?.CanCheckAvailability == true, calendar?.CanListRooms == true, null, [],
            !Same(v, draft.Opened), new EventDraftActionBar([]));
    }

    // The core's check, in the shape that matters here: an `@`, not already listed, not the organiser.
    internal static InviteeCheck Check(string typed, IReadOnlyList<string> invited, string organiser)
    {
        var address = typed.Trim();
        if (!address.Contains('@'))
        {
            return new InviteeCheck.NotAnAddress();
        }
        if (string.Equals(address, organiser, StringComparison.OrdinalIgnoreCase))
        {
            return new InviteeCheck.Organiser();
        }
        if (invited.Any(other => string.Equals(other, address, StringComparison.OrdinalIgnoreCase)))
        {
            return new InviteeCheck.AlreadyInvited();
        }
        return new InviteeCheck.Valid(address);
    }

    private static EventDraftValues Values(string date, uint start, uint end, bool allDay, MeetingInvitee[] invitees) =>
        new(0, string.Empty, allDay, date, start, date, end, string.Empty, string.Empty, null, invitees,
            new DraftMeetingPick.None(), false);

    // Record equality compares an array by reference, so the invitees are compared by content.
    private static bool Same(EventDraftValues a, EventDraftValues b) =>
        a with { Invitees = [] } == b with { Invitees = [] } && a.Invitees.SequenceEqual(b.Invitees);
}
