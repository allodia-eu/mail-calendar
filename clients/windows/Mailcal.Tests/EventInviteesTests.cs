// The people field's decisions, tested without a window: how the field fills the list, what it
// refuses, and that the list it holds is the draft's. Which invitees a save sends, and where people
// are offered, is the core's draft's, tested in `mailcal-bindings`; it is stood in for here
// (DraftStub). The Windows twin of Android's EventInviteesTest.
using System.Linq;
using Allodia.Mailcal.Calendar;
using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class EventInviteesTests
{
    private const MeetingInviteeRole Required = MeetingInviteeRole.Required;
    private const MeetingInviteeRole Optional = MeetingInviteeRole.Optional;

    private static EventAttendee Attendee(string email, MeetingInviteeRole? role, bool isOrganizer = false) =>
        new(string.Empty, email, isOrganizer, role, ResponseStatus.NeedsAction, IsRoom: false);

    private static EventAttendee[] Roster() =>
    [
        Attendee("me@example.org", null, isOrganizer: true),
        Attendee("grace@example.org", Required),
        Attendee("chair@example.org", null),
    ];

    private static readonly MeetingInvitee Grace = new(null, "grace@example.org", Required, Kind: null);

    private static EventDraftEditor Creating(CalendarRow[]? calendars = null) =>
        DraftStub.Editor(DraftStub.New(calendars), DraftStub.Check);

    private static EventDraftEditor Editing(EventAttendee[]? attendees = null, bool canEditInvitees = true) =>
        DraftStub.Editor(DraftStub.Edit(attendees ?? Roster(), [Grace], canEditInvitees), DraftStub.Check);

    [Fact]
    public void An_address_taken_from_the_field_goes_on_to_the_draft()
    {
        var editor = Creating();
        editor.Roster.FieldChanged("grace@example.org");
        Assert.True(editor.Roster.TakeTyped());
        Assert.Equal([Grace], editor.Draft.Values.Invitees);
        Assert.True(editor.View.Changed);
    }

    [Fact]
    public void A_finished_address_moves_out_of_the_field_into_the_list()
    {
        var editor = Creating();
        editor.Roster.FieldChanged("grace@example.org, ada");
        Assert.Equal(["grace@example.org"], editor.Roster.Invitees.Select(invitee => invitee.Email));
        Assert.Equal("ada", editor.Roster.Field);
        Assert.Equal(["grace@example.org"], editor.Draft.Values.Invitees.Select(invitee => invitee.Email));
    }

    [Fact]
    public void A_refused_address_stays_in_the_field_with_the_reason()
    {
        var editor = Creating();
        foreach (var (typed, said) in new (string, InviteeCheck)[]
        {
            ("not an address", new InviteeCheck.NotAnAddress()),
            ("ME@example.org", new InviteeCheck.Organiser()),
        })
        {
            editor.Roster.FieldChanged(typed);
            Assert.False(editor.Roster.TakeTyped());
            Assert.Equal(said, editor.Roster.Refusal);
            Assert.Equal(typed, editor.Roster.Field);
        }
        editor.Roster.FieldChanged("grace@example.org");
        Assert.True(editor.Roster.TakeTyped());
        Assert.Null(editor.Roster.Refusal);
        editor.Roster.FieldChanged("GRACE@example.org");
        Assert.False(editor.Roster.TakeTyped());
        Assert.Equal(new InviteeCheck.AlreadyInvited(), editor.Roster.Refusal);
    }

    [Fact]
    public void A_finished_address_that_is_refused_stays_in_the_field_rather_than_vanishing()
    {
        // A comma or an accepted suggestion finishes an address; one the core refuses has to be
        // left where it can be corrected.
        var editor = Creating();
        editor.Roster.FieldChanged("me@example.org, ");
        Assert.Empty(editor.Roster.Invitees);
        Assert.Equal(new InviteeCheck.Organiser(), editor.Roster.Refusal);
        Assert.Equal("me@example.org", editor.Roster.Field);
    }

    [Fact]
    public void Everything_from_the_first_refused_address_stays_in_the_field()
    {
        // A paste: the address before the refused one is added, and the refused one and all after
        // it stay where they can be corrected, rather than the refused one vanishing.
        var editor = Creating();
        editor.Roster.FieldChanged("ada@example.org, bob, carol@example.org, dav");
        Assert.Equal(["ada@example.org"], editor.Roster.Invitees.Select(invitee => invitee.Email));
        Assert.Equal(new InviteeCheck.NotAnAddress(), editor.Roster.Refusal);
        Assert.Equal("bob, carol@example.org, dav", editor.Roster.Field);

        // Two refused, nothing typed after: the last goes back into the input, not lost.
        editor.Roster.FieldChanged("bad1, bad2, ");
        Assert.Equal("bad1, bad2", editor.Roster.Field);
    }

    [Fact]
    public void Picking_another_calendar_checks_the_list_against_its_organiser()
    {
        var editor = Creating(
            [DraftStub.Calendar(), DraftStub.Calendar("other", "home", "me@home.example")]);
        editor.Roster.FieldChanged("me@home.example");
        Assert.True(editor.Roster.TakeTyped());

        // The account that owns the next calendar is the one already on the list.
        editor.Apply(new EventDraftChange.Calendar(1));
        Assert.False(editor.Roster.Recheck());
        Assert.Equal(new InviteeCheck.Organiser(), editor.Roster.Refusal);
        Assert.False(editor.Roster.TakeTyped());

        editor.Roster.Remove(0);
        Assert.Null(editor.Roster.Refusal);
        Assert.True(editor.Roster.TakeTyped());
        Assert.Empty(editor.Draft.Values.Invitees);
    }

    [Fact]
    public void An_organiser_opens_the_list_with_the_rows_they_may_edit()
    {
        var editor = Editing();
        Assert.True(editor.View.OffersInvitees);
        Assert.Equal([Grace], editor.Roster.Invitees);
        Assert.False(editor.View.Changed);

        // The chair is on the meeting already, though no control here may change their row.
        editor.Roster.FieldChanged("chair@example.org");
        Assert.False(editor.Roster.TakeTyped());

        editor.Roster.SetOptional(0, true);
        Assert.Equal([Grace with { Role = Optional }], editor.Draft.Values.Invitees);
    }

    [Fact]
    public void An_existing_meeting_keeps_its_last_invitee_and_a_create_does_not_have_to()
    {
        // The chair is still on the meeting, so Grace may go.
        Assert.False(Editing().Roster.KeepsLastInvitee);

        var withoutChair = Editing(Roster()[..2]);
        Assert.True(withoutChair.Roster.KeepsLastInvitee);
        withoutChair.Roster.FieldChanged("ada@example.org");
        withoutChair.Roster.TakeTyped();
        Assert.False(withoutChair.Roster.KeepsLastInvitee);

        // A create may become an appointment.
        var create = Creating();
        create.Roster.FieldChanged("ada@example.org");
        create.Roster.TakeTyped();
        Assert.False(create.Roster.KeepsLastInvitee);
    }

    [Fact]
    public void A_list_left_as_it_opened_sends_no_change_to_the_draft()
    {
        // A field edit that adds nobody is the roster's own state, not a change to who is invited.
        var editor = Editing();
        var before = editor.Draft;
        editor.Roster.FieldChanged("ad");
        Assert.Same(before, editor.Draft);
    }
}
