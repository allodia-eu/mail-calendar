// The stored accounts (docs/credential-record.md, sections 3 and 4): which are listed and in what
// order, whatever state the indexes are in; what each release writes where; and what somebody who
// goes back a release finds.

using System.Text;
using System.Text.Json;
using Allodia.Mailcal.Services;
using Xunit;
using static Allodia.Mailcal.Tests.Credentials;

namespace Allodia.Mailcal.Tests;

public sealed class CredentialVaultTests
{
    private const string A = "zoe@example.org@host";
    private const string B = "bob@example.org@host";
    private const string C = "ann@example.org@host";
    private static readonly string[] Three = [Config("a"), Config("b"), Config("c")];

    private readonly FakeCredentialManager _stored = new();

    private TodaysStore Today => new(_stored);

    private CredentialVault Reading => Vault(_stored, CredentialRelease.Reading);

    private CredentialVault Writing => Vault(_stored, CredentialRelease.Writing);

    private static string Old(string id) => $"{Prefix}account:{id}";

    private void ThreeOldAccounts()
    {
        Today.Save(A, Three[0]);
        Today.Save(B, Three[1]);
        Today.Save(C, Three[2]);
    }

    [Fact]
    public void AnEmptyStoreHoldsNoAccount()
    {
        Assert.Empty(Reading.Configs());
        Reading.Remove(A);
        Assert.Empty(_stored.Targets);
        Assert.Empty(Writing.Configs());
    }

    // --- The index ---

    [Theory]
    [InlineData("torn")]
    [InlineData("missing")]
    [InlineData("not JSON")]
    [InlineData("one id short")]
    [InlineData("refused")]
    public void TheOldIndexCostsNoAccount(string fault)
    {
        ThreeOldAccounts();
        var index = Prefix + "account-index";
        switch (fault)
        {
            case "torn": _stored[index] = _stored[index][..^5]; break;
            case "missing": _stored.Drop(index); break;
            case "not JSON": _stored[index] = "{"u8.ToArray(); break;
            case "one id short": _stored[index] = JsonSerializer.SerializeToUtf8Bytes(new[] { A, C }); break;
            default: _stored.CannotRead = target => target == index; break;
        }

        Assert.Equal(Three.Order(), Reading.Configs().Order());
        Reading.Save("new", Config("new"));
        Assert.Equal(Three.Append(Config("new")).Order(), Reading.Configs().Order());
        _stored.CannotRead = _ => false;
        Assert.Equal(Three.Append(Config("new")).Order(), Today.Configs().Order());
    }

    [Theory]
    [InlineData("torn")]
    [InlineData("missing")]
    [InlineData("not JSON")]
    [InlineData("newer")]
    public void TheNewIndexCostsNoAccount(string fault)
    {
        ThreeOldAccounts();
        Assert.Equal(Three, Writing.Configs());
        var first = $"{Prefix}record-index:a:0";
        switch (fault)
        {
            case "torn": _stored[first] = _stored[first][..^1]; break;
            case "missing": _stored.Drop(first); break;
            case "newer": _stored[first] = "CRS2"u8.ToArray(); break;
            default:
                _stored[first] = CredentialChunk.Encode("{"u8.ToArray(), 9, CredentialSlots.NoneSuperseded)[0];
                break;
        }

        foreach (var release in Enum.GetValues<CredentialRelease>())
        {
            var stored = _stored.Copy();
            Assert.Equal(Three.Order(), Vault(stored, release).Configs().Order());
            Vault(stored, release).Save("new", Config("new"));
            Assert.Equal(Three.Append(Config("new")).Order(), Vault(stored, release).Configs().Order());
        }
        Assert.Equal(fault == "newer", _stored.Targets.Contains(first) && _stored[first].Length == 4);
    }

    [Fact]
    public void AccountsAreInTheOrderTheyWereAdded()
    {
        ThreeOldAccounts();
        Assert.Equal(Three, Reading.Configs());
        Reading.Save(B, Config("b2"));
        Assert.Equal([Three[0], Config("b2"), Three[2]], Reading.Configs());
        Assert.Equal([Three[0], Config("b2"), Three[2]], Writing.Configs());
        Writing.Save("aa", Config("last"));
        Assert.Equal([Three[0], Config("b2"), Three[2], Config("last")], Writing.Configs());
    }

