// When a WebView2 in a kept window may be closed: only once nothing it started is in flight
// (Services/WebViewWork.cs, Services/WebViewRelease.cs, docs/client-traps.md).
using Allodia.Mailcal.Services;
using Xunit;

namespace Allodia.Mailcal.Tests;

public sealed class WebViewWorkTests
{
    [Fact]
    public void NothingClosesUntilACloseIsAskedFor()
    {
        var work = new WebViewWork();
        Assert.False(work.MayClose);
        work.Want();
        Assert.True(work.MayClose);
    }

    [Fact]
    public void ACloseWaitsForAScriptCallToAnswer()
    {
        // The composer's editor is seeded by a chain of script calls after its page has loaded; a
        // close in the middle of it must wait for the call in flight.
        var work = new WebViewWork();
        work.CallStarted();
        work.Want();
        Assert.False(work.MayClose);
        work.CallEnded();
        Assert.True(work.MayClose);
    }

    [Fact]
    public void ANavigationCountsFromTheAskNotFromItsStart()
    {
        var work = new WebViewWork();
        work.Asked();
        work.Want();
        Assert.False(work.MayClose);
        work.Started();
        Assert.False(work.MayClose);
        work.Completed();
        Assert.True(work.MayClose);
    }

    [Fact]
    public void ANavigationRefusedBeforeItStartedHoldsNothing()
    {
        var work = new WebViewWork();
        work.Asked();
        work.Refused();
        work.Want();
        Assert.True(work.MayClose);
    }

    [Fact]
    public void ANavigationThePageStartedItselfIsWaitedForToo()
    {
        // A link the editor cancels still starts and completes.
        var work = new WebViewWork();
        work.Want();
        work.Started();
        Assert.False(work.MayClose);
        work.Completed();
        Assert.True(work.MayClose);
    }

    [Fact]
    public void EveryCallAndLoadMustFinish()
    {
        var work = new WebViewWork();
        work.CallStarted();
        work.CallStarted();
        work.Asked();
        work.Want();
        work.CallEnded();
        Assert.False(work.MayClose);
        work.Started();
        work.Completed();
        Assert.False(work.MayClose);
        work.CallEnded();
        Assert.True(work.MayClose);
    }

    [Fact]
    public void TheCloseRunsOnce()
    {
        var work = new WebViewWork();
        work.Want();
        Assert.True(work.Close());
        Assert.False(work.MayClose);
        Assert.False(work.Close());
    }
}
