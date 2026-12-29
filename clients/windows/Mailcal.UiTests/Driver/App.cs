// The running app: launched on the harness store, or on an empty one for a first run, with its test
// agent listening, and brought to the state every suite starts from. The launch mirrors control.ps1,
// whose header says why each step is there.

using System.ComponentModel;
using System.Diagnostics;

namespace Allodia.Mailcal.UiTests.Driver;

/// <summary>The app under test, and the moves every suite shares.</summary>
internal sealed partial class App : IDisposable
{
    private readonly Process _process;

    /// <summary>What it was launched with: a second activation is given the same.</summary>
    private Dictionary<string, string?> _environment = [];

    internal Agent Agent { get; }

    /// <summary>Whether the app is still running: a crash leaves every other read stale.</summary>
    internal bool Running => !_process.HasExited;

    internal int ProcessId => _process.Id;

    private App(Process process, Agent agent)
    {
        _process = process;
        Agent = agent;
    }

    /// <summary>The repository root, found from where the suites were built.</summary>
    internal static string Repo { get; } = FindRepo();

    /// <summary>Launches the newest Debug build on the harness store and waits until it is ready:
    /// past the first-run question and the default-mail-app offer, rows listed, and the calendar
    /// back from the server.</summary>
    internal static App LaunchOnHarness(IReadOnlyDictionary<string, string>? env = null) => Launch(env, Dataset.Harness);

    /// <summary>
    /// Launches the newest Debug build on an empty store and waits for the account-setup form,
    /// past the welcome question: for a suite that sets an account up against the harness through
    /// the form, as a first run does. The store is emptied first, its credentials included
    /// (clear-dev-namespace.ps1 says why both), because a first run is defined by there being
    /// nothing in it.
    /// </summary>
    /// <param name="env">The launch's switches.</param>
    /// <param name="language">The stored language choice, or <c>null</c> for none, which is what a
    /// fresh install has and what the app reads as "follow the system".</param>
    internal static App LaunchOnFirstRun(IReadOnlyDictionary<string, string>? env = null, string? language = "en") =>
        Launch(env, Dataset.FirstRun, language: language);

    /// <summary>Launches on the first-run store after <paramref name="stage"/> has put something in
    /// its emptied store or credential namespace, named to it, and waits for the setup form.</summary>
    internal static App LaunchOnFirstRunStaged(Action<string> stage, IReadOnlyDictionary<string, string>? env = null) =>
        Launch(env, Dataset.FirstRun, stage: stage);

    /// <summary>Launches on the emptied first-run store and returns once the agent answers: for a launch
    /// that is meant to end on something else than the welcome question. <paramref name="stage"/> fills
    /// the emptied namespace it is given first.</summary>
    internal static App LaunchOnFirstRunUnready(IReadOnlyDictionary<string, string>? env, Action<string>? stage = null) =>
        Launch(env, Dataset.FirstRun, stage: stage, waitReady: false);

    /// <summary>Launches the newest Debug build on the in-memory showcase dataset and waits until it
    /// is showing its screen (App.Showcase.cs).</summary>
    internal static App LaunchOnShowcase(IReadOnlyDictionary<string, string>? env = null) => Launch(env, Dataset.Showcase);

    /// <summary>
    /// Launches the newest Debug build again on the first-run store as the last launch left it,
    /// account and all, as a person reopening the app does: for a case about what a launch's own
    /// dial does to an account set up through the form. Returns once the sidebar is drawn.
    /// </summary>
    internal static App RelaunchOnFirstRunStore(IReadOnlyDictionary<string, string>? env = null)
    {
        var app = Launch(env, Dataset.FirstRun, keepStore: true);
        if (app.Agent.Wait(Filter.ById("SettingsItem") with { OnScreen = true }, TimeSpan.FromSeconds(60)) is null)
        {
            throw new InvalidOperationException("the relaunch never drew its sidebar");
        }
        return app;
    }