    [Fact]
    public void AListingThatFailsIsAnErrorAndWritesNoIndex()
    {
        ThreeOldAccounts();
        _stored.CannotList = true;
        var before = _stored[Prefix + "account-index"];
        Assert.Throws<CredentialStoreException>(() => Reading.Configs());
        Reading.Save("new", Config("new"));
        Assert.Same(before, _stored[Prefix + "account-index"]);
        _stored.CannotList = false;
        Assert.Equal([.. Three, Config("new")], Reading.Configs());
    }

    [Fact]
    public void TheOldIndexLivesAsLongAsTheLastOldEntry()
    {
        // The core cannot read it, so it is never copied.
        Today.Save(A, Unreadable);
        Writing.Save(B, Config("b"));
        Assert.Equal([Unreadable, Config("b")], Writing.Configs());
        Assert.Equal([Unreadable], Today.Configs());
        Assert.Contains(Prefix + "account-index", _stored.Targets);

        Writing.Remove(A);
        Assert.DoesNotContain(Prefix + "account-index", _stored.Targets);
        Assert.Equal([Config("b")], Writing.Configs());
    }

    // --- What each release writes where ---

    [Fact]
    public void TheReadingReleaseKeepsWritingWhatTodaysReleaseReads()
    {
        ThreeOldAccounts();
        Reading.Configs();
        Reading.Save(B, Config("b2", 5000));
        Reading.Save("new", Config("new", 5000));
        Reading.Remove(C);

        Assert.DoesNotContain(_stored.Targets, target => target.Contains("record", StringComparison.Ordinal));
        string[] expected = [Three[0], Config("b2", 5000), Config("new", 5000)];
        Assert.Equal(expected, Today.Configs());
        Assert.Equal(expected, Reading.Configs());
    }

    [Fact]
    public void TheWritingReleaseMovesEveryAccountAndLeavesNothingOld()
    {
        Today.Save(A, Config("a", 9000));
        Today.Save(B, Three[1]);
        Assert.Equal([Config("a", 9000), Three[1]], Writing.Configs());
        Assert.All(_stored.Targets, target => Assert.StartsWith(Prefix + "record", target, StringComparison.Ordinal));
        Assert.Empty(Today.Configs());
    }

    [Fact]
    public void AnUnreadableOldEntryStaysUntilANewSignInTakesItsPlace()
    {
        Today.Save(A, Unreadable);
        Assert.Equal([Unreadable], Writing.Configs());
        Assert.Contains(Old(A), _stored.Targets);
        Writing.Save(A, Config("fresh"));
        Assert.DoesNotContain(Old(A), _stored.Targets);
        Assert.Equal([Config("fresh")], Writing.Configs());
    }

    [Fact]
    public void AnOldEntryThatCannotBeDeletedStaysTheValueUntilALaterLaunch()
    {
        Today.Save(A, Config("a1", 5000));
        _stored.CannotDelete = target => target == Old(A);

        Assert.Equal([Config("a1", 5000)], Writing.Configs());
        Assert.Contains(Old(A) + ":2", _stored.Targets);
        Assert.Throws<CredentialStoreException>(() => Writing.Remove(A));
        Assert.Equal([Config("a1", 5000)], Writing.Configs());

        Writing.Save(A, Config("a2", 5000));
        Assert.Equal(Config("a2", 5000), Today.Read(A));
        Assert.Equal([Config("a2", 5000)], Writing.Configs());

        _stored.CannotDelete = _ => false;
        Assert.Equal([Config("a2", 5000)], Writing.Configs());
        Assert.Null(Today.Read(A));
        Assert.DoesNotContain(_stored.Targets, target => target.StartsWith(Old(A), StringComparison.Ordinal));
    }

    [Fact]
    public void AnEraseThatCannotDeleteTheEarlierSlotKeepsTheEmptyValue()
    {
        Writing.Save(A, Config("a1", 5000));
        _stored.CannotDelete = target => target == $"{Prefix}record:a:0:{A}";
        Writing.Remove(A);
        Assert.Contains($"{Prefix}record:b:0:{A}", _stored.Targets);

        foreach (var release in Enum.GetValues<CredentialRelease>())
        {
            var stored = _stored.Copy();
            stored.CannotDelete = _stored.CannotDelete;
            Assert.Empty(Vault(stored, release).Configs());
            Vault(stored, release).Save(A, Config("again", 5000));
            Assert.Equal([Config("again", 5000)], Vault(stored, release).Configs());
        }

        _stored.CannotDelete = _ => false;
        Assert.Empty(Reading.Configs());
        Assert.DoesNotContain(_stored.Targets, target => target.EndsWith(A, StringComparison.Ordinal));
    }

