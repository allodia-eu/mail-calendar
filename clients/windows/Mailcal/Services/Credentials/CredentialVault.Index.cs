// Which accounts are stored, and in what order. The accounts are the ones Credential Manager lists;
// the two indexes sort them and nothing else, so a lost index costs the order and no account.

using System.Text;
using System.Text.Json;

namespace Allodia.Mailcal.Services;

internal sealed partial class CredentialVault
{
    // An index as read. `IsUnreadable`: something is stored and it gives no order. `Refusal`: why, when
    // it was Credential Manager that would not give it.
    private sealed record Index(
        IReadOnlyList<string> Ids, bool IsStored, bool IsUnreadable, CredentialStoreException? Refusal = null);

    private sealed record Listing(
        IReadOnlyList<string> Ids, IReadOnlyList<string> WithOldEntry, Index OldIndex, CredentialStoreException? IndexRefusal);

    private string OldIndexTarget => prefix + "account-index";

    private CredentialSlotNames IndexSlotNames => new($"{prefix}record-index:", string.Empty);

    // Every account with something stored, in order. Finishes an erase it finds unfinished. Throws
    // when Credential Manager will not list.
    private Listing List()
    {
        var inSlots = NamesUnder($"{prefix}record:a:0:").Concat(NamesUnder($"{prefix}record:b:0:"))
            .ToHashSet(StringComparer.OrdinalIgnoreCase);
        var oldNames = OldNames();
        var oldIndex = ReadOldIndex();
        var chunks = OldChunks(oldNames, oldIndex.Ids).ToHashSet(StringComparer.OrdinalIgnoreCase);
        var withOldEntry = oldNames.Where(name => !chunks.Contains(OldTarget(name))).ToList();
        if (!oldIndex.IsUnreadable)
        {
            DeleteOrphans(chunks, withOldEntry, inSlots);
        }

        var index = ReadIndex();
        var ids = Ordered(inSlots.Union(withOldEntry, StringComparer.OrdinalIgnoreCase), index.Ids, oldIndex.Ids)
            .Where(HoldsSomething)
            .ToList();
        return new(
            ids,
            [.. ids.Where(id => withOldEntry.Contains(id, StringComparer.OrdinalIgnoreCase))],
            oldIndex,
            index.Refusal ?? oldIndex.Refusal);
    }

    private static IEnumerable<string> Ordered(
        IEnumerable<string> ids, IReadOnlyList<string> index, IReadOnlyList<string> oldIndex)
    {
        var positions = new Dictionary<string, int>(StringComparer.OrdinalIgnoreCase);
        foreach (var id in index.Concat(oldIndex))
        {
            positions.TryAdd(id, positions.Count);
        }
        return ids
            .OrderBy(id => positions.GetValueOrDefault(id, int.MaxValue))
            .ThenBy(id => id, StringComparer.Ordinal);
    }

    private bool HoldsSomething(string id)
    {
        try
        {
            var account = Read(id);
            if (account is { Place: Place.Nothing, Slots.Current: { } erased })
            {
                _slots.FinishErase(SlotNames(id), erased);
            }
            return account.Place != Place.Nothing;
        }
        catch (CredentialStoreException)
        {
            // Something is there. Whoever reads it says what is wrong with it.
            return true;
        }
    }

    // The chunks a deleted entry left behind, where the account has since moved into slots. Without a
    // slot, or while the old index cannot say which names are ids, a name could still be an account.
    private void DeleteOrphans(HashSet<string> chunks, List<string> withOldEntry, HashSet<string> inSlots)
    {
        _old.DeleteRest(chunks.Where(chunk =>
        {
            var id = OldCredentialEntries.SplitChunk(chunk)!.Value.Target[OldTarget(string.Empty).Length..];
            return inSlots.Contains(id) && !withOldEntry.Contains(id, StringComparer.OrdinalIgnoreCase);
        }));
    }

    private List<string> OldNames() => [.. NamesUnder(OldTarget(string.Empty))];

    // The targets among `oldNames` that are a chunk of another entry: named as one, and not as an id
    // by the old index.
    private IEnumerable<string> OldChunks(IEnumerable<string> oldNames, IReadOnlyList<string> ids) =>
        oldNames
            .Where(name => OldCredentialEntries.SplitChunk(name) is not null
                && !ids.Contains(name, StringComparer.OrdinalIgnoreCase))
            .Select(OldTarget);