    private static App Launch(
        IReadOnlyDictionary<string, string>? env, Dataset dataset, bool keepStore = false, string? language = "en",
        Action<string>? stage = null, bool waitReady = true)
    {
        Stop();
        if (dataset == Dataset.FirstRun && !keepStore)
        {
            ClearNamespace("dev-first-run");
        }
        else if (dataset == Dataset.Showcase)
        {
            AssertShowcaseDriver();
        }
        var (environment, pipe) = LaunchEnvironment(env, dataset);
        PrepareStore(environment, language);
        stage?.Invoke("dev-first-run");
        // Through the shell, so the app inherits none of this process's handles: a child holding the
        // suites' output open keeps whatever reads it waiting after the last case.
        var launchedAt = DateTimeOffset.Now;
        Process? process = null;
        WithEnvironment(environment, () => process = Process.Start(new ProcessStartInfo(Exe()) { UseShellExecute = true }));
        var started = process ?? throw new InvalidOperationException("the app did not start");
        var app = new App(started, ConnectAgent(started, pipe))
        {
            _environment = environment,
        };
        if (keepStore || !waitReady)
        {
            return app;
        }
        switch (dataset)
        {
            case Dataset.FirstRun:
                app.WaitSetupForm();
                break;
            case Dataset.Showcase:
                app.WaitShowcase(launchedAt, environment);
                break;
            default:
                app.WaitReady(launchedAt, environment["MAILCAL_DEV_ACCOUNT"]!);
                break;
        }
        Desktop.BringIntoWorkArea(app.Mailbox.Hwnd);
        return app;
    }

    /// <summary>
    /// The app as <paramref name="activate"/> starts it, with no copy running: a COM activation, as
    /// the shell makes for a notification click. COM starts a local server with the activating
    /// process's environment, so it is given the one a launch has. Returns as soon as the agent
    /// answers; what the app opens on is the case's to wait for.
    /// </summary>
    internal static App StartedBy(Action activate, IReadOnlyDictionary<string, string>? env = null)
    {
        var (environment, pipe) = LaunchEnvironment(env, Dataset.Harness);
        PrepareStore(environment);
        WithEnvironment(environment, activate);
        Process? process = null;
        if (!Eventually(() => (process = OwnApp().FirstOrDefault()) is not null, TimeSpan.FromSeconds(30)))
        {
            throw new InvalidOperationException("the activation started no app within 30 s");
        }
        return new App(process!, Agent.Connect(pipe, TimeSpan.FromSeconds(60)));
    }

    /// <summary>
    /// Starts the exe again with <paramref name="argument"/>, as the shell does for a mail link while
    /// the app runs: the app is single-instanced, so the new process hands the activation to this one
    /// and exits. In this launch's environment, without its agent, which this copy already holds.
    /// </summary>
    internal void HandOver(string argument) => StartAnother(argument).Dispose();

    /// <summary>Starts another copy of the exe with <paramref name="argument"/>, in this launch's
    /// environment without its agent, and returns its process. With <paramref name="readErrors"/>
    /// its standard error is the caller's to read, for a launch the caller sees end.</summary>
    internal Process StartAnother(string argument, bool readErrors = false)
    {
        var environment = new Dictionary<string, string?>(_environment) { ["MAILCAL_TEST_AGENT"] = null };
        Process? started = null;
        WithEnvironment(environment, () => started = Process.Start(new ProcessStartInfo(Exe(), argument) { UseShellExecute = !readErrors, RedirectStandardError = readErrors }));
        return started ?? throw new InvalidOperationException($"the exe did not start with {argument}");
    }

    /// <summary>Closes the mailbox as a person does, rather than ending the process: the window's
    /// Closed handler is what lets go of what the app registered. Whether it had gone within
    /// <paramref name="timeout"/>.</summary>
    internal bool CloseMailbox(TimeSpan timeout)
    {
        _process.CloseMainWindow();
        return _process.WaitForExit(timeout);
    }

