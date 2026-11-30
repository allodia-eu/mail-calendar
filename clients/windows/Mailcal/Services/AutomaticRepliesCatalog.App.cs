// The catalog's words for AutomaticRepliesWords, in the language the app is shown in.

namespace Allodia.Mailcal.Services;

internal sealed partial class AutomaticRepliesCatalog
{
    /// <summary>The catalog's words, read once per drawing.</summary>
    internal static AutomaticRepliesCatalog App() => new()
    {
        OfferNotOffered = L10n.AutomaticRepliesOfferNotOffered(),
        OfferNotConnected = L10n.AutomaticRepliesOfferNotConnected(),
        OfferNotKnownYet = L10n.AutomaticRepliesOfferNotKnownYet(),
        FailureUnreachable = L10n.AutomaticRepliesFailureUnreachable(),
        FailureSignIn = L10n.AutomaticRepliesFailureSignIn(),
        FailureNotPermitted = L10n.AutomaticRepliesFailureNotPermitted(),
        FailureStorageFull = L10n.AutomaticRepliesFailureStorageFull(),
        FailureNotAccepted = L10n.AutomaticRepliesFailureNotAccepted(),
        FailureFailed = L10n.AutomaticRepliesFailureFailed(),
        ReadAgainFailed = L10n.AutomaticRepliesReadAgainFailed(),
        AudienceEveryone = L10n.AutomaticRepliesAudienceEveryone(),
        AudienceContacts = L10n.AutomaticRepliesAudienceContacts(),
        AudienceOrganization = L10n.AutomaticRepliesAudienceOrganization(),
        AudienceOrganizationAndContacts = L10n.AutomaticRepliesAudienceOrganizationAndContacts(),
        AudienceContactsInOrganization = L10n.AutomaticRepliesAudienceContactsInOrganization(),
        RefusalNoMessage = L10n.AutomaticRepliesRefusalNoMessage(),
        RefusalEndNotAfterStart = L10n.AutomaticRepliesRefusalEndNotAfterStart(),
        RefusalNeedsBothEnds = L10n.AutomaticRepliesRefusalNeedsBothEnds(),
        RefusalNotHeld = L10n.AutomaticRepliesRefusalNotHeld(),
        Start = new MomentWords(
            L10n.AutomaticRepliesStart(), L10n.AutomaticRepliesStartDate(), L10n.AutomaticRepliesStartTime(),
            L10n.AutomaticRepliesNoStart()),
        End = new MomentWords(
            L10n.AutomaticRepliesEnd(), L10n.AutomaticRepliesEndDate(), L10n.AutomaticRepliesEndTime(),
            L10n.AutomaticRepliesNoEnd()),
        OutcomeSaved = L10n.AutomaticRepliesOutcomeSaved(),
        OutcomeTurnedOff = L10n.AutomaticRepliesOutcomeTurnedOff(),
        OutcomeChangedElsewhere = L10n.AutomaticRepliesOutcomeChangedElsewhere(),
        OutcomeMayHaveSaved = L10n.AutomaticRepliesOutcomeMayHaveSaved(),
        OutcomeNotSaved = L10n.AutomaticRepliesOutcomeNotSaved(),
        OutcomeAccountGone = L10n.AutomaticRepliesOutcomeAccountGone(),
        RulesSwitchedOff = L10n.AutomaticRepliesRulesSwitchedOff(),
        RulesStillOff = L10n.AutomaticRepliesRulesStillOff(),
        RulesUnknown = L10n.AutomaticRepliesRulesUnknown(),
    };
}