    private IEnumerable<string> NamesUnder(string stem) => manager.List(stem).Select(target => target[stem.Length..]);

    // Rewrites both indexes from the listing. The accounts do not depend on it, so a refusal is only
    // logged: what the operation stored or erased stands.
    private void UpdateIndexes()
    {
        try
        {
            var listing = List();
            var stored = WriteIndex(listing.Ids);
            if (listing.WithOldEntry.Count > 0 || stored == IndexWrite.NotKept)
            {
                WriteOldIndex(listing.WithOldEntry, listing.OldIndex);
            }
            else if (stored == IndexWrite.Stored && listing.OldIndex.IsStored)
            {
                _old.DeleteFirst(OldIndexTarget);
                _old.DeleteRest(OldCredentialEntries.RestOf(OldIndexTarget, manager.List(OldIndexTarget + ":")));
            }
        }
        catch (CredentialStoreException error)
        {
            LogIndexRefused(error);
        }
    }

    private static void LogIndexRefused(CredentialStoreException error) =>
        Log.Error($"credential store: the account index could not be written; the accounts are kept ({error.Message})");

    private enum IndexWrite
    {
        /// <summary>The new index holds the order.</summary>
        Stored,
        Refused,
        /// <summary>There is no new index for this release to write: the old one holds the order.</summary>
        NotKept,
    }

    // The new index, where this release has one. A refusal does not keep the old one from naming the
    // accounts today's release has to find in it.
    private IndexWrite WriteIndex(IReadOnlyList<string> ids)
    {
        try
        {
            return WriteNewIndex(ids);
        }
        catch (CredentialStoreException error)
        {
            LogIndexRefused(error);
            return IndexWrite.Refused;
        }
    }

    private IndexWrite WriteNewIndex(IReadOnlyList<string> ids)
    {
        var slots = _slots.Read(IndexSlotNames);
        if (slots.State == CredentialSlotState.Newer
            || (slots.State == CredentialSlotState.Nothing && release == CredentialRelease.Reading))
        {
            return IndexWrite.NotKept;
        }
        var payload = JsonSerializer.SerializeToUtf8Bytes(ids);
        if (slots.Payload is not { } current || !current.AsSpan().SequenceEqual(payload))
        {
            _slots.Write(IndexSlotNames, payload, CredentialSlots.NoneSuperseded, slots);
        }
        return IndexWrite.Stored;
    }

    // Today's release finds an account only here, so it names every one that has an old entry.
    private void WriteOldIndex(IReadOnlyList<string> ids, Index stored)
    {
        var isSame = stored is { IsStored: true, IsUnreadable: false } && stored.Ids.SequenceEqual(ids, StringComparer.Ordinal);
        if (!isSame && (stored.IsStored || ids.Count > 0))
        {
            _old.Write(OldIndexTarget, JsonSerializer.SerializeToUtf8Bytes(ids));
        }
    }

    private Index ReadIndex() => ReadIndex(() =>
    {
        var slots = _slots.Read(IndexSlotNames);
        return slots.State switch
        {
            CredentialSlotState.Nothing => null,
            CredentialSlotState.Stored => slots.Payload,
            _ => [],
        };
    });

    private Index ReadOldIndex() => ReadIndex(() => _old.Read(OldIndexTarget));

    // An index that cannot be read, for whatever reason, orders nothing.
    private static Index ReadIndex(Func<byte[]?> read)
    {
        try
        {
            if (read() is not { } json)
            {
                return new([], IsStored: false, IsUnreadable: false);
            }
            var ids = JsonSerializer.Deserialize<List<string?>>(Encoding.UTF8.GetString(json)) ?? [];
            return new([.. ids.OfType<string>().Distinct(StringComparer.OrdinalIgnoreCase)], IsStored: true, IsUnreadable: false);
        }
        catch (Exception error) when (error is JsonException or CredentialStoreException)
        {
            Log.Warn("credential store: an account index could not be read; the accounts are listed without its order");
            return new([], IsStored: true, IsUnreadable: true, error as CredentialStoreException);
        }
    }
}
