// The catalog's words for LabelsWords, in the language the app is shown in.

using System.Globalization;

namespace Allodia.Mailcal.Services;

internal sealed partial class LabelsCatalog
{
    /// <summary>The catalog's words, read once per drawing.</summary>
    internal static LabelsCatalog App() => new()
    {
        OfferNotOffered = L10n.LabelsOfferNotOffered(),
        OfferNotConnected = L10n.LabelsOfferNotConnected(),
        OfferNotKnownYet = L10n.LabelsOfferNotKnownYet(),
        NameBlank = L10n.LabelsNameBlank(),
        NamePadded = L10n.LabelsNamePadded(),
        NameTooLong = max => L10n.LabelsNameTooLong(max.ToString(CultureInfo.InvariantCulture)),
        NameTaken = L10n.LabelsNameTaken(),
        NameCaseOnly = L10n.LabelsNameCaseOnly(),
        NameReserved = L10n.LabelsNameReserved(),
        NameUnusable = L10n.LabelsNameUnusable(),
        OutcomeCreated = L10n.LabelsOutcomeCreated(),
        OutcomeRenamed = L10n.LabelsOutcomeRenamed(),
        OutcomeRecoloured = L10n.LabelsOutcomeRecoloured(),
        OutcomeDeleted = L10n.LabelsOutcomeDeleted(),
        OutcomeQueued = L10n.LabelsOutcomeQueued(),
        OutcomeMayHaveSaved = L10n.LabelsOutcomeMayHaveSaved(),
        OutcomeChangedElsewhere = L10n.LabelsOutcomeChangedElsewhere(),
        OutcomeUnreachable = L10n.LabelsOutcomeUnreachable(),
        OutcomeSignIn = L10n.LabelsOutcomeSignIn(),
        OutcomeNotPermitted = L10n.LabelsOutcomeNotPermitted(),
        OutcomeFailed = L10n.LabelsOutcomeFailed(),
        OutcomeAccountGone = L10n.LabelsOutcomeAccountGone(),
        DeleteTitle = L10n.LabelsDeleteTitle,
        DeleteMessage = L10n.LabelsDeleteMessage(),
        DeleteSublabelsStay = L10n.LabelsDeleteSublabelsStay(),
        DeleteEventsContacts = L10n.LabelsDeleteEventsContacts(),
        DeleteDevice = L10n.LabelsDeleteDevice(),
        ColourNumber = (number, count) => L10n.LabelsColourNumber(number.ToString(CultureInfo.InvariantCulture), count),
        More = L10n.LabelsMore,
        MoreDescription = L10n.LabelsMoreDescription,
        SearchAction = L10n.LabelsSearchAction,
    };
}
