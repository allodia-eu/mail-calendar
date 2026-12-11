// The event editor's handle on the core's draft (docs/event-editor.md): every control sends its
// change here and draws the view the core hands back. The flyout and the editor window hold the same
// draft, so More options passes it on as it stands. Nothing here decides a default, a time list, a
// scope or a save; the core does.
//
// Free of WinUI, and the core's two functions are delegates, so Mailcal.Tests drives it without the
// native library.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Calendar;

/// <summary>The core's <c>event_draft_change</c>.</summary>
internal delegate EventDraft DraftChangeOf(EventDraft draft, EventDraftChange change);

/// <summary>The core's <c>event_draft_view</c>.</summary>
internal delegate EventDraftView DraftViewOf(EventDraft draft);

/// <summary>One open editor's draft, shared by its controls.</summary>
internal sealed class EventDraftEditor
{
    private readonly DraftChangeOf _changeOf;
    private readonly DraftViewOf _viewOf;

    internal EventDraftEditor(
        EventDraft draft,
        DraftChangeOf? changeOf = null,
        DraftViewOf? viewOf = null,
        InviteeCheckOf? checkOf = null)
    {
        _changeOf = changeOf ?? MailcalBindingsMethods.EventDraftChange;
        _viewOf = viewOf ?? MailcalBindingsMethods.EventDraftView;
        Draft = draft;
        View = _viewOf(draft);
        Roster = new InviteeRoster(
            Attendees,
            draft.Values.Invitees,
            checkOf ?? CoreInviteeCheckOf,
            () => View.Organiser);
        Roster.Changed += TakeRoster;
    }

    /// <summary>The draft as it stands, to hand to the core whole.</summary>
    internal EventDraft Draft { get; private set; }

    /// <summary>What the core says to draw for <see cref="Draft"/>.</summary>
    internal EventDraftView View { get; private set; }

    /// <summary>Raised after every change, with <see cref="View"/> current.</summary>
    internal event Action? Changed;

    /// <summary>Who is invited, as the people controls hold it; every change goes on to the
    /// draft.</summary>
    internal InviteeRoster Roster { get; }

    /// <summary>Whether this draft edits a stored event.</summary>
    internal bool IsEdit => Draft.Origin is not null;

    /// <summary>Everyone on the stored event, organiser first; nobody on a new one.</summary>
    internal IReadOnlyList<EventAttendee> Attendees => Draft.Origin?.Attendees ?? [];

    /// <summary>Makes <paramref name="change"/> through the core and tells every control.</summary>
    internal void Apply(EventDraftChange change)
    {
        Draft = _changeOf(Draft, change);
        View = _viewOf(Draft);
        Changed?.Invoke();
    }

    /// <summary>Whether people can be invited here and their busy times asked for.</summary>
    internal bool CanCheckAvailability => View.OffersInvitees && View.CanCheckAvailability;

    /// <summary>The account and calendar the core knows the picked calendar by.</summary>
    internal (string Account, string Id)? CalendarKey =>
        View.Calendar is { } calendar ? (calendar.Account, calendar.Id) : null;

    /// <summary>The zone the wall clocks are in.</summary>
    internal string Zone => Draft.Zone;

    internal bool AllDay => Draft.Values.AllDay;

    /// <summary>The start's wall clock; an all-day event's day at midnight.</summary>
    internal DateTime Start => Wall(Draft.Values.StartDate, AllDay ? 0 : Draft.Values.StartMinutes);

    /// <summary>The end's wall clock; an all-day event's last day at midnight.</summary>
    internal DateTime End => Wall(Draft.Values.EndDate, AllDay ? 0 : Draft.Values.EndMinutes);

    /// <summary>The stored timed event's start and end as it opened, so its own busy time is not a
    /// clash in the scheduling assistant.</summary>
    internal (DateTime Start, DateTime End)? Opened =>
        IsEdit && !Draft.Opened.AllDay
            ? (Wall(Draft.Opened.StartDate, Draft.Opened.StartMinutes), Wall(Draft.Opened.EndDate, Draft.Opened.EndMinutes))
            : null;

    /// <summary>Sets both ends, as the scheduling assistant does.</summary>
    internal void SetSpan(DateTime start, DateTime end)
    {
        Draft = _changeOf(Draft, new EventDraftChange.StartDate(Day(start)));
        Draft = _changeOf(Draft, new EventDraftChange.StartTime(Minutes(start)));
        Draft = _changeOf(Draft, new EventDraftChange.EndDate(Day(end)));
        Apply(new EventDraftChange.EndTime(Minutes(end)));
    }

    /// <summary>The day a date picker shows, as the core reads one.</summary>
    internal static string Day(DateTime at) => at.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture);

    /// <summary><paramref name="value"/>, <c>YYYY-MM-DD</c>, at <paramref name="minutes"/> past
    /// midnight: a wall clock, no zone.</summary>
    internal static DateTime Wall(string value, uint minutes) =>
        DateTime.TryParseExact(value, "yyyy-MM-dd", CultureInfo.InvariantCulture, DateTimeStyles.None, out var day)
            ? DateTime.SpecifyKind(day, DateTimeKind.Unspecified).AddMinutes(minutes)
            : new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Unspecified);

    private static uint Minutes(DateTime at) => (uint)((at.Hour * 60) + at.Minute);

    // The roster's list is the draft's: a change to who is invited goes to the core, and only a
    // change, since the roster also speaks for its field and its refusal.
    private void TakeRoster()
    {
        if (!Roster.Invitees.SequenceEqual(Draft.Values.Invitees))
        {
            Apply(new EventDraftChange.Invitees([.. Roster.Invitees]));
        }
    }

    private static InviteeCheck CoreInviteeCheckOf(
        string typed, IReadOnlyList<string> invited, string organiser) =>
        MailcalBindingsMethods.CheckMeetingInvitee(typed, [.. invited], organiser);
}
