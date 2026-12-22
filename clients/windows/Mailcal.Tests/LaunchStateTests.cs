// What the window shows while the core's constructor runs (docs/boot-sequence.md, "Hosting the
// constructor: the launch view"). The delay is reported to the state rather than slept through.

using Allodia.Mailcal.Services;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class LaunchStateTests
{
    // Inside the delay the window is a blank page: opening, with nothing said.
    [Fact]
    public void BeforeTheDelayNothingShows()
    {
        var launch = new LaunchState();
        launch.Begin();

        Assert.True(launch.Opening);
        Assert.False(launch.ShowsStatus);
    }

    [Fact]
    public void AfterTheDelayTheStatusShows()
    {
        var launch = new LaunchState();
        launch.Begin();

        launch.DelayElapsed();

        Assert.True(launch.Opening);
        Assert.True(launch.ShowsStatus);
    }

    // The normal open: the constructor returns inside the delay, and a delay that runs out after
    // that (its continuation was already queued) does not bring the status up over the app.
    [Fact]
    public void AConstructorReturningInsideTheDelayNeverShowsTheStatus()
    {
        var launch = new LaunchState();
        launch.Begin();

        launch.Opened();
        Assert.False(launch.Opening);
        Assert.False(launch.ShowsStatus);

        launch.DelayElapsed();
        Assert.False(launch.ShowsStatus);
    }

    [Fact]
    public void AConstructorReturningAfterTheDelayTakesTheStatusDown()
    {
        var launch = new LaunchState();
        launch.Begin();
        launch.DelayElapsed();

        launch.Opened();

        Assert.False(launch.Opening);
        Assert.False(launch.ShowsStatus);
    }

    // Nothing else may have the window: account setup in place of the reason would read as every
    // account having gone.
    [Fact]
    public void AFailedLaunchKeepsTheWindowAndSaysWhy()
    {
        var launch = new LaunchState();
        launch.Begin();
        launch.DelayElapsed();

        launch.Failed("the accounts could not be read");

        Assert.True(launch.HoldsWindow);
        Assert.False(launch.ShowsStatus);
        Assert.Equal("the accounts could not be read", launch.Failure);
    }

    [Fact]
    public void ARetryTakesTheReasonDownAndGivesTheWindowUpOnceItOpens()
    {
        var launch = new LaunchState();
        launch.Begin();
        launch.Failed("the accounts could not be read");

        launch.Begin();
        Assert.Null(launch.Failure);
        Assert.True(launch.HoldsWindow);

        launch.Opened();
        Assert.False(launch.HoldsWindow);
    }

    [Fact]
    public void ASecondRetryWhileOneIsRunningStartsNothing()
    {
        var launch = new LaunchState();
        Assert.True(launch.Begin());
        Assert.False(launch.Begin());

        launch.Failed("the accounts could not be read");
        Assert.True(launch.Begin());
        Assert.False(launch.Begin());
    }

    // A first failure may pass, and then there is nothing to advise.
    [Fact]
    public void TheWayOutShowsOnlyOnceARetryHasFailedToo()
    {
        var launch = new LaunchState();
        launch.Begin();
        launch.Failed("the accounts could not be read", isUnreadable: true);
        Assert.False(launch.ShowsWayOut);

        launch.Begin();
        Assert.False(launch.ShowsWayOut);
        launch.Failed("the accounts could not be read", isUnreadable: true);
        Assert.True(launch.ShowsWayOut);

        launch.Begin();
        launch.Opened();
        Assert.False(launch.RetryFailed);
    }

    // It would have a person delete accounts that nothing is wrong with.
    [Fact]
    public void AnotherReasonHasNoWayOut()
    {
        var launch = new LaunchState();
        launch.Begin();
        launch.Failed("the core did not open");
        launch.Begin();
        launch.Failed("a newer version stored the accounts");
        Assert.False(launch.ShowsWayOut);

        launch.Begin();
        launch.Failed("the accounts could not be read", isUnreadable: true);
        Assert.True(launch.ShowsWayOut);
    }
}
