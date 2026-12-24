// What a launch makes of the stored accounts (docs/credential-record.md, sections 3 and 4): when there is
// nothing to open and why, and what it leaves for a release without slots.

using System.Text;
using System.Text.Json;
using Allodia.Mailcal.Services;
using Xunit;
using static Allodia.Mailcal.Tests.Credentials;

namespace Allodia.Mailcal.Tests;

public sealed class CredentialVaultLaunchTests
{
    private const string A = "zoe@example.org@host";
    private const string B = "bob@example.org@host";
    private const string C = "ann@example.org@host";
    private static readonly string[] Three = [Config("a"), Config("b"), Config("c")];

    private readonly FakeCredentialManager _stored = new();

    private SlotlessStore Slotless => new(_stored);

    private CredentialVault Reading => Vault(_stored, CredentialRelease.Reading);

    private CredentialVault Writing => Vault(_stored, CredentialRelease.Writing);

    private static string Old(string id) => $"{Prefix}account:{id}";

    private void ThreeOldAccounts()
    {
        Slotless.Save(A, Three[0]);
        Slotless.Save(B, Three[1]);
        Slotless.Save(C, Three[2]);
    }

    // --- What a launch does with it ---

    [Fact]
    public void ARefusedMailAccountWithNoneBesideItStopsTheLaunch()
    {
        Slotless.Save(A, Config("a1"));
        Slotless.Save(Reserved, Config(Reserved));
        _stored.CannotRead = target => target == Old(A);
        Assert.Throws<CredentialStoreException>(() => Reading.Configs());

        _stored.CannotRead = _ => false;
        Assert.Equal([Config("a1"), Config(Reserved)], Reading.Configs());
    }

    [Fact]
    public void ARefusedEntryThatIsNoMailAccountIsAFirstRun()
    {
        Slotless.Save(Reserved, Config(Reserved));
        _stored.CannotRead = target => target == Old(Reserved);

        var configs = Reading.Configs();

        Assert.Equal([""], configs);
        Assert.True(CredentialVault.HoldsNoMailAccount(configs, IsReserved));
    }

