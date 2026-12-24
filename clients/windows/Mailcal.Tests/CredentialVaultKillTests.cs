// The process is killed at every write and delete the credential store makes, before it, inside it
// (a torn blob), and the system refuses every call it makes. A new store then reads the whole old
// value or the whole new one, and can go on. docs/credential-record.md, "A kill between every two
// writes".

using Allodia.Mailcal.Services;
using Xunit;
using static Allodia.Mailcal.Tests.Credentials;

namespace Allodia.Mailcal.Tests;

public sealed class CredentialVaultKillTests
{
    private const string Id = "me@example.org@host";
    private const string Other = "other@example.org@host";
    private static readonly string OtherConfig = Config("other");

    // How much of a blob a torn write leaves: nothing, less than the header, the header and a part.
    private static readonly double?[] Tears = [null, 0, 0.02, 0.3, 0.6, 0.99];

    /// <summary>Where the account is before the operation, by name.</summary>
    private static readonly Dictionary<string, Action<FakeCredentialManager>> Starts = new()
    {
        ["nothing"] = _ => { },
        ["one slot"] = stored => Writing(stored).Save(Id, Config("v1")),
        ["two slots"] = stored => Saved(stored, Config("v0", 3000), Config("v1")),
        ["two large slots"] = stored => Saved(stored, Config("v0", 7000), Config("v1", 5000)),
        ["old"] = stored => new SlotlessStore(stored).Save(Id, Config("v1")),
        ["large old"] = stored => new SlotlessStore(stored).Save(Id, Config("v1", 5000)),
        ["old over slots"] = stored =>
        {
            Saved(stored, Config("v-1", 5000), Config("v0", 3000));
            new SlotlessStore(stored).Save(Id, Config("v1", 5000));
        },
        ["copied"] = stored => Copied(stored, Config("v1", 5000)),
        ["erased, not cleaned up"] = stored =>
        {
            Saved(stored, Config("v0", 5000), Config("v0b"));
            stored.CannotDelete = target => target.EndsWith($":0:{Id}", StringComparison.Ordinal);
            Writing(stored).Remove(Id);
            stored.CannotDelete = _ => false;
            Assert.Contains(stored.Targets, target => target.EndsWith(Id, StringComparison.Ordinal));
        },
    };

    public static TheoryData<string, int> Replacements()
    {
        var data = new TheoryData<string, int>();
        foreach (var start in Starts.Keys)
        {
            foreach (var size in new[] { 40, 5000, 9000 })
            {
                data.Add(start, size);
            }
        }
        return data;
    }

    public static TheoryData<string> Erasable() => [.. Starts.Keys];

    [Theory]
    [MemberData(nameof(Replacements))]
    public void AKilledWriteLeavesTheWholeOldOrTheWholeNew(string start, int size) =>
        EveryKill(Start(start), CredentialRelease.Writing, vault => vault.Save(Id, Config("v2", size)), Config("v2", size));

    [Theory]
    [MemberData(nameof(Erasable))]
    public void AKilledEraseNeverBringsAValueBack(string start) =>
        EveryKill(Start(start), CredentialRelease.Writing, vault => vault.Remove(Id), after: null);

    [Theory]
    [MemberData(nameof(Erasable))]
    public void AKilledEraseNeverBringsAValueBackInTheReadingRelease(string start) =>
        EveryKill(Start(start), CredentialRelease.Reading, vault => vault.Remove(Id), after: null);

    [Theory]
    [MemberData(nameof(Erasable))]
    public void AKilledLaunchChangesNoValue(string start)
    {
        foreach (var release in Enum.GetValues<CredentialRelease>())
        {
            var stored = Start(start);
            EveryKill(stored, release, vault => vault.Configs(), Value(stored));
        }
    }

    [Theory]
    [InlineData("one slot")]
    [InlineData("two slots")]
    [InlineData("two large slots")]
    [InlineData("copied")]
    public void TheReadingReleaseReplacesASlotAsSafely(string start) =>
        EveryKill(Start(start), CredentialRelease.Reading, vault => vault.Save(Id, Config("v2", 5000)), Config("v2", 5000));

