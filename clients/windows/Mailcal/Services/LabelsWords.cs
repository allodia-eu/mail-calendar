// How labels are worded (docs/labels.md): every state and refusal the core gives, put into the
// catalog's words. Nothing is decided here about a label; WinUI-free and L10n-free, so
// Mailcal.Tests can pin the wording.

using System.Linq;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

internal sealed class LabelsWords(LabelsCatalog say)
{
    /// <summary>Between an account and what it offers, as the Rules page's picker says it.</summary>
    private const string Between = " · ";

    /// <summary>What an account offers where that is not labels; nothing where it offers them.</summary>
    internal string? Offer(LabelsOffer offer) => offer switch
    {
        LabelsOffer.NotOffered => say.OfferNotOffered,
        LabelsOffer.NotConnected => say.OfferNotConnected,
        LabelsOffer.NotKnownYet => say.OfferNotKnownYet,
        _ => null,
    };

    /// <summary>An account as the page's picker lists it: its address, and what it offers where
    /// that is not labels.</summary>
    internal string Account(LabelsAccount account) =>
        Offer(account.Offer) is { } offer ? $"{account.Email}{Between}{offer}" : account.Email;

    /// <summary>Why a name cannot be given to a label.</summary>
    internal string Problem(LabelNameProblem problem) => problem switch
    {
        LabelNameProblem.Blank => say.NameBlank,
        LabelNameProblem.Padded => say.NamePadded,
        LabelNameProblem.TooLong tooLong => say.NameTooLong((int)tooLong.Max),
        LabelNameProblem.Taken => say.NameTaken,
        LabelNameProblem.CaseOnly => say.NameCaseOnly,
        LabelNameProblem.Reserved => say.NameReserved,
        _ => say.NameUnusable,
    };

    /// <summary>What a name field shows for <paramref name="check"/>: whether its button can be
    /// pressed, and the line under it. A blank field says nothing: there is nothing to refuse yet.</summary>
    internal (bool Ok, string Line) Name(LabelNameCheck check) => check switch
    {
        LabelNameCheck.Valid => (true, string.Empty),
        LabelNameCheck.Refused { Problem: LabelNameProblem.Blank } => (false, string.Empty),
        LabelNameCheck.Refused refused => (false, Problem(refused.Problem)),
        _ => (false, string.Empty),
    };

    /// <summary>What the picker's New label… field shows for the core's answer: <c>null</c> is the
    /// account's labels being drawn again, which holds the button until the next answer.</summary>
    internal (bool Ok, string Line) NewLabel(NewLabel? answer) => answer switch
    {
        uniffi.mailcal_bindings.NewLabel.Create or uniffi.mailcal_bindings.NewLabel.Existing => (true, string.Empty),
        uniffi.mailcal_bindings.NewLabel.Refused { Problem: LabelNameProblem.Blank } => (false, string.Empty),
        uniffi.mailcal_bindings.NewLabel.Refused refused => (false, Problem(refused.Problem)),
        _ => (false, string.Empty),
    };

    /// <summary>What a change came to.</summary>
    internal string Outcome(LabelsOutcome outcome) => outcome.Result switch
    {
        LabelsResult.Done => outcome.Change switch
        {
            LabelChangeKind.Create => say.OutcomeCreated,
            LabelChangeKind.Rename => say.OutcomeRenamed,
            LabelChangeKind.Recolour => say.OutcomeRecoloured,
            _ => say.OutcomeDeleted,
        },
        LabelsResult.Queued => say.OutcomeQueued,
        LabelsResult.MayHaveSaved => say.OutcomeMayHaveSaved,
        LabelsResult.Refused refused => Problem(refused.Problem),
        LabelsResult.NameTaken => say.NameTaken,
        LabelsResult.ChangedElsewhere => say.OutcomeChangedElsewhere,
        LabelsResult.Failed { Failure: LabelsFailure.Unreachable } => say.OutcomeUnreachable,
        LabelsResult.Failed { Failure: LabelsFailure.SignIn } => say.OutcomeSignIn,
        LabelsResult.Failed { Failure: LabelsFailure.NotPermitted } => say.OutcomeNotPermitted,
        LabelsResult.Failed => say.OutcomeFailed,
        _ => say.OutcomeAccountGone,
    };

    /// <summary>Whether an outcome says a change did not go as asked, drawn as an error. A change
    /// that waits for the account is said plainly: it is made when the account answers.</summary>
    internal static bool IsFailure(LabelsOutcome outcome) =>
        outcome.Result is not (LabelsResult.Done or LabelsResult.Queued);

    /// <summary>The question Delete asks: the label comes off every message and the mail stays,
    /// and what the account's note adds.</summary>
    internal (string Title, string Message) Delete(string name, LabelDeleteNote note)
    {
        var added = note switch
        {
            LabelDeleteNote.SublabelsStay => say.DeleteSublabelsStay,
            LabelDeleteNote.EventsAndContacts => say.DeleteEventsContacts,
            LabelDeleteNote.ForgetsDeviceName => say.DeleteDevice,
            _ => null,
        };
        return (say.DeleteTitle(name), added is null ? say.DeleteMessage : $"{say.DeleteMessage} {added}");
    }

    /// <summary>A swatch, spoken by its place in the palette, never by its value.</summary>
    internal string Colour(int index, int count) => say.ColourNumber(index + 1, count);

    /// <summary>The chip that stands for the labels a row leaves out.</summary>
    internal string More(uint more) => say.More((int)more);

    /// <summary>What a row says of its labels after its own name: each shown label's name, then how
    /// many more it carries. Empty for a row without labels.</summary>
    internal string Spoken(IReadOnlyList<LabelLook> shown, uint more)
    {
        var parts = shown.Select(look => look.Name).ToList();
        if (more > 0)
        {
            parts.Add(say.MoreDescription((int)more));
        }
        return parts.Count == 0 ? string.Empty : ", " + string.Join(", ", parts);
    }

    /// <summary>What a label's chip does, said for assistive technology.</summary>
    internal string Search(string name) => say.SearchAction(name);
}
