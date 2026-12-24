// What the credential store's tests share: Credential Manager in memory, which can stop at, tear or
// refuse any call, simple stand-ins for the core's conversions, and the store of the release that
// knows no slots.

using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Allodia.Mailcal.Services;
using Xunit;

namespace Allodia.Mailcal.Tests;

/// <summary>The process was killed. Nothing in the store may catch it.</summary>
internal sealed class KilledException : Exception;

/// <summary>Credential Manager in memory, by target name without case.</summary>
internal sealed class FakeCredentialManager : ICredentialManager
{
    private readonly SortedDictionary<string, byte[]> _stored = new(StringComparer.OrdinalIgnoreCase);
    private int _changes;
    private int _calls;

    /// <summary>Stops at this write or delete, counted from 0.</summary>
    internal int? KillAt { get; init; }

    /// <summary>With <see cref="KillAt"/>: that write lands cut to this share of its blob.</summary>
    internal double? Torn { get; init; }

    /// <summary>Refuses this call, counted from 0 over reads and lists too.</summary>
    internal int? RefuseAt { get; init; }

    /// <summary>With <see cref="RefuseAt"/>: refuses every call from there on.</summary>
    internal bool RefusesOn { get; init; }

    /// <summary>Answers that this write or delete was done, counted from 0 as <see cref="KillAt"/> is, and does
    /// nothing. Credential Manager can, where several processes write at once.</summary>
    internal int? LoseAt { get; init; }

    /// <summary>With <see cref="LoseAt"/>: that write leaves nothing under its target, not what was there.</summary>
    internal bool LosesWhatWasThere { get; init; }

    internal Func<string, bool> CannotDelete { get; set; } = _ => false;
    internal Func<string, bool> CannotRead { get; set; } = _ => false;
    internal bool CannotList { get; set; }

    /// <summary>The user's allowance in bytes: a write that would pass it is refused, as Credential Manager
    /// does, and one that takes no more than what it replaces is not.</summary>
    internal int? Allowance { get; set; }

    internal int StoredBytes => _stored.Values.Sum(blob => blob.Length);

    internal IReadOnlyCollection<string> Targets => _stored.Keys;

    /// <summary>The same credentials, with nothing wrong unless <paramref name="faulty"/> says so.</summary>
    internal FakeCredentialManager Copy(FakeCredentialManager? faulty = null)
    {
        var copy = faulty ?? new FakeCredentialManager();
        foreach (var (target, blob) in _stored)
        {
            copy._stored[target] = blob;
        }
        return copy;
    }

    internal byte[] this[string target]
    {
        get => _stored[target];
        set => _stored[target] = value;
    }

    internal void Drop(string target) => Assert.True(_stored.Remove(target), $"{target} was not there");

    public byte[]? Read(string target)
    {
        Call(CannotRead(target));
        return _stored.GetValueOrDefault(target);
    }

    public void Write(string target, byte[] blob)
    {
        Call(false);
        Assert.InRange(blob.Length, 0, 2560);
        var grows = blob.Length - (_stored.GetValueOrDefault(target)?.Length ?? 0);
        if (grows > 0 && StoredBytes + grows > Allowance)
        {
            throw new CredentialStoreException("no allowance left");
        }
        var change = _changes++;
        if (change == LoseAt)
        {
            if (LosesWhatWasThere)
            {
                _stored.Remove(target);
            }
            return;
        }
        if (change == KillAt)
        {
            if (Torn is { } share)
            {
                _stored[target] = blob[..(int)(blob.Length * share)];
            }
            throw new KilledException();
        }
        _stored[target] = blob;
    }

    public void Delete(string target)
    {
        Call(CannotDelete(target));
        var change = _changes++;
        if (change == LoseAt)
        {
            return;
        }
        if (change == KillAt)
        {
            throw new KilledException();
        }
        _stored.Remove(target);
    }

    public IReadOnlyList<string> List(string prefix)
    {
        Call(CannotList);
        return [.. _stored.Keys.Where(target => target.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))];
    }

    private void Call(bool refused)
    {
        var call = _calls++;
        if (refused || call == RefuseAt || (RefusesOn && call > RefuseAt))
        {
            throw new CredentialStoreException("refused by the test");
        }
    }
}

internal sealed class NoLock : ICredentialStoreLock, IDisposable
{
    public IDisposable Enter() => this;

    public void Dispose()
    {
    }
}

internal static class Credentials
{
    internal const string Prefix = "app:";

    internal static CredentialVault Vault(
        ICredentialManager manager, CredentialRelease release, ICredentialStoreLock? storeLock = null, string prefix = Prefix) =>
        new(manager, storeLock ?? new NoLock(), new(ToRecord, ToConfig, _ => "acct", IsReserved, IsReserved, IsReadable), release, prefix);

