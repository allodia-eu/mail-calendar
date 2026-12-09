// The scheduling assistant's client half, tested without a window (docs/scheduling-assistant.md):
// what the editor sends its session, the geometry the people column and the timeline share, where a
// drag or a click puts the chosen time, and rooms on the roster. What the core decides from these
// (rows, blocks, free, suggestions) is tested in mailcal-viewmodel and mailcal-app.
using System;
using System.Collections.Generic;
using System.Linq;
using Allodia.Mailcal.Calendar;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class SchedulingAssistantTests
{
    private static readonly DateTime Now = new(2026, 8, 1, 9, 15, 0, DateTimeKind.Unspecified);

    private static InviteeCheck Check(string typed, IReadOnlyList<string> invited, string organiser)
    {
        var address = typed.Trim();
        if (!address.Contains('@'))
        {
            return new InviteeCheck.NotAnAddress();
        }
        if (invited.Any(other => string.Equals(other, address, StringComparison.OrdinalIgnoreCase)))
        {
            return new InviteeCheck.AlreadyInvited();
        }
        return string.Equals(address, organiser, StringComparison.OrdinalIgnoreCase)
            ? new InviteeCheck.Organiser()
            : new InviteeCheck.Valid(address);
    }

    private static EventEditorState Creating(string zone = "Europe/Amsterdam") =>
        EventEditorState.Create(
            new CalendarChoice("acct", "work", "Work", "me@example.org", CanInvite: true),
            zone, Now, inviteeCheckOf: Check);

    private static EventEditorState Editing(bool allDay = false) =>
        EventEditorState.Edit(
            new EventDetail(
                "acct", "/cal/m.ics", "work", "Planning", allDay, "Europe/Amsterdam",
                allDay ? "2026-08-03" : "2026-08-03T10:00:00", allDay ? "2026-08-04" : "2026-08-03T11:00:00",
                null, null, null, null, null, null, false, true, true, null, string.Empty,
                [new EventAttendee(string.Empty, "me@example.org", true, null, ResponseStatus.Accepted, IsRoom: false)],
                null, null, Array.Empty<EventConference>()),
            "Work",
            inviteeCheckOf: Check);

    private static (SchedulingSession Session, List<SchedulingIntent> Sent) Session()
    {
        var sent = new List<SchedulingIntent>();
        return (new SchedulingSession(sent.Add), sent);
    }

    [Fact]
    public void ANewEventOpensWithItsCalendarAndZoneAndNoOriginalTime()
    {
        var open = SchedulingSession.Open(Creating(), "Europe/Berlin");
        Assert.Equal(new SchedulingIntent.Open("acct", "work", "Europe/Amsterdam", null, null), open);
    }

    [Fact]
    public void AnEventWithNoZoneOfItsOwnIsAskedAboutInTheAppsZone() =>
        Assert.Equal("Europe/Berlin", SchedulingSession.Open(Creating(zone: string.Empty), "Europe/Berlin").Zone);

    [Fact]
    public void AnEditedMeetingCarriesTheTimeItOpenedWithEvenAfterItMoves()
    {
        var editor = Editing();
        editor.Start = editor.Start.AddHours(2);
        editor.End = editor.End.AddHours(2);
        var open = SchedulingSession.Open(editor, "UTC");
        Assert.Equal("2026-08-03T10:00:00", open.OriginalStart);
        Assert.Equal("2026-08-03T11:00:00", open.OriginalEnd);
    }

    [Fact]
    public void AnAllDayMeetingCarriesNoOriginalTime()
    {
        var open = SchedulingSession.Open(Editing(allDay: true), "UTC");
        Assert.Null(open.OriginalStart);
        Assert.Null(open.OriginalEnd);
    }

    [Fact]
    public void AnAllDayUpdateIsInWholeDaysEndingTheDayAfterTheLast()
    {
        var editor = Creating();
        editor.AllDay = true;
        editor.Start = new DateTime(2026, 8, 3, 0, 0, 0, DateTimeKind.Unspecified);
        editor.End = new DateTime(2026, 8, 4, 0, 0, 0, DateTimeKind.Unspecified);
        var update = SchedulingSession.Update(editor);
        Assert.Equal(("2026-08-03", "2026-08-05", true), (update.Start, update.End, update.AllDay));
    }

    [Fact]
    public void AnUpdateCarriesEveryoneAndRoomsAsRooms()
    {
        var editor = Creating();
        editor.Roster.Invite("ann@example.org", MeetingInviteeRole.Required, null);
        editor.Roster.Invite("bob@example.org", MeetingInviteeRole.Optional, null);
        editor.Roster.Invite("room@example.org", MeetingInviteeRole.Required, MeetingInviteeKind.Room, "Amstel room");
        var update = SchedulingSession.Update(editor);
        Assert.Equal("2026-08-01T10:00:00", update.Start);
        Assert.Equal(
            [
                new MeetingInvitee(null, "ann@example.org", MeetingInviteeRole.Required, null),
                new MeetingInvitee(null, "bob@example.org", MeetingInviteeRole.Optional, null),
                new MeetingInvitee("Amstel room", "room@example.org", MeetingInviteeRole.Required, MeetingInviteeKind.Room),
            ],
            update.People);
    }

    [Fact]
    public void BeginOpensOnceThenSendsTheTimeAndTheWeekItStartsIn()
    {
        var (session, sent) = Session();
        var editor = Creating();
        session.Begin(editor, "UTC");
        session.Begin(editor, "UTC");
        Assert.Single(sent.OfType<SchedulingIntent.Open>());
        Assert.Equal(new SchedulingIntent.ShowDays("2026-08-01", 7), sent.OfType<SchedulingIntent.ShowDays>().Single());
        Assert.Equal(2, sent.OfType<SchedulingIntent.Update>().Count());
    }

    [Fact]
    public void AnotherCalendarIsAnotherSession()
    {
        var (session, sent) = Session();
        var editor = Creating();
        session.Begin(editor, "UTC");
        editor.Calendar = new CalendarChoice("other", "home", "Home", "me@other.org", CanInvite: true);
        session.Begin(editor, "UTC");
        Assert.Equal(["acct", "other"], sent.OfType<SchedulingIntent.Open>().Select(open => open.Account));
    }

    [Fact]
    public void AChangeOfPeopleLeavesTheWeekShownAloneAndAChangeOfDayFollowsTheMeeting()
    {
        var (session, sent) = Session();
        var editor = Creating();
        session.Begin(editor, "UTC");
        session.Show(new DateOnly(2026, 8, 15));
        editor.Roster.Invite("ann@example.org", MeetingInviteeRole.Required, null);
        session.Changed(editor);
        Assert.Equal(new DateOnly(2026, 8, 15), session.FirstDay);

        editor.Start = editor.Start.AddDays(1);
        editor.End = editor.End.AddDays(1);
        session.Changed(editor);
        Assert.Equal(new DateOnly(2026, 8, 2), session.FirstDay);
        Assert.Equal(new SchedulingIntent.ShowDays("2026-08-02", 7), sent[^1]);
    }

    [Fact]
    public void ADayInsideTheWeekShownKeepsIt()
    {
        var (session, _) = Session();
        var editor = Creating();
        session.Begin(editor, "UTC");
        editor.Start = editor.Start.AddDays(3);
        editor.End = editor.End.AddDays(3);
        session.Changed(editor);
        Assert.Equal(new DateOnly(2026, 8, 1), session.FirstDay);
    }

    [Fact]
    public void NothingIsSentBeforeTheSessionOpensOrAfterItEnds()
    {
        var (session, sent) = Session();
        var editor = Creating();
        session.Changed(editor);
        session.ListRooms();
        session.End();
        Assert.Empty(sent);
        session.Begin(editor, "UTC");
        session.End();
        session.Changed(editor);
        Assert.IsType<SchedulingIntent.Close>(sent[^1]);
        Assert.False(session.IsOpen);
    }

    [Fact]
    public void ADragLandsOnTheQuarterHourAndKeepsTheLength()
    {
        var start = new DateTime(2026, 8, 3, 10, 0, 0, DateTimeKind.Unspecified);
        var end = start.AddMinutes(45);
        // 20 minutes of drag rounds to a quarter hour.
        var (movedStart, movedEnd) = SchedulingLayout.Moved(start, end, 20f / 60f * SchedulingLayout.HourWidth);
        Assert.Equal(start.AddMinutes(15), movedStart);
        Assert.Equal(TimeSpan.FromMinutes(45), movedEnd - movedStart);
        var (back, _) = SchedulingLayout.Moved(start, end, -SchedulingLayout.DayWidth);
        Assert.Equal(start.AddDays(-1), back);
    }

    [Fact]
    public void AClickPutsTheStartOnTheQuarterHourBeforeIt()
    {
        var first = new DateOnly(2026, 8, 3);
        var x = SchedulingLayout.DayWidth + (14.4f * SchedulingLayout.HourWidth);
        var (start, end) = SchedulingLayout.PlacedAt(first, x, TimeSpan.FromHours(1));
        Assert.Equal(new DateTime(2026, 8, 4, 14, 15, 0, DateTimeKind.Unspecified), start);
        Assert.Equal(start.AddHours(1), end);
    }

    [Fact]
    public void ABlockIsPlacedByItsDayAndMinutes() =>
        Assert.Equal(SchedulingLayout.DayWidth + (9.5f * SchedulingLayout.HourWidth), SchedulingLayout.X(1, 570));

    [Fact]
    public void BandsGroupRowsInOrderWithAFieldUnderEachGroupButTheOrganisers()
    {
        var groups = new[] { SchedulingGroup.Organiser, SchedulingGroup.Rooms, SchedulingGroup.Required };
        var bands = SchedulingLayout.Bands(groups, canInvite: true);
        Assert.Equal(
            [
                (SchedulingBandKind.Heading, SchedulingGroup.Organiser, -1),
                (SchedulingBandKind.Row, SchedulingGroup.Organiser, 0),
                (SchedulingBandKind.Heading, SchedulingGroup.Required, -1),
                (SchedulingBandKind.Row, SchedulingGroup.Required, 2),
                (SchedulingBandKind.Add, SchedulingGroup.Required, -1),
                (SchedulingBandKind.Heading, SchedulingGroup.Optional, -1),
                (SchedulingBandKind.Add, SchedulingGroup.Optional, -1),
                (SchedulingBandKind.Heading, SchedulingGroup.Rooms, -1),
                (SchedulingBandKind.Row, SchedulingGroup.Rooms, 1),
                (SchedulingBandKind.Add, SchedulingGroup.Rooms, -1),
            ],
            bands.Select(band => (band.Kind, band.Group, band.Row)));
        for (var i = 1; i < bands.Count; i++)
        {
            Assert.Equal(bands[i - 1].Bottom, bands[i].Top);
        }
    }

    [Fact]
    public void WithoutInvitingOnlyGroupsWithRowsAreDrawnAndTheRoomsNoteAddsItsHeight()
    {
        var bands = SchedulingLayout.Bands([SchedulingGroup.Organiser], canInvite: false, roomsNote: true);
        Assert.Equal(2, bands.Count);
        var noted = SchedulingLayout.Bands([], canInvite: true, roomsNote: true);
        Assert.Equal(SchedulingLayout.AddHeight + SchedulingLayout.RoomsNoteHeight, noted[^1].Height);
    }

    [Fact]
    public void TheViewMovesOnlyWhenTheChosenTimeIsOutOfIt()
    {
        Assert.Equal(300f, SchedulingLayout.ScrollToShow(400f, 500f, 600f, 8000f, 300f));
        Assert.Equal(1952f, SchedulingLayout.ScrollToShow(2000f, 2100f, 600f, 8000f, 0f));
        Assert.Equal(0f, SchedulingLayout.ScrollToShow(10f, 100f, 600f, 8000f, float.MinValue));
    }

    [Fact]
    public void ARoomIsInvitedAsARoomAndARefusedAddressStaysToBeCorrected()
    {
        var editor = Creating();
        var (refusal, left) = editor.Roster.Invite("ann@example.org, nobody", MeetingInviteeRole.Optional, null);
        Assert.IsType<InviteeCheck.NotAnAddress>(refusal);
        Assert.Equal("nobody", left);
        Assert.Equal(MeetingInviteeRole.Optional, editor.Roster.Invitees.Single().Role);
        Assert.Null(editor.Roster.Refusal);

        editor.Roster.Invite("room@example.org", MeetingInviteeRole.Required, MeetingInviteeKind.Room, "Amstel room");
        Assert.Equal(MeetingInviteeKind.Room, editor.Roster.Invitees[^1].Kind);
        Assert.True(editor.Roster.CanRemove("ROOM@example.org"));
        editor.Roster.Remove("room@example.org");
        Assert.DoesNotContain(editor.Roster.Invitees, invitee => invitee.Kind == MeetingInviteeKind.Room);
    }
}
