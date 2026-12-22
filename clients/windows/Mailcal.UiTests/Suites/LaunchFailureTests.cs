// A launch that opens nothing (docs/boot-sequence.md, "Hosting the constructor", rule 4): it says why
// and offers Retry, and never shows the welcome question or the add-an-account screen, which would
// read as every account having gone. Only accounts that are damaged end there. The refusal is staged where the list is asked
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

    private static readonly Filter Kept = Filter.ById("LaunchKeptText") with { OnScreen = true };
    private static readonly Filter WayOut = Filter.ById("LaunchWayOutText") with { OnScreen = true };
    private static readonly Filter Help = Filter.ById("LaunchHelpLink") with { OnScreen = true };

    private const ushort Comma = 0xBC;

    /// <summary>A launch of its own per case, since the launch is what is under test.</summary>
    private sealed class FailingApp(string? keystore, Action<string>? stage = null) : UiApp
    {
        private protected override App Launch() => App.LaunchOnFirstRunUnready(
            keystore is null ? null : new Dictionary<string, string> { ["MAILCAL_FAKE_KEYSTORE"] = keystore }, stage);
    }

    private const string Account = "carol@test.local@localhost";

    private static void AssertSaid(App app, string when, string copy = "status_accounts_unreadable")
    {
        var said = app.Agent.Wait(Reason, TimeSpan.FromSeconds(20));
        Assert.True(said is not null, $"{when}, the window does not say why nothing was opened");
        Assert.Equal(Catalog.English(copy).Replace("{app_name}", Catalog.AppTitle(), StringComparison.Ordinal), said!.Name);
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
        var launched = DateTimeOffset.Now;
        using var failing = new FailingApp("unlisted");
        failing.Case(nameof(AStoreThatCannotBeListedIsNotAFirstRun), app =>
        {
            AssertSaid(app, "at launch");
            Assert.True(app.Agent.Find(Kept) is null && app.Agent.Find(WayOut) is null && app.Agent.Find(Help) is null,
                "the way out shows before any Retry has failed");
            PressRetry(app);
            Assert.True(app.Agent.Wait(Help, TimeSpan.FromSeconds(20)) is not null, "a Retry failed and there is no link to the help");
            AssertSaid(app, "after a Retry that failed too");
            Assert.Equal(Catalog.English("status_accounts_unreadable_kept"), app.Agent.Find(Kept)?.Name);
            Assert.Equal(
                Catalog.English("status_accounts_unreadable_step_windows").Replace("{entries}", $"{Brand.AppId}:dev-first-run:", StringComparison.Ordinal),
                app.Agent.Find(WayOut)?.Name);
            Assert.True(app.Agent.Find(Retry) is not null, "the way out took the place of Retry");

            // Which page it is; the core's own test has its address.
            app.Agent.Invoke(app.Agent.Find(Help)!);
            Assert.True(App.Eventually(
                () => AppLog.Session(launched).Contains("opening the help page StoredAccountsUnreadable", StringComparison.Ordinal),
                TimeSpan.FromSeconds(10)), "Get help did not ask for the page on stored accounts");
        }, reset: false);
    }

    /// <summary>The way out is long, German's most of all: a short window scrolls it, link included.</summary>
    [OfflineFact]
    public void AShortWindowScrollsToTheHelp()
    {
        using var failing = new FailingApp("unlisted", _ => File.WriteAllText(Path.Combine(DataDir.Store("first-run"), "language.txt"), "de"));
        failing.Case(nameof(AShortWindowScrollsToTheHelp), app =>
        {
            using var sized = Desktop.Resized(app.Mailbox.Hwnd, 520, 380);
            Assert.True(app.Agent.Wait(Retry, TimeSpan.FromSeconds(20)) is not null, "the launch did not fail");
            PressRetry(app);
            var help = app.Agent.Wait(Filter.ById("LaunchHelpLink"), TimeSpan.FromSeconds(20));
            Assert.True(help is not null, "a Retry failed and there is no link to the help");
            var view = app.Agent.Find(Filter.ById("LaunchFailureScroller"));
            Assert.True(view is not null, "the failure view does not scroll");
            foreach (var (part, percent) in new[] { ("LaunchHelpLink", 100), ("LaunchFailureText", 0) })
            {
                // Again at each look: the way out is laid out a moment after it is shown.
                Assert.True(App.Eventually(() => app.Agent.ScrollTo(view, percent) && IsInside(app, part), TimeSpan.FromSeconds(5)), $"#{part} cannot be scrolled into the window");
            }
        }, reset: false);
    }

    private static bool IsInside(App app, string part) =>
        app.Agent.Find(Filter.ById(part)) is { Rendered: true } drawn
        && Desktop.Bounds(app.Mailbox.Hwnd) is var window
        && drawn.Y >= window.Y && drawn.Y + drawn.Height <= window.Y + window.Height;

    /// <summary>An account a newer release stored is whole, and an update opens it.</summary>
    [OfflineFact]
    public void AnOnlyAccountOfANewerReleaseAsksForAnUpdate()
    {
        using var failing = new FailingApp(null, space => StoredAccounts.PlantNewer(space, Account));
        failing.Case(nameof(AnOnlyAccountOfANewerReleaseAsksForAnUpdate), app =>
        {
            AssertSaid(app, "at launch", "status_accounts_newer");
            PressRetry(app);
            app.Agent.Settle();
            AssertSaid(app, "after a Retry", "status_accounts_newer");
            Assert.True(app.Agent.Find(WayOut) is null, "a person is told to delete accounts an update opens");
        }, reset: false);
    }

    /// <summary>No Retry mends what is damaged, so the person can sign in again.</summary>
    [OfflineFact]
    public void AnOnlyAccountThatIsDamagedEndsOnAccountSetup()
    {
        using var opening = new FailingApp(null, space => StoredAccounts.PlantDamaged(space, Account));
        opening.Case(nameof(AnOnlyAccountThatIsDamagedEndsOnAccountSetup), AssertOpensOnSetup, reset: false);
    }

    /// <summary>The same in the format without slots.</summary>
    [OfflineFact]
    public void AnOnlyAccountThatHoldsNoConfigEndsOnAccountSetup()
    {
        using var opening = new FailingApp(null, space => StoredAccounts.Plant(space, Account, "this is not an account config"));
        opening.Case(nameof(AnOnlyAccountThatHoldsNoConfigEndsOnAccountSetup), AssertOpensOnSetup, reset: false);
    }

    /// <summary>A launch that stops before the core is asked for leaves the window with the reason, not
    /// with the opening status for good.</summary>
    [OfflineFact]
    public void AStoreFolderThatCannotBeMadeIsSaidAndRetried()
    {
        var folder = DataDir.Store("first-run");
        using var failing = new FailingApp(null, _ =>
        {
            Directory.Delete(folder, recursive: true);
            File.WriteAllText(folder, "in the way");
        });
        failing.Case(nameof(AStoreFolderThatCannotBeMadeIsSaidAndRetried), app =>
        {
            Assert.True(app.Agent.Wait(Retry, TimeSpan.FromSeconds(20)) is not null, "the launch neither opened nor said why");
            File.Delete(folder);
            PressRetry(app);
            Assert.True(app.Agent.Wait(Welcome, TimeSpan.FromSeconds(30)) is not null, "Retry did not open the app");
        }, _ =>
        {
            // The app that opened has made its folder there.
            if (File.Exists(folder))
            {
                File.Delete(folder);
            }
        }, reset: false);
    }

    private static void AssertOpensOnSetup(App app)
    {
        var welcome = app.Agent.Wait(Welcome, TimeSpan.FromSeconds(30));
        Assert.True(welcome is not null, "the welcome question did not come up");
        Assert.True(app.Agent.Find(Reason) is null, "the launch says the accounts could not be read");
        app.Agent.Invoke(welcome!);
        Assert.True(app.Agent.Wait(Setup, TimeSpan.FromSeconds(30)) is not null, "no account setup behind the welcome question");
    }

    /// <summary>The own endpoint's key is kept in the same store and is no mail account, so a first run
    /// it is.</summary>
    [OfflineFact]
    public void AnEntryThatIsNoMailAccountAndCannotBeReadIsAFirstRun()
    {
        using var opening = new FailingApp(null, space => StoredAccounts.PlantNewer(space, "ai-endpoint"));
        opening.Case(nameof(AnEntryThatIsNoMailAccountAndCannotBeReadIsAFirstRun), AssertOpensOnSetup, reset: false);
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