    [Fact]
    public void ADamagedValueIsReplacedOrErasedWhateverHappens()
    {
        var stored = Start("two large slots");
        stored.Drop($"{Prefix}record:a:1:{Id}");
        stored.Drop($"{Prefix}record:b:1:{Id}");
        Assert.Equal(string.Empty, Value(stored));
        EveryKill(stored, CredentialRelease.Reading, vault => vault.Save(Id, Config("v2", 5000)), Config("v2", 5000));
        EveryKill(stored, CredentialRelease.Reading, vault => vault.Remove(Id), after: null);
    }

    // The old format is overwritten in place, so the reading release can damage the one account it
    // writes there. It must cost no other account, whichever index it tears.
    [Theory]
    [InlineData("nothing")]
    [InlineData("large old")]
    public void AKilledWriteInTheOldFormatCostsNoOtherAccount(string start)
    {
        var stored = Start(start);
        ForEachKill(stored, CredentialRelease.Reading, vault => vault.Save(Id, Config("v2", 9000)), left =>
        {
            Assert.Contains(OtherConfig, Reading(left).Configs());
            Reading(left).Save(Id, Config("v3", 3000));
            Assert.Equal(new[] { Config("v3", 3000), OtherConfig }.Order(), Reading(left).Configs().Order());
        });
    }

    [Theory]
    [MemberData(nameof(Replacements))]
    public void ARefusedCallIsReportedAndTheValueStaysWhole(string start, int size)
    {
        EveryRefusal(Start(start), CredentialRelease.Writing, vault => vault.Save(Id, Config("v2", size)), Config("v2", size));
        EveryRefusal(Start(start), CredentialRelease.Writing, vault => vault.Remove(Id), after: null);
        EveryRefusal(Start(start), CredentialRelease.Reading, vault => vault.Remove(Id), after: null);
    }

    // A call that is acknowledged and not done: whatever it was, the store says so or it did not matter.
    [Theory]
    [MemberData(nameof(Replacements))]
    public void ALostCallIsReportedOrCostsNothing(string start, int size)
    {
        foreach (var release in Enum.GetValues<CredentialRelease>())
        {
            foreach (var gone in new[] { false, true })
            {
                EveryLoss(Start(start), release, vault => vault.Save(Id, Config("v2", size)), Config("v2", size), gone);
                EveryLoss(Start(start), release, vault => vault.Remove(Id), after: null, gone);
                EveryLoss(Start(start), release, vault => vault.Configs(), Value(Start(start)), gone);
            }
        }
    }

    // A read-back that is refused says nothing about the change, so it is asked for once more.
    [Fact]
    public void AReadBackRefusedOnceIsNoRefusedChange()
    {
        var once = new FakeCredentialManager { RefuseAt = 1 };
        new CheckedCredentialManager(once).Write("target", [1]);
        Assert.Equal([1], once["target"]);

        var erased = once.Copy(new FakeCredentialManager { RefuseAt = 1 });
        new CheckedCredentialManager(erased).Delete("target");
        Assert.Empty(erased.Targets);

        var twice = new FakeCredentialManager { RefuseAt = 1, RefusesOn = true };
        Assert.Throws<CredentialStoreException>(() => new CheckedCredentialManager(twice).Write("target", [1]));
        Assert.Equal([1], twice["target"]);
    }

    // The old format is overwritten in place where there is a value already, so that one can only be put
    // back by the calls that follow: a system that refuses every one of them leaves what a kill does.
    [Theory]
    [MemberData(nameof(Replacements))]
    public void ARefusedWriteOfTheReadingReleaseLeavesTheValueWhole(string start, int size) =>
        EveryRefusal(
            Start(start), CredentialRelease.Reading, vault => vault.Save(Id, Config("v2", size)), Config("v2", size),
            lasting: !start.Contains("old", StringComparison.Ordinal));

    // Between its calls: with no checksum, a blob torn inside one cannot be told from a damaged account.
    [Theory]
    [InlineData(40)]
    [InlineData(5000)]
    [InlineData(9000)]
    public void AKilledAddInTheOldFormatLeavesNoPartOfAnAccount(int size) =>
        EveryKill(
            Start("nothing"), CredentialRelease.Reading, vault => vault.Save(Id, Config("v2", size)), Config("v2", size), [null]);

