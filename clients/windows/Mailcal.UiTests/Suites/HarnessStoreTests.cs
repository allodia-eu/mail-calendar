// What the driver makes of a harness store before a launch. A sign-in made there by hand would be presented
// to its own server by every launch of every suite, and nothing a suite sends may leave the machine, so the
// driver refuses to launch and says how to clear it. On the first-run store, without starting the app.

using System.Diagnostics;
using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Trait("Dataset", "first-run")]
public sealed class HarnessStoreTests
{
    private const string Space = "dev-first-run";
    private const string Harness = "alice@test.local@jmap:127.0.0.1:28080";

    private static void Prepare() => App.PrepareStore(new() { ["MAILCAL_DEV_ACCOUNT"] = "first-run" });

    private static readonly string[] Strangers =
    [
        "allodia-account", "ai-endpoint", "person@test.local@zoom.us", "person@test.local@jmap:mail.test.local:443", "person@test.local@dav:mail.test.local", "person@mail.test@localhost",
    ];

    private static readonly string[] Seeded =
    [
        Harness, "bob@test.local@localhost", "alice@test.local@jmap:localhost:80", "alice@test.local@dav:127.0.0.1:28080", "ui-suite-unreadable",
    ];

    [OfflineFact]
    public void ASignInNoSuiteMadeStopsTheLaunchAndIsKept() => Assert.All(Strangers, AssertRefused);

    private static void AssertRefused(string id)
    {
        StoredAccounts.Plant(Space, Harness, "planted");
        StoredAccounts.Plant(Space, id, "planted");
        try
        {
            var refusal = Assert.Throws<InvalidOperationException>(Prepare).Message;
            Assert.Contains($": {id}. ", refusal, StringComparison.Ordinal);
            Assert.Contains($"clear-dev-namespace.ps1 -Namespace {Space} -CredentialsOnly", refusal, StringComparison.Ordinal);
            Assert.True(StoredAccounts.Holds(Space, id), "a person's sign-in was deleted without asking");
        }
        finally
        {
            StoredAccounts.Remove(Space, id);
            StoredAccounts.Remove(Space, Harness);
        }
    }

    [OfflineFact]
    public void ASignInInSlotsStopsTheLaunchToo()
    {
        StoredAccounts.PlantNewer(Space, "person@test.local@zoom.us");
        try
        {
            Assert.Contains("person@test.local@zoom.us", Assert.Throws<InvalidOperationException>(Prepare).Message, StringComparison.Ordinal);
        }
        finally
        {
            StoredAccounts.Remove(Space, "person@test.local@zoom.us");
        }
    }

    [OfflineFact]
    public void WhatASuiteStoredStopsNothing() => Assert.All(Seeded, AssertPrepares);

    private static void AssertPrepares(string id)
    {
        StoredAccounts.Plant(Space, id, "planted");
        try
        {
            Prepare();
        }
        finally
        {
            StoredAccounts.Remove(Space, id);
        }
    }

    [OfflineFact]
    public void TheCommandItNamesClearsTheCredentialsAndKeepsTheStore()
    {
        Prepare();
        var kept = Path.Combine(DataDir.Store("first-run"), "language.txt");
        StoredAccounts.Plant(Space, "allodia-account", "planted");
        try
        {
            var script = Path.Combine(App.Repo, "clients", "windows", "clear-dev-namespace.ps1");
            using var clear = Process.Start(new ProcessStartInfo("pwsh", ["-NoProfile", "-NonInteractive", "-File", script, "-Namespace", Space, "-CredentialsOnly"]))!;
            Assert.True(clear.WaitForExit(60_000) && clear.ExitCode == 0, "the script failed");
            Assert.False(StoredAccounts.Holds(Space, "allodia-account"), "the sign-in is still there");
            Assert.True(File.Exists(kept), "the store went with it");
        }
        finally
        {
            StoredAccounts.Remove(Space, "allodia-account");
        }
    }
}