    [Fact]
    public void AMailAccountBesideARefusedEntryIsNoFirstRun()
    {
        Slotless.Save(A, Config("a1"));
        Slotless.Save(Reserved, Config(Reserved));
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

    // --- What a release without slots finds ---

    [Theory]
    [InlineData("missing")]
    [InlineData("not JSON")]
    [InlineData("one id short")]
    public void ALaunchRepairsTheIndexAReleaseWithoutSlotsReads(string damage)
    {
        ThreeOldAccounts();
        var all = Slotless.Configs();
        var index = Prefix + "account-index";
        switch (damage)
        {
            case "missing": _stored.Drop(index); break;
            case "not JSON": _stored[index] = "{"u8.ToArray(); break;
            default: _stored[index] = JsonSerializer.SerializeToUtf8Bytes(new[] { A, C }); break;
        }
        Assert.NotEqual(all.Order(), Slotless.Configs().Order());

        Reading.Configs();

        Assert.Equal(all.Order(), Slotless.Configs().Order());
    }

    [Fact]
    public void AnIndexThatWouldNotBeReadIsNotReplacedAtLaunch()
    {
        ThreeOldAccounts();
        var before = _stored[Prefix + "account-index"];
        _stored.CannotRead = target => target == Prefix + "account-index";
        Reading.Configs();
        Assert.Same(before, _stored[Prefix + "account-index"]);
    }

    // Refused once, whenever in the launch, and read the next time: the order it holds stands.
    [Theory]
    [InlineData("account-index", CredentialRelease.Reading)]
    [InlineData("record-index:a:0", CredentialRelease.Reading)]
    [InlineData("record-index:a:0", CredentialRelease.Writing)]
    public void ARefusalThatPassesCostsNoOrder(string index, object release)
    {
        ThreeOldAccounts();
        if (index != "account-index")
        {
            Writing.Configs();
        }
        for (var refused = 1; refused <= 6; refused++)
        {
            var reads = 0;
            var stored = _stored.Copy();
            stored.CannotRead = target => target == Prefix + index && ++reads == refused;
            Vault(stored, (CredentialRelease)release).Configs();

            stored.CannotRead = _ => false;
            Assert.Equal(Three, Vault(stored, (CredentialRelease)release).Configs());
        }
    }

    // An add of a release without slots that was killed, or refused, between two chunks.
    [Fact]
    public void AnAddAReleaseWithoutSlotsAbandonedIsNoAccount()
    {
        Slotless.Save(A, Config("a1"));
        _stored[Old("new@host")] = System.Text.Encoding.UTF8.GetBytes(Config("n1", 5000))[..2048];

        Assert.Equal([Config("a1")], Reading.Configs());

        // Nor once the writing release has moved the account and the old index is gone.
        Assert.Equal([Config("a1")], Vault(_stored.Copy(), CredentialRelease.Writing).Configs());
        var moved = _stored.Copy();
        Vault(moved, CredentialRelease.Writing).Configs();
        Assert.Equal([Config("a1")], Vault(moved, CredentialRelease.Writing).Configs());
        Assert.Equal([Config("a1")], Vault(moved, CredentialRelease.Reading).Configs());

        Reading.Save("new@host", Config("n2", 5000));
        Assert.Equal([Config("a1"), Config("n2", 5000)], Reading.Configs());
        Assert.Equal([Config("a1"), Config("n2", 5000)], Slotless.Configs());
    }

    // Any sign that it was an account, and it is one: named by the index, whole, or with no index to ask.
    [Theory]
    [InlineData("named")]
    [InlineData("whole")]
    [InlineData("no index")]
    public void AnAccountIsNeverTakenForAnAbandonedAdd(string sign)
    {
        Slotless.Save(A, Config("a1"));
        Slotless.Save(B, Config("b1", 5000));
        var index = Prefix + "account-index";
        if (sign != "whole")
        {
            _stored.Drop(Old(B) + ":1");
        }
        if (sign == "whole")
        {
            _stored[index] = JsonSerializer.SerializeToUtf8Bytes(new[] { A });
        }
        if (sign == "no index")
        {
            _stored.Drop(index);
        }
        Assert.Equal(2, Reading.Configs().Length);
    }

    // --- An only account that cannot be read ---

    [Theory]
    [InlineData("slot")]
    [InlineData("old entry")]
    public void ADamagedOnlyAccountIsHandedOnEmptyAndASignInReplacesIt(string where)
    {
        if (where == "slot")
        {
            Put(A, "not a record");
        }
        else
        {
            Slotless.Save(A, Unreadable);
        }
        var configs = Reading.Configs();
        Assert.Equal([""], configs);
        Assert.True(CredentialVault.HoldsNoMailAccount(configs, IsReserved));

        Reading.Save(A, Config("a2"));
        Assert.Equal([Config("a2")], Reading.Configs());
    }

    // An update opens what a newer release stored, so it is said before anything damaged beside it. A
    // refusal is said before both: what it hides may be neither.
    [Theory]
    [InlineData("record")]
    [InlineData("slot layout")]
    public void AnOnlyAccountOfANewerReleaseAsksForAnUpdate(string which)
    {
        if (which == "record")
        {
            Put(A, """{"v":2}""");
        }
        else
        {
            _stored[$"{Prefix}record:a:0:{A}"] = "CRS2"u8.ToArray();
        }
        Assert.Throws<NewerAccountsException>(() => Reading.Configs());

        Slotless.Save(B, Unreadable);
        Assert.Throws<NewerAccountsException>(() => Reading.Configs());

        Slotless.Save(C, Config("c"));
        _stored.CannotRead = target => target == Old(C);
        Assert.Throws<CredentialStoreException>(() => Reading.Configs());

        _stored.CannotRead = _ => false;
        Assert.Equal(["", "", Config("c")], Reading.Configs().Order());
    }

    private void Put(string id, string record)
    {
        var slots = new CredentialSlots(_stored);
        var names = new CredentialSlotNames($"{Prefix}record:", $":{id}");
        slots.Write(names, Encoding.UTF8.GetBytes(record), CredentialSlots.NoneSuperseded, slots.Read(names));
    }
}