    // Wherever the allowance ends inside the write, an add leaves no account and a replacement the
    // account it had.
    [Theory]
    [MemberData(nameof(Erasable))]
    public void AWriteThatFindsNoAllowanceLeavesTheValueWhole(string start)
    {
        foreach (var release in Enum.GetValues<CredentialRelease>())
        {
            var before = Start(start);
            var old = Value(before);
            for (var left = 0; left < 13000; left += 500)
            {
                var full = before.Copy();
                full.Allowance = full.StoredBytes + left;
                var refused = Record.Exception(() => Vault(full, release).Save(Id, Config("v2", 9000)));
                full.Allowance = null;
                Assert.True(refused is null or CredentialStoreException, refused?.ToString());
                Assert.Equal(refused is null ? Config("v2", 9000) : old, Value(full));
                GoesOn(full, Value(full));
            }
        }
    }

    [Theory]
    [MemberData(nameof(Erasable))]
    public void AnAccountCanBeErasedWithNoAllowanceLeft(string start)
    {
        foreach (var release in Enum.GetValues<CredentialRelease>())
        {
            var full = Start(start);
            full.Allowance = full.StoredBytes;
            Vault(full, release).Remove(Id);
            Assert.Null(Value(full));
            Assert.DoesNotContain(full.Targets, target => target.Contains(Id, StringComparison.Ordinal));
        }
    }

    // The release without slots reads the value the newer ones read, or nothing: never a token that has
    // been replaced.
    private static void AssertSlotlessReadsTheValueOrNothing(FakeCredentialManager left)
    {
        if (new SlotlessStore(left).Read(Id) is { } read)
        {
            Assert.Equal(Value(left), read);
        }
    }

    private static void EveryKill(
        FakeCredentialManager before, CredentialRelease release, Action<CredentialVault> operation, string? after,
        double?[]? tears = null)
    {
        var old = Value(before);
        var committed = false;
        ForEachKill(before, release, operation, left =>
        {
            var read = Value(left);
            Assert.True(read == old || read == after, $"a third value: {read?[..Math.Min(read.Length, 20)]}");
            AssertSlotlessReadsTheValueOrNothing(left);
            GoesOn(left, read);
        }, left =>
        {
            // Whole kills come in the order of the calls: once the new value is read, it stays.
            var isNew = Value(left) == after && old != after;
            Assert.True(isNew || !committed, "the old value came back");
            committed = isNew;
        }, tears);
        var whole = before.Copy();
        operation(Vault(whole, release));
        Assert.Equal(after, Value(whole));
        GoesOn(whole, after);
    }

    private static void EveryRefusal(
        FakeCredentialManager before, CredentialRelease release, Action<CredentialVault> operation, string? after,
        bool lasting = true)
    {
        var old = Value(before);
        foreach (var refusesOn in lasting ? new[] { false, true } : [false])
        {
            for (var call = 0; ; call++)
            {
                var faulty = before.Copy(new FakeCredentialManager { RefuseAt = call, RefusesOn = refusesOn });
                var done = Record.Exception(() => operation(Vault(faulty, release)));
                Assert.True(done is null or CredentialStoreException, done?.ToString());
                var left = faulty.Copy();
                var read = Value(left);
                Assert.True(read == after || (done is not null && read == old), $"call {call}: reported {done?.Message ?? "done"}");
                GoesOn(left, read);
                if (done is null && !Reached(before, release, operation, call))
                {
                    break;
                }
            }
        }
    }

    private static void EveryLoss(
        FakeCredentialManager before, CredentialRelease release, Action<CredentialVault> operation, string? after, bool gone)
    {
        var old = Value(before);
        for (var call = 0; Reached(before, release, operation, call); call++)
        {
            var faulty = before.Copy(new FakeCredentialManager { LoseAt = call, LosesWhatWasThere = gone });
            var done = Record.Exception(() => operation(Vault(faulty, release)));
            Assert.True(done is null or CredentialStoreException, done?.ToString());
            var left = faulty.Copy();
            var read = Value(left);
            Assert.True(read == after || (done is not null && read == old),
                $"{release}, change {call}: reported {done?.Message ?? "done"}, reads {read?[..Math.Min(read.Length, 20)] ?? "nothing"}");
            Assert.Equal(read is null ? [OtherConfig] : [OtherConfig, read], Reading(left.Copy()).Configs());
            AssertSlotlessReadsTheValueOrNothing(left);
            GoesOn(left, read);
        }
    }