    /// <summary>Whether the app ends itself and starts again within <paramref name="timeout"/>, as
    /// after a change of language. The copy it starts, which has no driver, is ended.</summary>
    internal bool Relaunches(TimeSpan timeout)
    {
        var relaunched = Eventually(() => _process.HasExited && OwnApp().Any(), timeout);
        Stop();
        return relaunched;
    }

    /// <summary>
    /// The welcome question answered with Get started, then the setup form. Ready means the question
    /// was answered and not merely that the form is up: the form with no welcome question before it is
    /// a store that was asked before, so not the emptied one.
    /// </summary>
    private void WaitSetupForm()
    {
        // The button is in the tree, out of view behind the launch view, from the start: only one on
        // screen is the question being asked.
        var asked = Filter.ById("WelcomeGetStarted", "Button") with { OnScreen = true };
        var form = Filter.ById("DetectEmail", "Edit") with { OnScreen = true };
        if (Agent.Wait(asked, TimeSpan.FromSeconds(60)) is null)
        {
            throw new InvalidOperationException(Agent.Find(form) is null
                ? "the launch view never gave way to the welcome question"
                : "the setup form came up with no welcome question before it, so the store was not a new one");
        }
        var answered = Eventually(() =>
        {
            if (Agent.Find(asked) is { } welcome)
            {
                Agent.Invoke(welcome);
            }
            return Agent.Wait(form, TimeSpan.FromSeconds(2)) is not null && Agent.Find(asked) is null;
        }, TimeSpan.FromSeconds(30));
        if (!answered)
        {
            throw new InvalidOperationException("the welcome question never gave way to the account-setup form");
        }
    }

    private static void ClearNamespace(string space)
    {
        var script = Path.Combine(Repo, "clients", "windows", "clear-dev-namespace.ps1");
        var clear = new ProcessStartInfo("pwsh") { UseShellExecute = false, RedirectStandardOutput = true, RedirectStandardError = true };
        foreach (var argument in new[] { "-NoProfile", "-NonInteractive", "-File", script, "-Namespace", space })
        {
            clear.ArgumentList.Add(argument);
        }
        using var process = Process.Start(clear) ?? throw new InvalidOperationException("pwsh did not start");
        var said = process.StandardOutput.ReadToEndAsync();
        var complained = process.StandardError.ReadToEndAsync();
        if (!process.WaitForExit(60_000) || process.ExitCode != 0)
        {
            throw new InvalidOperationException($"{space} could not be emptied: {said.Result}{complained.Result}");
        }
    }

    private void WaitReady(DateTimeOffset launchedAt, string devAccount)
    {
        // A store that has never been asked opens on the welcome question, answered with Get
        // started: a test run must not opt this machine into analytics (docs/analytics.md).
        var deadline = DateTime.UtcNow.AddSeconds(90);
        var list = Agent.Wait(Filter.ById("RowsList"), TimeSpan.FromSeconds(3));
        while (list is null && DateTime.UtcNow < deadline)
        {
            if (Agent.Find(Filter.ById("WelcomeGetStarted", "Button")) is { } welcome)
            {
                Agent.Invoke(welcome);
            }
            list = Agent.Wait(Filter.ById("RowsList"), TimeSpan.FromSeconds(1));
        }
        if (list is null || Agent.Wait(new Filter { Type = "ListItem", Under = list }, TimeSpan.FromSeconds(60)) is null)
        {
            throw new InvalidOperationException("the harness store never listed any mail; is the harness seeded (scripts/dev/harness.sh up)?");
        }
        DeclineDefaultMailAppOffer(devAccount);
        WaitCalendarSynced(launchedAt);
    }

