// A launch whose stored accounts cannot be listed (docs/boot-sequence.md, "Hosting the constructor",
// rule 4): it says so and offers Retry, and never shows the welcome question or the add-an-account
// screen, which would read as every account having gone. The refusal is staged where the list is asked
// for (MAILCAL_FAKE_KEYSTORE); everything after it is real. On the first-run store, which holds no
// account of anyone's.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Trait("Dataset", "first-run")]
public sealed class LaunchFailureTests
{
    private static readonly Filter Reason = Filter.ById("LaunchFailureText") with { OnScreen = true };
    private static readonly Filter Retry = Filter.ById("LaunchRetryButton", "Button") with { OnScreen = true };
    private static readonly Filter Welcome = Filter.ById("WelcomeGetStarted", "Button") with { OnScreen = true };
    private static readonly Filter Setup = Filter.ById("DetectEmail", "Edit") with { OnScreen = true };

    /// <summary>A launch of its own per case, since the launch is what is under test.</summary>
    private sealed class FailingApp(string keystore) : UiApp
    {
        private protected override App Launch() =>
            App.LaunchOnFirstRunUnready(new Dictionary<string, string> { ["MAILCAL_FAKE_KEYSTORE"] = keystore });
    }

    private static void AssertSaid(App app, string when)
    {
        var said = app.Agent.Wait(Reason, TimeSpan.FromSeconds(20));
        Assert.True(said is not null, $"{when}, the window does not say that the accounts could not be read");
        Assert.Equal(Catalog.English("status_accounts_unreadable"), said!.Name);
        Assert.True(app.Agent.Find(Welcome) is null, $"{when}, the welcome question came up");
        Assert.True(app.Agent.Find(Setup) is null, $"{when}, the add-an-account screen came up");
    }

    private static void PressRetry(App app) =>
        app.Agent.Invoke(app.Agent.Find(Retry) ?? throw new InvalidOperationException("the failed launch offers no Retry"));

    [OfflineFact]
    public void AStoreThatCannotBeListedIsNotAFirstRun()
    {
        using var failing = new FailingApp("unlisted");
        failing.Case(nameof(AStoreThatCannotBeListedIsNotAFirstRun), app =>
        {
            AssertSaid(app, "at launch");
            PressRetry(app);
            app.Agent.Settle();
            AssertSaid(app, "after a Retry that failed too");
        }, reset: false);
    }

    [OfflineFact]
    public void RetryOpensTheAppOnceTheStoreAnswers()
    {
        using var failing = new FailingApp("unlisted-once");
        failing.Case(nameof(RetryOpensTheAppOnceTheStoreAnswers), app =>
        {
            AssertSaid(app, "at launch");
            PressRetry(app);
            Assert.True(app.Agent.Wait(Welcome, TimeSpan.FromSeconds(30)) is not null,
                "Retry read the store, which holds nothing, and the app did not open as a first run does");
            Assert.True(app.Agent.Find(Reason) is null, "the reason is still on screen over the app that opened");
        }, reset: false);
    }
}
