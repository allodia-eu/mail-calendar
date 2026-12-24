// The catalog's words for Settings → Rules (docs/mail-rules.md) that RulesWords puts together:
// every kind, reason, part and outcome, and the sentences they go into. WinUI-free and L10n-free, so
// Mailcal.Tests can link it; RulesCatalog.App.cs fills it from the catalog in the app.

using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;

namespace Allodia.Mailcal.Services;

/// <summary>The catalog's <c>rules_*</c> words RulesWords reads, and the folder roles' names.</summary>
internal sealed partial class RulesCatalog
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

    internal required string ConditionFrom { get; init; }
    internal required string ConditionTo { get; init; }
    internal required string ConditionCc { get; init; }
    internal required string ConditionToOrCc { get; init; }
    internal required string ConditionSubject { get; init; }
    internal required string ConditionBody { get; init; }
    internal required string ConditionHeader { get; init; }
    internal required string ConditionSentToMe { get; init; }
    internal required string ConditionHasAttachment { get; init; }
    internal required string ConditionLargerThan { get; init; }
    internal required string ConditionSmallerThan { get; init; }
    internal required string ConditionImportanceHigh { get; init; }
    internal required string ConditionImportanceLow { get; init; }

    internal required string OperatorContains { get; init; }
    internal required string OperatorIs { get; init; }
    internal required string OperatorWords { get; init; }

    internal required string ActionMoveToFolder { get; init; }
    internal required string ActionCopyToFolder { get; init; }
    internal required string ActionMoveToTrash { get; init; }
    internal required string ActionMarkRead { get; init; }
    internal required string ActionFlag { get; init; }
    internal required string ActionApplyLabel { get; init; }
    internal required string ActionMarkImportanceHigh { get; init; }
    internal required string ActionMarkImportanceLow { get; init; }
    internal required string ActionForward { get; init; }
    internal required string ActionRedirect { get; init; }
    internal required string ActionDelete { get; init; }

    internal required string RefusalEmpty { get; init; }
    internal required string RefusalLineBreak { get; init; }
    internal required string RefusalNotAnAddress { get; init; }
    internal required string RefusalNotANumber { get; init; }
    internal required string RefusalNotAHeaderName { get; init; }

    internal required string LossNotExpressible { get; init; }
    internal required string LossApproximated { get; init; }
    internal required string LossMissingFolder { get; init; }
    internal required string LossForwardNotAllowed { get; init; }
    internal required string LossLimitExceeded { get; init; }
    internal required string LossLabelBesideArchive { get; init; }
    internal required string LossInError { get; init; }
    internal required string LossOtherServer { get; init; }
    internal required string LossNotWritten { get; init; }
    internal required string LossLeftBeside { get; init; }
    internal required Func<string, string, string> LossLine { get; init; }

    internal required string PartRule { get; init; }
    internal required string PartMode { get; init; }
    internal required Func<string, string> PartCondition { get; init; }
    internal required Func<string, string> PartException { get; init; }
    internal required Func<string, string> PartAction { get; init; }
    internal required string PartStop { get; init; }
    internal required string PartEnabled { get; init; }
    internal required string PartName { get; init; }
    internal required string PartOrder { get; init; }

    internal required string KeptReduced { get; init; }
    internal required string KeptDisabled { get; init; }
    internal required string KeptNotKept { get; init; }
    internal required Func<string, string> ReceiptRule { get; init; }
    internal required Func<string, string, string> ReceiptLine { get; init; }

    internal required string OutcomeSaved { get; init; }
    internal required string OutcomeSavedWithLosses { get; init; }
    internal required string OutcomeChangedElsewhere { get; init; }
    internal required string ElsewhereChanged { get; init; }
    internal required string OutcomeEditedGone { get; init; }
    internal required string OutcomeMayHaveSaved { get; init; }
    internal required string OutcomeNotSaved { get; init; }
    internal required string OutcomeAccountGone { get; init; }

    internal required string SummaryEveryMessage { get; init; }
    internal required string SummaryOr { get; init; }
    internal required string SummaryUnknownCondition { get; init; }
    internal required string SummaryUnknownAction { get; init; }
    internal required string SummaryUnknownFolder { get; init; }
    internal required Func<int, string> SizeKb { get; init; }
    internal required Func<int, string> SizeMb { get; init; }
    internal required string Kilobytes { get; init; }
    internal required string Megabytes { get; init; }
    internal required Func<string, string> SummaryWhen { get; init; }
    internal required Func<string, string> SummaryWhenAll { get; init; }
    internal required Func<string, string> SummaryWhenAny { get; init; }
    internal required Func<string, string> SummaryExcept { get; init; }
    internal required Func<string, string> SummaryThen { get; init; }
    internal required Func<string, string> SummaryThenStop { get; init; }

    internal required string Unnamed { get; init; }
    internal required Func<string, string, string> TitleUnnamed { get; init; }
    internal required string DeleteTitle { get; init; }
    internal required Func<string, string> DeleteTitleNamed { get; init; }
    internal required string ChooseFolder { get; init; }

    /// <summary>A role's own folder name, as the folder pane says it; <c>null</c> for one it
    /// has no word for (<see cref="FolderRole.Other"/>).</summary>
    internal required Func<FolderRole, string?> Role { get; init; }
}
