// The credential store over the system's own lock and the real Credential Manager, each case in a
// namespace of its own that it empties again: never the app's. They store little, because all of a
// user's credentials share one small allowance, and never from two processes at once but for those the
// store's own lock keeps apart: Credential Manager can lose a call then (docs/credential-record.md, section 3).

using System.Diagnostics;
using System.Globalization;
using Allodia.Mailcal.Services;
using Xunit;
using static Allodia.Mailcal.Tests.Credentials;

namespace Allodia.Mailcal.Tests;

public sealed class CredentialStoreSystemTests : IDisposable
{
    private const string WindowsOnly = "Credential Manager and its lock are Windows' own.";
    private const string ChildCase = "MAILCAL_CREDENTIAL_CHILD";
    private const string Id = "me@example.org@host";

    private readonly string _prefix = $"{Brand.AppId}:dev-test-{Guid.NewGuid():N}:";

    public static bool OnWindows => OperatingSystem.IsWindows();

    private static WindowsCredentialManager Real => new("mailcal test");

    public void Dispose()
    {
        if (OperatingSystem.IsWindows())
        {
            foreach (var target in Real.List(_prefix))
            {
                Real.Delete(target);
            }
        }
    }

    private static CredentialVault Open(string prefix, CredentialRelease release, ICredentialManager? manager = null) =>
        Vault(manager ?? Real, release, Lock(prefix), prefix);

    private static ICredentialStoreLock Lock(string prefix, TimeSpan? wait = null) =>
        OperatingSystem.IsWindows() ? new CredentialStoreMutex(prefix, wait) : throw new PlatformNotSupportedException();

    [Fact(Skip = WindowsOnly, SkipUnless = nameof(OnWindows))]
    public void TwoStoresAtOnceKeepEveryAccount()
    {
        // The stores share nothing but the lock's name, as two processes do.
        var stored = new FakeCredentialManager();
        var threads = Enumerable.Range(0, 4).Select(index => new Thread(() =>
        {
            for (var round = 0; round < 10; round++)
            {
                Open(_prefix, CredentialRelease.Writing, stored).Save($"account{index}", Config($"token{index}-{round}", 5000));
                Open(_prefix, CredentialRelease.Reading, stored).Save($"other{index}-{round}", Config("x"));
            }
        })).ToList();
        threads.ForEach(thread => thread.Start());
        threads.ForEach(thread => thread.Join());

        var configs = Open(_prefix, CredentialRelease.Reading, stored).Configs();
        Assert.Equal(44, configs.Length);
        Assert.All(Enumerable.Range(0, 4), index => Assert.Contains(Config($"token{index}-9", 5000), configs));
    }

    [Fact(Skip = WindowsOnly, SkipUnless = nameof(OnWindows))]
    public void AnAbandonedLockIsTakenOverAndAHeldOneIsAFailure()
    {
        var abandons = new Thread(() => _ = Lock(_prefix).Enter());
        abandons.Start();
        abandons.Join();
        using (Lock(_prefix).Enter())
        {
            Exception? refused = null;
            var waits = new Thread(() => refused = Record.Exception(
                () => Lock(_prefix, TimeSpan.FromMilliseconds(50)).Enter()));
            waits.Start();
            waits.Join();
            Assert.IsType<CredentialStoreException>(refused);
        }
        Lock(_prefix).Enter().Dispose();
    }

    [Fact(Skip = WindowsOnly, SkipUnless = nameof(OnWindows))]
    public void TheRealStoreKeepsValuesOfEverySize()
    {
        var vault = Open(_prefix, CredentialRelease.Writing);
        Assert.Empty(vault.Configs());
        // A document of 2,048 bytes, in the old format; then a payload of exactly that in a slot.
        Real.Write($"{_prefix}account:{Id}", System.Text.Encoding.UTF8.GetBytes(Config("t", 2046)));
        Assert.Equal([Config("t", 2046)], vault.Configs());
        var overhead = ToRecord(Config("t", 0), null).Length;
        foreach (var payload in new[] { 2048, 2049, 5000 })
        {
            vault.Save(Id, Config("t", payload - overhead));
            Assert.Equal([Config("t", payload - overhead)], vault.Configs());
        }
        vault.Remove(Id);
        Assert.Empty(vault.Configs());
    }

    // By hand, and not beside anything else that stores credentials: it takes most of the room the
    // system gives one user for every app together, and a write it crowds out is another app's.
    [Fact(Explicit = true)]
    public void TheRealStoreHoldsTwentyLargeAccounts()
    {
        var vault = Open(_prefix, CredentialRelease.Writing);
        string[] expected = [.. Enumerable.Range(0, 20).Select(index => Config($"new{index}", 7500))];
        for (var index = 0; index < expected.Length; index++)
        {
            vault.Save($"account{index}", Config($"old{index}", 7500));
            vault.Save($"account{index}", expected[index]);
        }
        Assert.Equal(20 * 2 * 4, Real.List(_prefix + "record:").Count);
        Assert.Equal(expected, vault.Configs());
    }

    [Fact(Skip = WindowsOnly, SkipUnless = nameof(OnWindows))]
    public async Task AProcessKilledBetweenAnyTwoWritesLeavesAWholeValue()
    {
        // Replacing one of three chunks by another: three writes, and the third is the commit.
        for (var change = 0; change < 4; change++)
        {
            var prefix = $"{_prefix}{change}:";
            Open(prefix, CredentialRelease.Writing).Save(Id, Config("old", 5000));
            using var child = StartChild(prefix, $"stop:{change}");
            await child.Reached();
            child.Kill();
            Assert.Equal([Config(change < 3 ? "old" : "new", 5000)], Open(prefix, CredentialRelease.Reading).Configs());
        }
    }

