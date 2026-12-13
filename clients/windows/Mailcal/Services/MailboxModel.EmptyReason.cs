// Why the list has no rows, for the panel the view draws over it.
//
// Its own partial rather than a few more lines in MailboxModel.cs, which is close to the 500-line
// limit. The mapping from the core's enum to words is EmptyMailboxLine, pure, and therefore gated
// by Mailcal.Tests; this half is only the property change notification the view binds to.

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    private EmptyReason? _emptyReason;

    /// <summary>Why the mail list has no rows, or <c>null</c> whenever it has some. A search says
    /// how far it looked through <see cref="SearchHorizon"/> instead, so the two are never both
    /// up.</summary>
    internal EmptyReason? EmptyReason
    {
        get => _emptyReason;
        private set
        {
            if (Set(ref _emptyReason, value))
            {
                Raise(nameof(HasEmptyReason));
                Raise(nameof(EmptyMailboxText));
                Raise(nameof(EmptyMailboxOffersSyncDepth));
                Raise(nameof(EmptyMailboxOffersFetch));
                Raise(nameof(EmptyMailboxBody));
                Raise(nameof(EmptyMailboxOffersClearFilter));
                Raise(nameof(EmptyMailboxFilterGlyph));
            }
        }
    }

    /// <summary>Whether to draw the panel at all, false for every list that has rows.</summary>
    public bool HasEmptyReason => _emptyReason is not null;

    /// <summary>The panel's headline (empty when there is nothing to state).</summary>
    public string EmptyMailboxText => EmptyMailboxLine.For(
        _emptyReason,
        L10n.MailboxEmptyNoMail(),
        L10n.MailboxEmptyWindowed,
        ListEmptyFiltered);

    /// <summary>The sentence under the headline; only the depth-bounded case has one.</summary>
    public string EmptyMailboxBody => MoreOnServerNotice.EmptyBody(
        _emptyReason,
        _moreOnServer,
        L10n.MailboxEmptyWindowedBody(),
        L10n.MailboxEmptyWindowedFolderBody());

    /// <summary>Whether the panel offers the depth setting: only where widening would find
    /// something.</summary>
    public bool EmptyMailboxOffersSyncDepth => EmptyMailboxLine.OffersSyncDepth(_emptyReason);

    /// <summary>Whether the panel offers to clear the filter that emptied the list
    /// (docs/list-view.md, rule 10).</summary>
    public bool EmptyMailboxOffersClearFilter => EmptyMailboxLine.OffersClearFilter(_emptyReason);

    /// <summary>The glyph over the panel of a list its filter emptied (empty otherwise).</summary>
    public string EmptyMailboxFilterGlyph =>
        EmptyMailboxLine.FilteredBy(_emptyReason) is { } filter
            ? ListViewChoices.Glyph(filter)
            : string.Empty;
}
