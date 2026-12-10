// An invitee's answer from the event detail, tested without a dialog: which button is the answer
// already given, that Maybe answers at once and Decline asks first, and that nothing can be pressed
// while an answer is on its way. The Windows twin of Android's EventAnswerTest and Apple's
// EventAnswerTests; the decline question itself is the UI suite's (Mailcal.UiTests, EventAnswerTests).
using System.Linq;
using Allodia.Mailcal.Calendar;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class EventAnswerTests
{
    private static EventDetail Meeting(ResponseStatus? myAnswer) =>
        new(
            "acct", "/cal/m.ics", "work", "Planning", false, "Europe/Amsterdam",
            "2026-08-03T10:00:00", "2026-08-03T11:00:00", null, null, null, null, null, null,
            false, true, false, myAnswer, string.Empty, []);

    // The core's `ChosenAnswer`, as the call sites pass it; Mailcal.Tests loads no native library.
    private static EventAnswer Answer(ResponseStatus status, InvitationResponse? chosen, bool saving = false) =>
        new(status, chosen, saving);

    [Fact]
    public void Only_the_answer_already_given_is_current()
    {
        static InvitationResponse[] Current(EventAnswer answer) =>
            [.. EventAnswer.Choices.Where(answer.IsCurrent)];

        Assert.Equal([InvitationResponse.Accept], Current(Answer(ResponseStatus.Accepted, InvitationResponse.Accept)));
        Assert.Equal([InvitationResponse.Tentative], Current(Answer(ResponseStatus.Tentative, InvitationResponse.Tentative)));
        Assert.Equal([InvitationResponse.Decline], Current(Answer(ResponseStatus.Declined, InvitationResponse.Decline)));
        // An unanswered or delegated meeting offers three plain buttons.
        Assert.Empty(Current(Answer(ResponseStatus.NeedsAction, null)));
        Assert.Empty(Current(Answer(ResponseStatus.Delegated, null)));
    }

    [Fact]
    public void The_detail_offers_no_answer_where_the_core_offers_none() =>
        Assert.Null(EventAnswer.Of(Meeting(myAnswer: null), CalendarWriteStatus.Idle));

    [Fact]
    public void Maybe_answers_at_once()
    {
        var answer = Answer(ResponseStatus.Accepted, InvitationResponse.Accept);
        Assert.Equal(AnswerStep.Send, answer.Press(InvitationResponse.Tentative));
        // The answer already given can be sent again, to add a note.
        Assert.Equal(AnswerStep.Send, answer.Press(InvitationResponse.Accept));
    }

    [Fact]
    public void Decline_asks_first()
    {
        var answer = Answer(ResponseStatus.NeedsAction, null);
        Assert.Equal(AnswerStep.ConfirmDecline, answer.Press(InvitationResponse.Decline));
    }

    [Fact]
    public void Nothing_can_be_pressed_while_an_answer_is_on_its_way()
    {
        var saving = Answer(ResponseStatus.Tentative, InvitationResponse.Tentative, saving: true);
        Assert.False(saving.CanPress());
        Assert.All(EventAnswer.Choices, response => Assert.Equal(AnswerStep.None, saving.Press(response)));

        var settled = Answer(ResponseStatus.Tentative, InvitationResponse.Tentative);
        Assert.True(settled.CanPress());
    }
}
