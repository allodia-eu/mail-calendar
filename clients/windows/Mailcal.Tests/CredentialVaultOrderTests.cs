// The whole list of accounts and its order (docs/credential-record.md, sections 3 and 4): through a kill at
// every write a launch, an added, a renewed and a removed account make, and back and forth between the
// releases. The index takes two chunks here, so a kill lands inside its writes too.

using System.Text.Json;
using Allodia.Mailcal.Services;
using Xunit;
using static Allodia.Mailcal.Tests.Credentials;

namespace Allodia.Mailcal.Tests;

public sealed class CredentialVaultOrderTests
{
    // Not in alphabetical order, which is what a lost index leaves.
    private static readonly string A = Long("zoe"), B = Long("bob"), C = Long("ann"), D = Long("cas");
    private static readonly string[] Three = [Config("a1", 3000), Config("b1", 3000), Config("c1", 3000)];
    private static readonly double?[] Tears = [null, 0, 0.02, 0.6, 0.99];

    private readonly FakeCredentialManager _stored = new();

    private SlotlessStore Slotless => new(_stored);

    private CredentialVault Reading => Vault(_stored, CredentialRelease.Reading);

    private CredentialVault Writing => Vault(_stored, CredentialRelease.Writing);

    private static string Long(string name) => $"{name}{new string('.', 900)}@example.org@host";

    public static TheoryData<string, string> Operations()
    {
        var data = new TheoryData<string, string>();
        foreach (var start in new[] { "old", "one left old", "slots" })
        {
            foreach (var operation in new[] { "launch", "add", "renew", "remove" })
            {
                data.Add(start, operation);
            }
        }
        return data;
    }

    [Theory]
    [MemberData(nameof(Operations))]
    public void AKillLeavesTheWholeListBeforeOrAfterIt(string start, string operation)
    {
        Start(start);
        (Action<CredentialVault> run, string[] after) = operation switch
        {
            "launch" => (vault => vault.Configs(), Three),
            "add" => (vault => vault.Save(D, Config("d1", 3000)), [.. Three, Config("d1", 3000)]),
            "renew" => (vault => vault.Save(B, Config("b2", 5000)), [Three[0], Config("b2", 5000), Three[2]]),
            _ => ((Action<CredentialVault>)(vault => vault.Remove(B)), new[] { Three[0], Three[2] }),
        };
        foreach (var torn in Tears)
        {
            for (var call = 0; ; call++)
            {
                var left = _stored.Copy(new FakeCredentialManager { KillAt = call, Torn = torn });
                var killed = Record.Exception(() => run(Vault(left, CredentialRelease.Writing)));
                var listed = Listed(left);
                if (torn is null)
                {
                    AssertTheOldIndexNamesEveryOldEntry(left);
                }
                if (killed is null)
                {
                    Assert.Equal(after, listed);
                    break;
                }
                Assert.IsType<KilledException>(killed);
                Assert.True(listed.SequenceEqual(Three) || listed.SequenceEqual(after),
                    $"killed at {call}, torn {torn}: {string.Join(", ", listed.Select(config => config.Split('\n')[0]))}");
            }
        }
    }

    // What both releases list, twice, since a launch changes what is stored; and at each point a release
    // without slots lists some of the same, in that order: never a token that was replaced.
    private static string[] Listed(FakeCredentialManager left)
    {
        var listed = Vault(left.Copy(), CredentialRelease.Reading).Configs();
        foreach (var release in Enum.GetValues<CredentialRelease>())
        {
            var stored = left.Copy();
            Assert.Equal(listed.Where(new SlotlessStore(stored).Configs().Contains), new SlotlessStore(stored).Configs());
            Assert.Equal(listed, Vault(stored, release).Configs());
            Assert.Equal(listed, Vault(stored, release).Configs());
        }
        return listed;
    }

    // A release without slots finds an account there only. An index left between two of its chunks names
    // none, and with no account at all that release clears nothing. Not asked of a chunk torn inside: the
    // old format has no checksum, and a part of the new list can run on into the rest of the old one.
    private static void AssertTheOldIndexNamesEveryOldEntry(FakeCredentialManager stored)
    {
        var withOldEntry = new[] { A, B, C, D }.Where(id => stored.Targets.Contains($"{Prefix}account:{id}")).ToHashSet();
        try
        {
            var index = new OldCredentialEntries(stored).Read($"{Prefix}account-index");
            Assert.Subset(index is null ? new HashSet<string>() : JsonSerializer.Deserialize<HashSet<string>>(index)!, withOldEntry);
        }
        catch (JsonException)
        {
        }
    }

    private void Start(string start)
    {
        Slotless.Save(A, Three[0]);
        Slotless.Save(B, Three[1]);
        Slotless.Save(C, Three[2]);
        if (start != "old")
        {
            _stored.CannotDelete = target => start == "one left old" && target == $"{Prefix}account:{C}";
            Writing.Configs();
            _stored.CannotDelete = _ => false;
        }
    }

    [Fact]
    public void ASignInRenewedInEitherReleaseIsTheOneTheOtherPresents()
    {
        Start("old");
        Assert.Equal(Three, Writing.Configs());
        Writing.Save(B, Config("b2", 5000));
        Writing.Save(D, Config("d1"));

        Assert.Equal([Three[0], Config("b2", 5000), Three[2], Config("d1")], Reading.Configs());
        Reading.Save(B, Config("b3", 3000));
        Assert.Equal([Three[0], Config("b3", 3000), Three[2], Config("d1")], Reading.Configs());

        Assert.Equal([Three[0], Config("b3", 3000), Three[2], Config("d1")], Writing.Configs());
        Writing.Save(B, Config("b4", 3000));
        Assert.Equal([Three[0], Config("b4", 3000), Three[2], Config("d1")], Reading.Configs());
        Assert.Empty(Slotless.Configs());
    }

    [Fact]
    public void AReleaseWithoutSlotsSeesOnlyWhatIsAddedInItAndCostsNoOtherAccount()
    {
        Start("slots");
        Writing.Save(B, Config("b2"));
        Assert.All(_stored.Targets, target => Assert.StartsWith(Prefix + "record", target, StringComparison.Ordinal));
        Assert.Empty(Slotless.Configs());

        Slotless.Save(D, Config("d1"));
        Slotless.Save(B, Config("b9"));
        Assert.Equal([Config("d1"), Config("b9")], Slotless.Configs());

        Assert.Equal([Three[0], Config("b9"), Three[2], Config("d1")], Writing.Configs());
        Assert.Empty(Slotless.Configs());
    }
}