    [Fact]
    public void ChunksADeletedEntryLeftBehindGoWithTheNextListing()
    {
        Today.Save(A, Config("a", 9000));
        _stored.CannotDelete = target => target == Old(A) + ":4";
        Writing.Configs();
        Assert.Equal([Old(A) + ":4"], _stored.Targets.Where(target => target.StartsWith(Old(A), StringComparison.Ordinal)));
        _stored.CannotDelete = _ => false;
        Assert.Equal([Config("a", 9000)], Writing.Configs());
        Assert.DoesNotContain(_stored.Targets, target => target.StartsWith(Old(A), StringComparison.Ordinal));
    }

    // --- Going back ---

    [Fact]
    public void BackFromWritingToReading()
    {
        Today.Save(A, Config("a1"));
        Writing.Configs();
        Writing.Save(A, Config("a2"));

        Assert.Equal([Config("a2")], Reading.Configs());
        Reading.Save(A, Config("a3"));
        Assert.Null(Today.Read(A));
        Reading.Save(B, Config("b"));
        Assert.Equal(Config("b"), Today.Read(B));
        Assert.Equal([Config("b")], Today.Configs());
        Assert.Equal([Config("a3"), Config("b")], Reading.Configs());
        Assert.Contains(B, Encoding.UTF8.GetString(new CredentialSlots(_stored).Read(new($"{Prefix}record-index:", "")).Payload!), StringComparison.Ordinal);
        Assert.Equal([Config("a3"), Config("b")], Writing.Configs());
    }

    [Fact]
    public void BackFromReadingToTodaysRelease()
    {
        ThreeOldAccounts();
        Reading.Configs();
        Reading.Save("new", Config("new"));
        Reading.Save(A, Config("a2"));
        Assert.Equal([Config("a2"), Three[1], Three[2], Config("new")], Today.Configs());
    }

    [Fact]
    public void BackFromWritingToTodaysReleaseShowsNoReplacedToken()
    {
        Today.Save(A, Config("a1"));
        Writing.Configs();
        Writing.Save(A, Config("a2"));
        Assert.Empty(Today.Configs());
        Assert.Null(Today.Read(A));
        Assert.Equal([Config("a2")], Writing.Configs());
    }

    [Theory]
    [InlineData("a9")]
    [InlineData("a1")]
    public void AnAccountAddedAgainInTodaysReleaseIsTheValue(string token)
    {
        // "a1" is the entry the slot was copied from: a password account signed in to again.
        Today.Save(A, Config("a1"));
        Writing.Configs();
        Today.Save(A, Config(token));
        Assert.Equal([Config(token)], Vault(_stored.Copy(), CredentialRelease.Reading).Configs());
        Assert.Equal([Config(token)], Writing.Configs());
        Assert.Null(Today.Read(A));
    }

    [Fact]
    public void AnAccountRemovedAgainInTodaysReleaseReturnsAndCanBeRemoved()
    {
        Today.Save(A, Config("a1"));
        Writing.Configs();
        Today.Save(A, Config("a9"));
        Today.Remove(A);
        Assert.Equal([Config("a1")], Reading.Configs());
        Reading.Remove(A);
        Assert.Empty(Reading.Configs());
    }

    // --- What cannot be read ---

