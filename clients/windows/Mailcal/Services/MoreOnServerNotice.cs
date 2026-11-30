// What the list says when the server holds older mail than this device (docs/folder-pane.md,
// rule 36), and what its fetch button does.
//
// WinUI-free AND L10n-free on purpose, the same shape as EmptyMailboxLine: the words are passed
// in, which is what lets Mailcal.Tests link this file and fail on the rule without a Windows host.

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

internal static class MoreOnServerNotice
{
    /// <summary>
    /// Whether the notice closes the list: only under rows, and only once no local rows are left
    /// to page in, or it would read as the end of a list that goes on. With no rows the empty
    /// panel carries it instead.
    /// </summary>
    internal static bool FooterShown(MoreOnServer? more, int rows, ulong total) =>
        more is not null && rows > 0 && (ulong)rows >= total;

    /// <summary>Whether a fetch button is drawn at all.</summary>
    internal static bool OffersFetch(MoreOnServer? more) => more is { CanFetchOlder: true };

    /// <summary>Whether the fetch button takes a click: not while a fetch is already running.</summary>
    internal static bool FetchEnabled(MoreOnServer? more) => OffersFetch(more) && !more!.Fetching;

    /// <summary>Whether the fetch button shows its progress ring.</summary>
    internal static bool FetchBusy(MoreOnServer? more) => OffersFetch(more) && more!.Fetching;

    /// <summary>Whether the empty panel offers the fetch, ahead of the depth setting.</summary>
    internal static bool EmptyOffersFetch(EmptyReason? reason, MoreOnServer? more) =>
        reason is EmptyReason.OutsideSyncDepth && OffersFetch(more);

    /// <summary>
    /// The sentence under the empty panel's headline: the folder's own when a fetch is offered,
    /// the account-wide one otherwise, none where the depth is not the reason.
    /// </summary>
    internal static string EmptyBody(
        EmptyReason? reason, MoreOnServer? more, string windowed, string folder) =>
        reason is not EmptyReason.OutsideSyncDepth ? string.Empty
        : EmptyOffersFetch(reason, more) ? folder
        : windowed;

    /// <summary>The intent the fetch button dispatches: the notice's own account and folder.</summary>
    internal static Intent FetchIntent(MoreOnServer more) =>
        new Intent.FetchOlderMessages(more.Account, more.Folder);
}