    /// <summary>
    /// The one-time "Open mail links here?" offer, declined on a store that has never answered it.
    /// It is modal, and while it is up a real press reaches nothing behind it. It arrives late, so a
    /// store that has not answered is waited on; one that has is not.
    /// </summary>
    private void DeclineDefaultMailAppOffer(string devAccount)
    {
        var prefs = Path.Combine(DataDir.Store(devAccount), "preferences.toml");
        bool Answered() => File.Exists(prefs)
            && File.ReadLines(prefs).Any(line => line.TrimStart().StartsWith("default_mail_app_offer", StringComparison.Ordinal));
        if (Answered())
        {
            return;
        }
        var offer = Agent.Wait(Filter.ById("DefaultMailAppOffer"), TimeSpan.FromSeconds(30))
            ?? throw new InvalidOperationException("this store has never answered the default-mail-app offer, and it did not appear within 30 s");
        var decline = Agent.Find(Filter.ById("CloseButton", "Button") with { Under = offer })
            ?? throw new InvalidOperationException("the default-mail-app offer has no Not now button");
        Agent.Invoke(decline);
        if (!Eventually(Answered, TimeSpan.FromSeconds(10)))
        {
            throw new InvalidOperationException($"the offer was declined, but {prefs} never recorded it");
        }
    }

    /// <summary>The calendar's refresh from the server, read off the core's log because the
    /// calendar shows nothing when it is done. The first rebuild is from the cache and proves
    /// nothing; refresh_calendar is the one that has been to the server.</summary>
    private static void WaitCalendarSynced(DateTimeOffset since)
    {
        if (!Eventually(() => AppLog.Session(since).Contains("refresh_calendar:", StringComparison.Ordinal), TimeSpan.FromSeconds(60)))
        {
            throw new InvalidOperationException("this launch never refreshed its calendar from the server within 60 s");
        }
    }

    /// <summary>Whether <paramref name="condition"/> came true within <paramref name="timeout"/>.</summary>
    internal static bool Eventually(Func<bool> condition, TimeSpan timeout)
    {
        var deadline = DateTime.UtcNow + timeout;
        while (!condition())
        {
            if (DateTime.UtcNow > deadline)
            {
                return false;
            }
            Thread.Sleep(50);
        }
        return true;
    }

    /// <summary>The newest Debug build: the MAILCAL_* hooks and the agent are compiled out of a
    /// release one.</summary>
    private static string Exe() =>
        new DirectoryInfo(Path.Combine(Repo, "clients", "windows", "Mailcal", "bin"))
            .EnumerateFiles("Mailcal.exe", SearchOption.AllDirectories)
            .Where(f => f.FullName.Contains($"{Path.DirectorySeparatorChar}Debug{Path.DirectorySeparatorChar}", StringComparison.OrdinalIgnoreCase))
            .OrderByDescending(f => f.LastWriteTimeUtc)
            .FirstOrDefault()?.FullName
        ?? throw new InvalidOperationException("no Debug Mailcal.exe under clients/windows/Mailcal/bin; run clients/windows/build-and-run.ps1 -NoRun first");

    /// <summary>Whether there is a Debug build to launch.</summary>
    internal static bool HasBuild() => Built.Value;

    /// <summary>
    /// Whether this checkout builds with the Allodia sign-in, which is derived from the registration
    /// (clients/windows/core-features.ps1).
    /// </summary>
    internal static bool AllodiaRegistered() => Registered("MAILCAL_ALLODIA_CLIENT_ID");

    /// <summary>Whether this checkout builds with a Zoom client id, which offers Connect Zoom
    /// (docs/conferencing.md rule 17).</summary>
    internal static bool ZoomRegistered() => Registered("MAILCAL_ZOOM_CLIENT_ID");

