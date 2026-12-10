// An invitee's answer in an event's detail: the decisions behind Accept, Maybe and Decline, with no
// WinUI in them, so Mailcal.Tests can drive them. The twin of Apple's EventAnswer and Android's
// EventAnswer.kt; the buttons are Dialogs/EventDetailDialog.Answer.cs.
//
// Offered only where the core sets `EventDetail.MyAnswer`: the account is invited, does not
// organise the meeting, and has a way to tell the organiser (docs/calendar.md, "Answering from the
// calendar"). The answer already given is the checked, accent button and stays pressable. Accept and
// Maybe go at once and the detail stays open; Decline asks first, because a
// declined meeting leaves the calendar and the detail with it.
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Calendar;

/// <summary>What pressing an answer does.</summary>
internal enum AnswerStep
{
    /// <summary>Nothing: the button cannot be pressed.</summary>
    None,

    /// <summary>Send the answer now.</summary>
    Send,

    /// <summary>Ask before declining; nothing is sent until the user confirms.</summary>
    ConfirmDecline,
}

/// <summary>The answer row's decisions.</summary>
/// <param name="Current">What this account has answered so far.</param>
/// <param name="Chosen">The button that answer belongs to, as the core's <c>ChosenAnswer</c> names it;
/// passed in so that this record needs no native library.</param>
/// <param name="Saving">Whether a calendar write is on its way: an answer is, and a second would
/// race it.</param>
internal sealed record EventAnswer(ResponseStatus Current, InvitationResponse? Chosen, bool Saving)
{
    /// <summary>The three answers, in the order the row draws them.</summary>
    internal static readonly InvitationResponse[] Choices =
        [InvitationResponse.Accept, InvitationResponse.Tentative, InvitationResponse.Decline];

    /// <summary>
    /// The answer an event's detail offers, or <c>null</c> where the core offers none: this account
    /// organises the meeting, it is an appointment, or nothing would reach the organiser.
    /// </summary>
    internal static EventAnswer? Of(EventDetail detail, CalendarWriteStatus status) =>
        detail.MyAnswer is { } current ? new EventAnswer(
            current, MailcalBindingsMethods.ChosenAnswer(current), status == CalendarWriteStatus.Saving) : null;

    /// <summary>Whether <paramref name="response"/> is the answer already given, as the core names it.</summary>
    internal bool IsCurrent(InvitationResponse response) => Chosen == response;

    /// <summary>Any button can be pressed unless an answer is on its way, the one already given
    /// included: answering again is how a note reaches the organiser.</summary>
    internal bool CanPress() => !Saving;

    internal AnswerStep Press(InvitationResponse response)
    {
        if (!CanPress())
        {
            return AnswerStep.None;
        }
        return response == InvitationResponse.Decline ? AnswerStep.ConfirmDecline : AnswerStep.Send;
    }
}