    // Whether the whole operation makes more than `call` calls.
    private static bool Reached(
        FakeCredentialManager before, CredentialRelease release, Action<CredentialVault> operation, int call)
    {
        var counter = new CallCounter(before.Copy());
        operation(Credentials.Vault(counter, release));
        return counter.Calls > call;
    }

    private sealed class CallCounter(ICredentialManager inner) : ICredentialManager
    {
        internal int Calls { get; private set; }

        public byte[]? Read(string target) => Counted(() => inner.Read(target));

        public void Write(string target, byte[] blob) => Counted(() => { inner.Write(target, blob); return 0; });

        public void Delete(string target) => Counted(() => { inner.Delete(target); return 0; });

        public IReadOnlyList<string> List(string prefix) => Counted(() => inner.List(prefix));

        private T Counted<T>(Func<T> call)
        {
            Calls++;
            return call();
        }
    }

    // The next write, erase and launch work on what was left, and the other account is untouched.
    private static void GoesOn(FakeCredentialManager left, string? read)
    {
        foreach (var release in Enum.GetValues<CredentialRelease>())
        {
            var launched = left.Copy();
            var configs = Vault(launched, release).Configs();
            Assert.Equal((read is null ? [OtherConfig] : new[] { read, OtherConfig }).Order(), configs.Order());
            Assert.Equal(read, Value(launched));

            var written = left.Copy();
            Vault(written, release).Save(Id, Config("next", 3000));
            Assert.Equal(new[] { Config("next", 3000), OtherConfig }.Order(), Vault(written, release).Configs().Order());

            var erased = left.Copy();
            Vault(erased, release).Remove(Id);
            Assert.Equal([OtherConfig], Vault(erased, release).Configs());
            Assert.DoesNotContain(erased.Targets, target => target.Contains(Id, StringComparison.Ordinal));
        }
    }

    private static void ForEachKill(
        FakeCredentialManager before, CredentialRelease release, Action<CredentialVault> operation,
        Action<FakeCredentialManager> check, Action<FakeCredentialManager>? inOrder = null, double?[]? tears = null)
    {
        foreach (var torn in tears ?? Tears)
        {
            for (var call = 0; ; call++)
            {
                var faulty = before.Copy(new FakeCredentialManager { KillAt = call, Torn = torn });
                if (Record.Exception(() => operation(Vault(faulty, release))) is not { } killed)
                {
                    break;
                }
                Assert.IsType<KilledException>(killed);
                check(faulty.Copy());
                if (torn is null)
                {
                    inOrder?.Invoke(faulty.Copy());
                }
            }
        }
    }

    private static FakeCredentialManager Start(string name)
    {
        var stored = new FakeCredentialManager();
        Writing(stored).Save(Other, OtherConfig);
        Starts[name](stored);
        return stored;
    }

    private static void Saved(FakeCredentialManager stored, params string[] configs)
    {
        foreach (var config in configs)
        {
            Writing(stored).Save(Id, config);
        }
    }

    // An account whose migration was killed after its copy was committed.
    private static void Copied(FakeCredentialManager stored, string config)
    {
        new SlotlessStore(stored).Save(Id, config);
        stored.CannotDelete = target => target == $"{Prefix}account:{Id}";
        Writing(stored).Configs();
        stored.CannotDelete = _ => false;
    }

    /// <summary>What a launch reads for the account, without changing what is stored.</summary>
    private static string? Value(FakeCredentialManager stored)
    {
        var configs = Reading(stored.Copy()).Configs();
        Assert.Contains(OtherConfig, configs);
        return configs.SingleOrDefault(config => config != OtherConfig);
    }

    private static CredentialVault Writing(FakeCredentialManager stored) => Vault(stored, CredentialRelease.Writing);

    private static CredentialVault Reading(FakeCredentialManager stored) => Vault(stored, CredentialRelease.Reading);
}
