// A renewed sign-in that is not stored yet as the window closes (docs/credential-record.md, section
// 4): it is waited for, or offered to Credential Manager once more, before the process ends. The
// order and the log line are Mailcal.Tests' (ClosingSavesTests); that the ways out of the app reach
// them is this suite's. On the first-run store, with an account whose server is this machine.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Trait("Dataset", "first-run")]
public sealed class ClosingSignInTests
{
    private const string Email = "carol@test.local";
    private const string NotSaved = "a renewed sign-in could not be saved";
    private static readonly TimeSpan Soon = TimeSpan.FromSeconds(20);

    /// <summary>A launch of its own per case, with an account that renews its sign-in as it opens.</summary>
    private sealed class RenewingApp(RenewingServer server, string? keystore) : UiApp
    {
        internal string Space { get; private set; } = string.Empty;

        private protected override App Launch() => App.LaunchOnFirstRunUnready(
            keystore is null ? null : new Dictionary<string, string> { ["MAILCAL_FAKE_KEYSTORE"] = keystore },
            space =>
            {
                Space = space;
                StoredAccounts.Plant(space, server.AccountId(Email), server.Config(Email));
            });
    }

    private static bool IsStored(string space, RenewingServer server, int nth) =>
        StoredAccounts.Config(space, server.AccountId(Email))?.Contains(RenewingServer.Token(nth), StringComparison.Ordinal) == true;

    private static void WaitBeingStored(RenewingApp renewing, RenewingServer server)
    {
        Assert.True(App.Eventually(() => server.Renewed > 0, Soon), "the account never renewed its sign-in");
        // The write takes a second and a half, and starts as soon as the core has read the answer.
        Thread.Sleep(300);
        Assert.True(IsStored(renewing.Space, server, 0), "the renewed sign-in is stored already, so this case proves nothing");
    }

    private static void WaitRefused(DateTimeOffset launched) =>
        Assert.True(App.Eventually(() => AppLog.Session(launched).Contains("refused for the UI suite", StringComparison.Ordinal), Soon),
            "the renewed sign-in was never refused");

    [OfflineFact]
    public void ASignInStillBeingStoredIsWaitedFor()
    {
        var launched = DateTimeOffset.Now;
        using var server = new RenewingServer();
        using var renewing = new RenewingApp(server, "slow");
        renewing.Case(nameof(ASignInStillBeingStoredIsWaitedFor), app =>
        {
            WaitBeingStored(renewing, server);
            Assert.True(app.CloseMailbox(TimeSpan.FromSeconds(10)), "the app did not end");
            Assert.True(IsStored(renewing.Space, server, server.Renewed), "the app ended without the sign-in it was storing");
            Assert.DoesNotContain(NotSaved, AppLog.Session(launched), StringComparison.Ordinal);
        }, reset: false);
    }

    /// <summary>Signing out of Windows closes no window: the process is ended once it has answered.</summary>
    [OfflineFact]
    public void TheEndOfTheWindowsSessionWaitsForItToo()
    {
        using var server = new RenewingServer();
        using var renewing = new RenewingApp(server, "slow");
        renewing.Case(nameof(TheEndOfTheWindowsSessionWaitsForItToo), app =>
        {
            WaitBeingStored(renewing, server);
            Desktop.EndSession(app.Mailbox.Hwnd);
            Assert.True(IsStored(renewing.Space, server, server.Renewed), "the app let the session end without the sign-in it was storing");
        }, reset: false);
    }

    /// <summary>Nor does the relaunch after a change of language close one.</summary>
    [OfflineFact]
    public void ARelaunchFromSettingsOffersItOnceMore()
    {
        var launched = DateTimeOffset.Now;
        using var server = new RenewingServer();
        using var renewing = new RenewingApp(server, "refuses");
        renewing.Case(nameof(ARelaunchFromSettingsOffersItOnceMore), app =>
        {
            WaitRefused(launched);
            var welcome = app.Agent.Wait(Filter.ById("WelcomeGetStarted", "Button") with { OnScreen = true }, Soon);
            app.Agent.Invoke(welcome ?? throw new InvalidOperationException("the emptied store asked no welcome question"));
            app.Agent.Settle();
            var view = new SetupFlow(app).OpenCategory("general");
            var languages = new Filter { Type = "ComboBox", Name = Catalog.English("settings_language_heading"), Under = view };
            app.Agent.Expand(app.Agent.Find(languages) ?? throw new InvalidOperationException("Settings, General offers no language"));
            app.Agent.Select(app.Agent.Wait(new Filter { Type = "ListItem", Name = "Deutsch" }, Soon)
                ?? throw new InvalidOperationException("the languages do not hold Deutsch"));
            var relaunch = app.Agent.Wait(new Filter { Type = "Button", Name = Catalog.English("settings_language_restart_now") }, Soon)
                ?? throw new InvalidOperationException("a change of language offers no relaunch");
            var before = AppLog.Length();
            try
            {
                app.Agent.Invoke(relaunch);
            }
            catch (InvalidOperationException)
            {
                // The app ended before it could answer.
            }
            Assert.True(app.Relaunches(Soon), "the app did not start again");
            Assert.Contains(NotSaved, AppLog.Since(before), StringComparison.Ordinal);
        }, reset: false);
    }

    [OfflineFact]
    public void ASignInThatCannotBeStoredIsLoggedAndTheWindowCloses()
    {
        var launched = DateTimeOffset.Now;
        using var server = new RenewingServer();
        using var renewing = new RenewingApp(server, "refuses");
        renewing.Case(nameof(ASignInThatCannotBeStoredIsLoggedAndTheWindowCloses), app =>
        {
            WaitRefused(launched);
            Assert.True(app.CloseMailbox(TimeSpan.FromSeconds(10)), "the app did not end");
            Assert.Contains(NotSaved, AppLog.Session(launched), StringComparison.Ordinal);
        }, reset: false);
    }
}
