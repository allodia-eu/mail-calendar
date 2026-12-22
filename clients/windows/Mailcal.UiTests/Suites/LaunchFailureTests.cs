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

    private const ushort Comma = 0xBC;

    /// <summary>A launch of its own per case, since the launch is what is under test.</summary>
    private sealed class FailingApp(string? keystore, Action<string>? stage = null) : UiApp
    {
        private protected override App Launch() => App.LaunchOnFirstRunUnready(
            keystore is null ? null : new Dictionary<string, string> { ["MAILCAL_FAKE_KEYSTORE"] = keystore }, stage);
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

    // From a control that has the focus, as a person's keys arrive.
    private static void PressSettingsShortcut(App app, Filter from)
    {
        var control = app.Agent.Find(from) ?? throw new InvalidOperationException("the control to press from is gone");
        app.Agent.Focus(control);
        Input.BringToFront(control.Window);
        Input.Chord(Comma, Input.Control);
    }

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

    /// <summary>An account that is stored and cannot be read is not a first run either, and an empty
    /// mailbox would say as little.</summary>
    [OfflineFact]
    public void AnOnlyAccountThatCannotBeReadIsNotAnEmptyMailbox()
    {
        using var failing = new FailingApp(null, space => StoredAccounts.PlantUnreadable(space, "carol@test.local@localhost"));
        failing.Case(nameof(AnOnlyAccountThatCannotBeReadIsNotAnEmptyMailbox), app => AssertSaid(app, "at launch"), reset: false);
    }

    /// <summary>The own endpoint's key is kept in the same store and is no mail account, so a first run
    /// it is.</summary>
    [OfflineFact]
    public void AnEntryThatIsNoMailAccountAndCannotBeReadIsAFirstRun()
    {
        using var opening = new FailingApp(null, space => StoredAccounts.PlantUnreadable(space, "ai-endpoint"));
        opening.Case(nameof(AnEntryThatIsNoMailAccountAndCannotBeReadIsAFirstRun), app =>
        {
            var welcome = app.Agent.Wait(Welcome, TimeSpan.FromSeconds(30));
            Assert.True(welcome is not null, "the welcome question did not come up");
            Assert.True(app.Agent.Find(Reason) is null, "the launch says the accounts could not be read");
            app.Agent.Invoke(welcome!);
            Assert.True(app.Agent.Wait(Setup, TimeSpan.FromSeconds(30)) is not null, "no account setup behind the welcome question");
        }, reset: false);
    }

    /// <summary>Settings has an Add account of its own. Its shortcut works again once the app is open,
    /// which is what says the chord reached the window.</summary>
    [OfflineFact]
    public void SettingsDoesNotOpenOverAFailedLaunch()
    {
        using var failing = new FailingApp("unlisted-once");
        failing.Case(nameof(SettingsDoesNotOpenOverAFailedLaunch), app =>
        {
            AssertSaid(app, "at launch");
            PressSettingsShortcut(app, Retry);
            app.Agent.Settle();
            Assert.True(app.SettingsWindow() is null, "Ctrl+, opened Settings over a launch that failed");

            PressRetry(app);
            Assert.True(app.Agent.Wait(Welcome, TimeSpan.FromSeconds(30)) is not null, "Retry did not open the app");
            PressSettingsShortcut(app, Welcome);
            Assert.True(App.Eventually(() => app.SettingsWindow() is not null, TimeSpan.FromSeconds(10)),
                "Ctrl+, opens no Settings in the app that opened, so its silence above proves nothing");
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