    /// <summary>The id of an entry that is not a mail account. Its document starts with it too.</summary>
    internal const string Reserved = "reserved";

    internal static bool IsReserved(string idOrConfig) => idOrConfig.StartsWith(Reserved, StringComparison.Ordinal);

    /// <summary>An account's document: its token on the first line, then <paramref name="size"/> bytes and
    /// a mark without which the core cannot read it, so a document that was cut short cannot be.</summary>
    internal static string Config(string token, int size = 40) => $"{token}\n{new string('x', size)}.";

    internal static bool IsReadable(string config) => !config.StartsWith('!') && config.EndsWith('.');

    /// <summary>A document the core cannot read.</summary>
    internal const string Unreadable = "!not a config";

    // The core's writing rules as far as this store can tell them apart: a changed token raises the
    // generation, a newer record is not replaced, an unreadable document makes no record.
    internal static byte[] ToRecord(string config, byte[]? current)
    {
        if (config.StartsWith('!'))
        {
            throw new CredentialStoreException("no document");
        }
        var stored = current is null ? null : Parse(current);
        if ((int?)stored?["v"] > 1)
        {
            throw new CredentialStoreException("newer");
        }
        var parts = config.Split('\n', 2);
        var generation = (int?)stored?["generation"] ?? 0;
        var next = new JsonObject
        {
            ["v"] = 1,
            ["generation"] = (string?)stored?["refresh_token"] == parts[0] ? generation : generation + 1,
            ["refresh_token"] = parts[0],
            ["host_data"] = parts[1],
        };
        return Encoding.UTF8.GetBytes(next.ToJsonString());
    }

    internal static ConvertedRecord ToConfig(byte[] record) => Parse(record) switch
    {
        { } newer when (int?)newer["v"] > 1 => new(null, IsNewer: true),
        { } read when read["refresh_token"] is { } token => new($"{token}\n{read["host_data"]}", IsNewer: false),
        _ => default,
    };

    private static JsonObject? Parse(byte[] record)
    {
        try
        {
            return JsonNode.Parse(record) as JsonObject;
        }
        catch (JsonException)
        {
            return null;
        }
    }
}

/// <summary>The store of the release that knows no slots, kept as it shipped: it is what somebody who
/// goes back runs, and what runs beside an updated package.</summary>
internal sealed class SlotlessStore(ICredentialManager manager)
{
    private const string IndexTarget = Credentials.Prefix + "account-index";

    internal string[] Configs() =>
        [.. ReadIndex().Select(id => ReadChunked(AccountTarget(id))).OfType<string>()];

    internal string? Read(string id) => ReadChunked(AccountTarget(id));

    internal void Save(string id, string config)
    {
        WriteChunked(AccountTarget(id), config);
        var ids = ReadIndex();
        if (!ids.Contains(id))
        {
            ids.Add(id);
            WriteChunked(IndexTarget, JsonSerializer.Serialize(ids));
        }
    }

    internal void Remove(string id)
    {
        for (var chunk = 0; DeleteOne(ChunkTarget(AccountTarget(id), chunk)); chunk++)
        {
        }
        var ids = ReadIndex();
        if (ids.Remove(id))
        {
            WriteChunked(IndexTarget, JsonSerializer.Serialize(ids));
        }
    }

    private static string AccountTarget(string id) => $"{Credentials.Prefix}account:{id}";

    private static string ChunkTarget(string baseTarget, int chunk) => chunk == 0 ? baseTarget : $"{baseTarget}:{chunk}";

    private List<string> ReadIndex()
    {
        try
        {
            return ReadChunked(IndexTarget) is { Length: > 0 } json ? JsonSerializer.Deserialize<List<string>>(json) ?? [] : [];
        }
        catch (JsonException)
        {
            return [];
        }
    }

    private string? ReadChunked(string baseTarget)
    {
        var all = new List<byte>();
        for (var chunk = 0; manager.Read(ChunkTarget(baseTarget, chunk)) is { Length: > 0 } bytes; chunk++)
        {
            all.AddRange(bytes);
        }
        return all.Count == 0 ? null : Encoding.UTF8.GetString(all.ToArray());
    }

    private void WriteChunked(string baseTarget, string value)
    {
        var bytes = Encoding.UTF8.GetBytes(value);
        var count = Math.Max(1, (bytes.Length + 2047) / 2048);
        for (var chunk = 0; chunk < count; chunk++)
        {
            manager.Write(ChunkTarget(baseTarget, chunk), bytes[(chunk * 2048)..Math.Min(bytes.Length, (chunk + 1) * 2048)]);
        }
        for (var chunk = count; DeleteOne(ChunkTarget(baseTarget, chunk)); chunk++)
        {
        }
    }

    private bool DeleteOne(string target)
    {
        var existed = manager.Read(target) is not null;
        manager.Delete(target);
        return existed;
    }
}
