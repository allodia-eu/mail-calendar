// The catalog's words for labels (docs/labels.md) that LabelsWords puts together: Settings → Labels,
// the picker, the chips and the folder pane's label delete. WinUI-free and L10n-free, so
// Mailcal.Tests can link it; LabelsCatalog.App.cs fills it from the catalog in the app.

namespace Allodia.Mailcal.Services;

/// <summary>The catalog's <c>labels_*</c> words LabelsWords reads.</summary>
internal sealed partial class LabelsCatalog
{
    internal required string OfferNotOffered { get; init; }
    internal required string OfferNotConnected { get; init; }
    internal required string OfferNotKnownYet { get; init; }

    internal required string NameBlank { get; init; }
    internal required string NamePadded { get; init; }
    internal required Func<int, string> NameTooLong { get; init; }
    internal required string NameTaken { get; init; }
    internal required string NameCaseOnly { get; init; }
    internal required string NameReserved { get; init; }
    internal required string NameUnusable { get; init; }

    internal required string OutcomeCreated { get; init; }
    internal required string OutcomeRenamed { get; init; }
    internal required string OutcomeRecoloured { get; init; }
    internal required string OutcomeDeleted { get; init; }
    internal required string OutcomeQueued { get; init; }
    internal required string OutcomeMayHaveSaved { get; init; }
    internal required string OutcomeChangedElsewhere { get; init; }
    internal required string OutcomeUnreachable { get; init; }
    internal required string OutcomeSignIn { get; init; }
    internal required string OutcomeNotPermitted { get; init; }
    internal required string OutcomeFailed { get; init; }
    internal required string OutcomeAccountGone { get; init; }

    internal required Func<string, string> DeleteTitle { get; init; }
    internal required string DeleteMessage { get; init; }
    internal required string DeleteSublabelsStay { get; init; }
    internal required string DeleteEventsContacts { get; init; }
    internal required string DeleteDevice { get; init; }

    internal required Func<int, int, string> ColourNumber { get; init; }
    internal required Func<int, string> More { get; init; }
    internal required Func<int, string> MoreDescription { get; init; }
    internal required Func<string, string> SearchAction { get; init; }
}