    /// <summary>Whether the build is given the registration <paramref name="name"/>: the
    /// environment first, then the repository's .env, the last assignment winning.</summary>
    private static bool Registered(string name)
    {
        var value = Environment.GetEnvironmentVariable(name);
        var file = Path.Combine(Repo, ".env");
        if (string.IsNullOrWhiteSpace(value) && File.Exists(file))
        {
            var pattern = $@"^(?:export\s+)?{System.Text.RegularExpressions.Regex.Escape(name)}\s*=\s*(.*)$";
            foreach (var line in File.ReadLines(file))
            {
                var assignment = System.Text.RegularExpressions.Regex.Match(line.Trim(), pattern);
                if (assignment.Success)
                {
                    value = assignment.Groups[1].Value.Trim().Trim('"', '\'');
                }
            }
        }
        return !string.IsNullOrWhiteSpace(value);
    }

    /// <summary>Looked for once a run: every case asks while the run is being discovered.</summary>
    private static readonly Lazy<bool> Built = new(() =>
    {
        try
        {
            return Exe().Length > 0;
        }
        catch (InvalidOperationException)
        {
            return false;
        }
    });

    // This checkout's copies are ended. One whose path cannot be read is one Windows Error Reporting
    // holds after a crash, or another user's: End can neither close nor kill it, and only waits for
    // it to go. An installed copy is left running.
    private static void Stop()
    {
        foreach (var running in Process.GetProcessesByName("Mailcal"))
        {
            if (PathOf(running) is not { } path || IsOwn(path))
            {
                End(running);
            }
            else
            {
                running.Dispose();
            }
        }
    }

    /// <summary>
    /// The running copies of this checkout's build. An installed copy (an MSIX) rendezvouses on a
    /// single-instance key of its own and keeps its data in its package's sandbox, so a suite neither
    /// stops nor drives it (clients/windows/own-app.ps1).
    /// </summary>
    private static IEnumerable<Process> OwnApp() =>
        Process.GetProcessesByName("Mailcal").Where(running => PathOf(running) is { } path && IsOwn(path));

    private static bool IsOwn(string path) => path.StartsWith(
        Path.Combine(Repo, "clients", "windows", "Mailcal", "bin") + Path.DirectorySeparatorChar,
        StringComparison.OrdinalIgnoreCase);

    private static string? PathOf(Process process)
    {
        try
        {
            return process.MainModule?.FileName;
        }
        catch (Win32Exception)
        {
            return null;
        }
        catch (InvalidOperationException)
        {
            return null;
        }
    }

    /// <summary>
    /// Ends <paramref name="process"/> through its window's close, as a person does, and kills it only
    /// when that has not ended it in ten seconds. A killed app leaves its WebView2 browser behind for a
    /// while, holding the profile the next launch's editors start in, and an editor waiting on it
    /// keeps its composer in memory for as long as it waits.
    /// </summary>
    private static void End(Process process)
    {
        try
        {
            if (process.HasExited)
            {
                return;
            }
            if (!process.CloseMainWindow() || !process.WaitForExit(10_000))
            {
                process.Kill();
                process.WaitForExit(10_000);
            }
        }
        catch (Win32Exception)
        {
            // An app that crashed is held by Windows Error Reporting until its report is written,
            // and nothing else may open it meanwhile, not even to ask whether it has exited.
            var id = process.Id;
            if (!Eventually(() => Process.GetProcessesByName("Mailcal").All(p => p.Id != id), TimeSpan.FromSeconds(60)))
            {
                throw new InvalidOperationException($"Mailcal ({id}) cannot be opened and has not gone in 60 s: it crashed and Windows Error Reporting still holds it, or it runs as another user");
            }
        }
    }

    private static string FindRepo()
    {
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir is not null; dir = dir.Parent)
        {
            if (File.Exists(Path.Combine(dir.FullName, "VERSION")) && File.Exists(Path.Combine(dir.FullName, "Cargo.toml")))
            {
                return dir.FullName;
            }
        }
        throw new InvalidOperationException($"no repository root above {AppContext.BaseDirectory}");
    }

    public void Dispose()
    {
        // The app first: the pipe is the app's to close, and a suite that ends must not leave it running.
        End(_process);
        _process.Dispose();
        Agent.Dispose();
    }
}
