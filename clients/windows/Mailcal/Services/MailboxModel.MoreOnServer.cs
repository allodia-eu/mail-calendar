// The notice that older mail waits on the server, for the footer under the rows and the empty
// panel (docs/folder-pane.md, rule 36).
//
// Its own partial because MailboxModel.Projection.cs is at the line limit. The rules are
// MoreOnServerNotice, pure, and therefore gated by Mailcal.Tests; this half is only the property
// change notification the view binds to and the dispatch the button makes.

using System.Linq;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    private MoreOnServer? _moreOnServer;
    private bool _moreOnServerFooterVisible;

    // Why the snapshot's list is empty, and whether the notice closes that list.
    private EmptyReason? _snapshotEmptyReason;
    private bool _snapshotFooter;

    /// <summary>Takes the list notices off a snapshot: its filter and sort, why the list is empty,
    /// and what the server still holds for this folder.</summary>
    private void ApplyListNotices(MailboxListSnapshot snapshot)
    {
        ApplyListView(snapshot);
        _snapshotEmptyReason = snapshot.EmptyReason;
        _snapshotFooter = MoreOnServerNotice.FooterShown(
            snapshot.MoreOnServer, snapshot.Rows.Count(), snapshot.Total);
        if (Set(ref _moreOnServer, snapshot.MoreOnServer))
        {
            Raise(nameof(FetchOlderOffered));
            Raise(nameof(FetchOlderEnabled));
            Raise(nameof(FetchOlderBusy));
            Raise(nameof(EmptyMailboxOffersFetch));
            Raise(nameof(EmptyMailboxBody));
        }
        DrawListEnd();
    }

    /// <summary>
    /// Sets what stands under the rows and in place of them. A fed list has its rows,
    /// whether more follow and why it is empty from the feed, and the snapshot's notice can arrive
    /// before or after them (docs/list-feed.md).
    /// </summary>
    private void DrawListEnd()
    {
        EmptyReason = _fed is { Draws: true } list ? list.Empty : _snapshotEmptyReason;
        var footer = _fed is { Draws: true } fed
            ? !fed.More && MoreOnServerNotice.FooterShown(_moreOnServer, fed.Count, 0)
            : _snapshotFooter;
        if (Set(ref _moreOnServerFooterVisible, footer))
        {
            Raise(nameof(MoreOnServerFooterVisible));
        }
    }

    /// <summary>Whether the footer closes the list.</summary>
    public bool MoreOnServerFooterVisible => _moreOnServerFooterVisible;

    /// <summary>Whether a fetch button is drawn.</summary>
    public bool FetchOlderOffered => MoreOnServerNotice.OffersFetch(_moreOnServer);

    /// <summary>Whether the fetch button takes a click.</summary>
    public bool FetchOlderEnabled => MoreOnServerNotice.FetchEnabled(_moreOnServer);

    /// <summary>Whether the fetch button shows its progress ring.</summary>
    public bool FetchOlderBusy => MoreOnServerNotice.FetchBusy(_moreOnServer);

    /// <summary>Whether the empty panel leads with the fetch button.</summary>
    public bool EmptyMailboxOffersFetch =>
        MoreOnServerNotice.EmptyOffersFetch(_emptyReason, _moreOnServer);

    /// <summary>Fetches one step of older mail for the folder the notice names.</summary>
    internal void FetchOlderMessages()
    {
        if (_moreOnServer is { } more && MoreOnServerNotice.FetchEnabled(more))
        {
            _app?.Dispatch(MoreOnServerNotice.FetchIntent(more));
        }
    }
}