    [Fact(Skip = WindowsOnly, SkipUnless = nameof(OnWindows))]
    public async Task AProcessKilledAnywhereInAMigrationLeavesTheAccount()
    {
        // The new index, two chunks of the copy, the two of the old entry, then the old index: six changes.
        for (var change = 0; change < 7; change++)
        {
            var prefix = $"{_prefix}{change}:";
            var old = System.Text.Encoding.UTF8.GetBytes(Config("old", 3000));
            Real.Write($"{prefix}account:{Id}", old[..2048]);
            Real.Write($"{prefix}account:{Id}:1", old[2048..]);
            Real.Write($"{prefix}account-index", System.Text.Json.JsonSerializer.SerializeToUtf8Bytes(new[] { Id }));
            using var child = StartChild(prefix, $"migrate:{change}");
            await child.Reached();
            child.Kill();
            Assert.Equal(change < 4, Real.Read($"{prefix}account:{Id}") is not null);
            Assert.Equal(change < 6, Real.Read($"{prefix}account-index") is not null);
            Assert.Equal([Config("old", 3000)], Open(prefix, CredentialRelease.Reading).Configs());
            Open(prefix, CredentialRelease.Writing).Save(Id, Config("new", 3000));
            Assert.Equal([Config("new", 3000)], Open(prefix, CredentialRelease.Reading).Configs());
        }
    }

    [Fact(Skip = WindowsOnly, SkipUnless = nameof(OnWindows))]
    public async Task TwoProcessesWritingAtOnceAndKilledLeaveAWholeValue()
    {
        Open(_prefix, CredentialRelease.Writing).Save(Id, Config("0", 5000));
        using (var one = StartChild(_prefix, "loop:1"))
        using (var two = StartChild(_prefix, "loop:2"))
        {
            await Task.WhenAll(one.Reached(), two.Reached());
            await Task.Delay(300, TestContext.Current.CancellationToken);
            one.Kill();
            await Task.Delay(100, TestContext.Current.CancellationToken);
            two.Kill();
        }
        var config = Assert.Single(Open(_prefix, CredentialRelease.Reading).Configs());
        Assert.Contains(config, new[] { "0", "1", "2" }.Select(token => Config(token, 5000)));
        Open(_prefix, CredentialRelease.Reading).Save(Id, Config("after", 5000));
        Assert.Equal([Config("after", 5000)], Open(_prefix, CredentialRelease.Reading).Configs());
    }

    // --- The process that is killed: this program again, running the one case below ---

    [Fact(Explicit = true)]
    public void WritesUntilKilled()
    {
        if (Environment.GetEnvironmentVariable(ChildCase)?.Split('|') is not [var prefix, var work, var ready])
        {
            Assert.Skip("Only the cases above start it.");
            return;
        }
        using var reached = new EventWaitHandle(false, EventResetMode.ManualReset, ready);
        var parts = work.Split(':');
        if (parts[0] is "stop" or "migrate")
        {
            var stops = new StopsAt(Real, int.Parse(parts[1], CultureInfo.InvariantCulture), reached);
            var stopping = Open(prefix, CredentialRelease.Writing, stops);
            if (parts[0] == "stop")
            {
                stopping.Save(Id, Config("new", 5000));
            }
            else
            {
                stopping.Configs();
            }
            stops.Stop();
        }
        var vault = Open(prefix, CredentialRelease.Writing);
        while (true)
        {
            vault.Save(Id, Config(parts[1], 5000));
            reached.Set();
        }
    }

    private Child StartChild(string prefix, string work) => new(prefix, work);

    private sealed class Child : IDisposable
    {
        private readonly EventWaitHandle _reached;
        private readonly Process _process;

        internal Child(string prefix, string work)
        {
            var ready = $"mailcal-test-{Guid.NewGuid():N}";
            _reached = new EventWaitHandle(false, EventResetMode.ManualReset, ready);
            var start = new ProcessStartInfo(Path.ChangeExtension(typeof(CredentialStoreSystemTests).Assembly.Location, ".exe"))
            {
                UseShellExecute = false,
                RedirectStandardOutput = true,
                ArgumentList = { "-method", $"{typeof(CredentialStoreSystemTests).FullName}.{nameof(WritesUntilKilled)}", "-explicit", "only" },
            };
            start.Environment[ChildCase] = $"{prefix}|{work}|{ready}";
            _process = Process.Start(start)!;
        }

        internal Task Reached() => Task.Run(() => Assert.True(
            _reached.WaitOne(TimeSpan.FromSeconds(30)),
            _process.HasExited ? _process.StandardOutput.ReadToEnd() : "the other process did not get there"));

        internal void Kill()
        {
            _process.Kill();
            _process.WaitForExit();
        }

        public void Dispose()
        {
            if (!_process.HasExited)
            {
                Kill();
            }
            _process.Dispose();
            _reached.Dispose();
        }
    }

    // Credential Manager until its `at`th change, where it says so and waits to be killed.
    private sealed class StopsAt(ICredentialManager inner, int at, EventWaitHandle reached) : ICredentialManager
    {
        private int _changes;

        public byte[]? Read(string target) => inner.Read(target);

        public IReadOnlyList<string> List(string prefix) => inner.List(prefix);

        public void Write(string target, byte[] blob)
        {
            Change();
            inner.Write(target, blob);
        }

        public void Delete(string target)
        {
            Change();
            inner.Delete(target);
        }

        internal void Stop()
        {
            reached.Set();
            Thread.Sleep(Timeout.Infinite);
        }

        private void Change()
        {
            if (_changes++ == at)
            {
                Stop();
            }
        }
    }
}