    [Fact]
    public void AnAccountThatCannotBeReadIsHandedOnEmptyAndKept()
    {
        ThreeOldAccounts();
        Writing.Configs();
        Put(A, """{"v":2,"generation":1}""");
        Put(B, "not a record");
        _stored[$"{Prefix}record:a:0:{C}"] = "CRS2 whatever comes"u8.ToArray();
        Today.Save("d", Config("d", 5000));
        _stored.CannotRead = target => target == Old("d") + ":1";
        var before = _stored.Targets.ToDictionary(target => target, target => _stored[target]);
        // One that can be read, without which there would be nothing to open.
        Today.Save("e", Config("e"));

        foreach (var release in Enum.GetValues<CredentialRelease>())
        {
            Assert.Equal(["", "", "", "", Config("e")], Vault(_stored, release).Configs());
        }
        Assert.All(before.Where(it => !it.Key.Contains("index", StringComparison.Ordinal)), it => Assert.Equal(it.Value, _stored[it.Key]));
        Assert.Throws<CredentialStoreException>(() => Reading.Save(A, Config("a2")));
        Assert.Throws<CredentialStoreException>(() => Reading.Save(C, Config("c2")));
        Assert.Throws<CredentialStoreException>(() => Reading.Remove(C));

        // A record that is newer or unreadable can still be erased, and an unreadable one replaced.
        Reading.Remove(A);
        Reading.Save(B, Config("b2"));
        Assert.Equal([Config("b2"), "", "", Config("e")], Reading.Configs());
    }

    private void Put(string id, string record)
    {
        var slots = new CredentialSlots(_stored);
        var names = new CredentialSlotNames($"{Prefix}record:", $":{id}");
        slots.Write(names, Encoding.UTF8.GetBytes(record), CredentialSlots.NoneSuperseded, slots.Read(names));
    }

    // --- Names ---

    [Fact]
    public void AnIdThatEndsInAPortIsNoChunk()
    {
        string[] ids = ["me@host:8080", "me@host:443", "me@other:1"];
        foreach (var id in ids)
        {
            Today.Save(id, Config(id, 5000));
        }
        string[] expected = [.. ids.Select(id => Config(id, 5000))];
        Assert.Equal(expected, Reading.Configs());
        Assert.Equal(expected, Writing.Configs());
        Assert.Equal(expected, Reading.Configs());
        Assert.All(_stored.Targets, target => Assert.StartsWith(Prefix + "record", target, StringComparison.Ordinal));
        Writing.Remove(ids[2]);
        Assert.Equal(expected[..2], Writing.Configs());
    }

    [Fact]
    public void AnUnreadableOldIndexDeletesNothingThatMayBeAnAccount()
    {
        Today.Save("me@host:1", Config("port one"));
        Writing.Save("me@host", Config("no port"));
        _stored[Prefix + "account-index"] = "["u8.ToArray();
        var before = _stored.Targets.Contains(Old("me@host:1"));
        Reading.Configs();
        Assert.Equal(before, _stored.Targets.Contains(Old("me@host:1")));
    }

    [Fact]
    public void AnIdIsFoundWhateverItsCase()
    {
        Writing.Save("Me@Example.org@host", Config("a1"));
        Writing.Save("me@example.org@host", Config("a2"));
        Assert.Equal([Config("a2")], Writing.Configs());
    }

    // --- What a launch does with it ---

    [Fact]
    public void ARefusedMailAccountWithNoneBesideItStopsTheLaunch()
    {
        Today.Save(A, Config("a1"));
        Today.Save(Reserved, Config(Reserved));
        _stored.CannotRead = target => target == Old(A);
        Assert.Throws<CredentialStoreException>(() => Reading.Configs());

        _stored.CannotRead = _ => false;
        Assert.Equal([Config("a1"), Config(Reserved)], Reading.Configs());
    }

    [Fact]
    public void ARefusedEntryThatIsNoMailAccountIsAFirstRun()
    {
        Today.Save(Reserved, Config(Reserved));
        _stored.CannotRead = target => target == Old(Reserved);

        var configs = Reading.Configs();

        Assert.Equal([""], configs);
        Assert.True(CredentialVault.HoldsNoMailAccount(configs, IsReserved));
    }

    [Fact]
    public void AMailAccountBesideARefusedEntryIsNoFirstRun()
    {
        Today.Save(A, Config("a1"));
        Today.Save(Reserved, Config(Reserved));
        _stored.CannotRead = target => target == Old(Reserved);
        Assert.False(CredentialVault.HoldsNoMailAccount(Reading.Configs(), IsReserved));
    }

    [Fact]
    public void ARefusedIndexAloneIsAFirstRun()
    {
        _stored[Prefix + "account-index"] = "[]"u8.ToArray();
        _stored.CannotRead = target => target == Prefix + "account-index";
        Assert.Empty(Reading.Configs());
    }
}
