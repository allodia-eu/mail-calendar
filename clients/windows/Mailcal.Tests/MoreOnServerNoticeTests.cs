// The notice that older mail waits on the server (docs/folder-pane.md, rule 36).
//
// Three decisions regress quietly: a footer drawn above rows that still page in locally reads as
// the end of the list, a fetch button left live while a fetch runs sends the request twice, and an
// empty panel that offers a fetch under the account-wide sentence says the wrong thing about it.
// The WinUI half cannot be reached from this assembly.
using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class MoreOnServerNoticeTests
{
    private const string Windowed = "Older mail is not on this device.";
    private const string Folder = "Older mail is on the server.";

    private static MoreOnServer More(bool canFetch = true, bool fetching = false) =>
        new("acct-1", "inbox", 3, canFetch, fetching);

    [Fact]
    public void TheFooterEndsTheListOnlyWhenNoLocalRowsAreLeftToPageIn()
    {
        Assert.True(MoreOnServerNotice.FooterShown(More(), 40, 40));
        Assert.True(MoreOnServerNotice.FooterShown(More(), 41, 40));
        Assert.False(MoreOnServerNotice.FooterShown(More(), 20, 40));
    }

    [Fact]
    public void TheFooterNeedsRowsAndANotice()
    {
        // With no rows the empty panel carries the notice instead.
        Assert.False(MoreOnServerNotice.FooterShown(More(), 0, 0));
        Assert.False(MoreOnServerNotice.FooterShown(null, 40, 40));
    }

    [Fact]
    public void FetchingIsOfferedOnlyWhereTheCoreAllowsIt()
    {
        Assert.True(MoreOnServerNotice.OffersFetch(More(canFetch: true)));
        Assert.False(MoreOnServerNotice.OffersFetch(More(canFetch: false)));
        Assert.False(MoreOnServerNotice.OffersFetch(null));
    }

    [Fact]
    public void ARunningFetchDisablesTheButtonAndShowsProgress()
    {
        Assert.True(MoreOnServerNotice.FetchEnabled(More()));
        Assert.False(MoreOnServerNotice.FetchBusy(More()));

        Assert.False(MoreOnServerNotice.FetchEnabled(More(fetching: true)));
        Assert.True(MoreOnServerNotice.FetchBusy(More(fetching: true)));
    }

    [Fact]
    public void NoButtonMeansNoProgressEither()
    {
        Assert.False(MoreOnServerNotice.FetchEnabled(More(canFetch: false, fetching: true)));
        Assert.False(MoreOnServerNotice.FetchBusy(More(canFetch: false, fetching: true)));
        Assert.False(MoreOnServerNotice.FetchBusy(null));
    }

    [Fact]
    public void TheEmptyPanelOffersFetchOnlyOutsideTheSyncDepth()
    {
        var outside = new EmptyReason.OutsideSyncDepth(3);
        Assert.True(MoreOnServerNotice.EmptyOffersFetch(outside, More()));
        Assert.False(MoreOnServerNotice.EmptyOffersFetch(outside, More(canFetch: false)));
        Assert.False(MoreOnServerNotice.EmptyOffersFetch(outside, null));
        Assert.False(MoreOnServerNotice.EmptyOffersFetch(new EmptyReason.NoMail(), More()));
        Assert.False(MoreOnServerNotice.EmptyOffersFetch(null, More()));
    }

    [Fact]
    public void TheEmptyBodyIsTheFolderSentenceExactlyWhenFetchIsOffered()
    {
        var outside = new EmptyReason.OutsideSyncDepth(3);
        Assert.Equal(Folder, MoreOnServerNotice.EmptyBody(outside, More(), Windowed, Folder));
        Assert.Equal(Windowed, MoreOnServerNotice.EmptyBody(outside, More(canFetch: false), Windowed, Folder));
        Assert.Equal(Windowed, MoreOnServerNotice.EmptyBody(outside, null, Windowed, Folder));
        Assert.Equal(string.Empty, MoreOnServerNotice.EmptyBody(new EmptyReason.NoMail(), More(), Windowed, Folder));
        Assert.Equal(string.Empty, MoreOnServerNotice.EmptyBody(null, More(), Windowed, Folder));
    }

    [Fact]
    public void TheFetchNamesTheNoticesOwnAccountAndFolder()
    {
        var intent = Assert.IsType<Intent.FetchOlderMessages>(MoreOnServerNotice.FetchIntent(More()));
        Assert.Equal("acct-1", intent.Account);
        Assert.Equal("inbox", intent.Key);
    }
}
