// Settings → Automatic replies in words: every kind, reason and outcome the core's records carry,
// worded from the catalog (docs/automatic-replies.md). The core decides what each one is; this only
// says it, as the Apple, Linux and Android clients do, so a support answer quotes one line on all.
// WinUI-free and L10n-free, so Mailcal.Tests can link it; AutomaticRepliesCatalog.App fills it.

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

/// <summary>The catalog's <c>automatic_replies_*</c> words the page reads.</summary>
internal sealed partial class AutomaticRepliesCatalog
{
    internal required string OfferNotOffered { get; init; }
    internal required string OfferNotConnected { get; init; }
    internal required string OfferNotKnownYet { get; init; }

    internal required string FailureUnreachable { get; init; }
    internal required string FailureSignIn { get; init; }
    internal required string FailureNotPermitted { get; init; }
    internal required string FailureStorageFull { get; init; }
    internal required string FailureNotAccepted { get; init; }
    internal required string FailureFailed { get; init; }
    internal required string ReadAgainFailed { get; init; }

    internal required string AudienceEveryone { get; init; }
    internal required string AudienceContacts { get; init; }
    internal required string AudienceOrganization { get; init; }
    internal required string AudienceOrganizationAndContacts { get; init; }
    internal required string AudienceContactsInOrganization { get; init; }

    internal required string RefusalNoMessage { get; init; }
    internal required string RefusalEndNotAfterStart { get; init; }
    internal required string RefusalNeedsBothEnds { get; init; }
    internal required string RefusalNotHeld { get; init; }

    internal required MomentWords Start { get; init; }
    internal required MomentWords End { get; init; }

    internal required string OutcomeSaved { get; init; }
    internal required string OutcomeTurnedOff { get; init; }
    internal required string OutcomeChangedElsewhere { get; init; }
    internal required string OutcomeMayHaveSaved { get; init; }
    internal required string OutcomeNotSaved { get; init; }
    internal required string OutcomeAccountGone { get; init; }

    internal required string RulesSwitchedOff { get; init; }
    internal required string RulesStillOff { get; init; }
    internal required string RulesUnknown { get; init; }
}

/// <summary>What one end of the window is called: itself, its day and time pickers, and what no
/// day means at that end.</summary>
internal sealed record MomentWords(string Title, string Day, string Time, string None);

/// <summary>The page's words, from <paramref name="say"/>.</summary>
internal sealed class AutomaticRepliesWords(AutomaticRepliesCatalog say)
{
    /// <summary>Between an account and what it offers.</summary>
    private const string Between = " · ";

    /// <summary>What the picker says beside an account that offers no automatic reply; nothing for
    /// one that does.</summary>
    internal string? Offer(AutomaticRepliesOffer offer) => offer switch
    {
        AutomaticRepliesOffer.NotOffered => say.OfferNotOffered,
        AutomaticRepliesOffer.NotConnected => say.OfferNotConnected,
        AutomaticRepliesOffer.NotKnownYet => say.OfferNotKnownYet,
        _ => null,
    };

    /// <summary>An account as the picker lists it: its address, and what it offers where that is
    /// not a reply.</summary>
    internal string Account(AutomaticRepliesAccount account) =>
        Offer(account.Offer) is { } offer ? $"{account.Email}{Between}{offer}" : account.Email;

    internal string Failure(AutomaticRepliesFailure failure) => failure switch
    {
        AutomaticRepliesFailure.Unreachable => say.FailureUnreachable,
        AutomaticRepliesFailure.SignIn => say.FailureSignIn,
        AutomaticRepliesFailure.NotPermitted => say.FailureNotPermitted,
        AutomaticRepliesFailure.StorageFull => say.FailureStorageFull,
        AutomaticRepliesFailure.NotAccepted => say.FailureNotAccepted,
        _ => say.FailureFailed,
    };

    /// <summary>A read that failed once the reply was read: the page keeps it as last read, and
    /// says why.</summary>
    internal string ReadAgainFailed(AutomaticRepliesFailure failure) => $"{say.ReadAgainFailed} {Failure(failure)}";

    internal string Audience(AutomaticReplyAudience audience) => audience switch
    {
        AutomaticReplyAudience.Contacts => say.AudienceContacts,
        AutomaticReplyAudience.Organization => say.AudienceOrganization,
        AutomaticReplyAudience.OrganizationAndContacts => say.AudienceOrganizationAndContacts,
        AutomaticReplyAudience.ContactsInOrganization => say.AudienceContactsInOrganization,
        _ => say.AudienceEveryone,
    };

    internal string Refusal(AutomaticReplyRefusal refusal) => refusal switch
    {
        AutomaticReplyRefusal.EndNotAfterStart => say.RefusalEndNotAfterStart,
        AutomaticReplyRefusal.NeedsBothEnds => say.RefusalNeedsBothEnds,
        AutomaticReplyRefusal.NotHeld => say.RefusalNotHeld,
        _ => say.RefusalNoMessage,
    };

    /// <summary>The names of one end of the window.</summary>
    internal MomentWords Bound(AutomaticReplyBound bound) => bound == AutomaticReplyBound.Start ? say.Start : say.End;

    private string Rules(AutomaticReplyRulesEffect effect) => effect switch
    {
        AutomaticReplyRulesEffect.SwitchedOff => say.RulesSwitchedOff,
        AutomaticReplyRulesEffect.StillOff => say.RulesStillOff,
        _ => say.RulesUnknown,
    };

    /// <summary>What a change came to, a line each: the headline, then what it did to the
    /// account's rules or why it was not written.</summary>
    internal string[] Outcome(AutomaticRepliesOutcome outcome) => outcome.Result switch
    {
        AutomaticReplyResult.Saved saved =>
        [
            outcome.Change == AutomaticRepliesChangeKind.TurnOff ? say.OutcomeTurnedOff : say.OutcomeSaved,
            .. saved.Rules is { } effect ? new[] { Rules(effect) } : [],
        ],
        AutomaticReplyResult.ChangedElsewhere => [say.OutcomeChangedElsewhere],
        AutomaticReplyResult.MayHaveSaved => [say.OutcomeMayHaveSaved],
        AutomaticReplyResult.Refused refused => [say.OutcomeNotSaved, Failure(refused.Failure)],
        _ => [say.OutcomeAccountGone],
    };

    /// <summary>Whether an outcome reports something that did not go as asked, which is drawn as
    /// an error. The rules switched off are said as they are: the reply was written.</summary>
    internal static bool IsFailure(AutomaticRepliesOutcome outcome) => outcome.Result is not AutomaticReplyResult.Saved;
}
