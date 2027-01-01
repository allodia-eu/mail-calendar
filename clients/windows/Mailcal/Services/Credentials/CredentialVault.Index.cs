// Which accounts are stored, and in what order. The accounts are the ones Credential Manager lists;
// the two indexes sort them and nothing else, so a lost index costs the order and no account.

using System.Text;
using System.Text.Json;

namespace Allodia.Mailcal.Services;

internal sealed partial class CredentialVault
{
    // An index as read. `IsUnreadable`: something is stored and it gives no order. `IsRefused`: because
    // Credential Manager would not give it, so it may be whole.
    private sealed record Index(IReadOnlyList<string> Ids, bool IsStored, bool IsUnreadable, bool IsRefused = false);

    private sealed record Listing(IReadOnlyList<string> Ids, IReadOnlyList<string> WithOldEntry, Index NewIndex, Index OldIndex);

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
        var index = ReadIndex();
        var withOldEntry = oldNames
            .Where(name => !chunks.Contains(OldTarget(name)))
            .Where(name => inSlots.Contains(name) || !IsAbandonedAdd(name, index, oldIndex))
            .ToList();
        if (!oldIndex.IsUnreadable)
        {
            DeleteOrphans(chunks, withOldEntry, inSlots);
        }

        var ids = Ordered(inSlots.Union(withOldEntry, StringComparer.OrdinalIgnoreCase), index.Ids, oldIndex.Ids)
            .Where(HoldsSomething)
            .ToList();
        return new(ids, [.. ids.Where(id => withOldEntry.Contains(id, StringComparer.OrdinalIgnoreCase))], index, oldIndex);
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

    // An add of a release without slots, stopped between two chunks: it wrote chunk 0 first and the
    // index last. So the indexes can be read and do not name it, every chunk that is there is full, and
    // together they are no document. An account that was ever listed has a line in an index, which each
    // add, each launch and each write to an account without one sees to.
    private bool IsAbandonedAdd(string name, Index index, Index oldIndex)
    {
        if (index.IsUnreadable || oldIndex.IsUnreadable || !(index.IsStored || oldIndex.IsStored)
            || oldIndex.Ids.Concat(index.Ids).Contains(name, StringComparer.OrdinalIgnoreCase))
        {
            return false;
        }
        try
        {
            return _old.Read(OldTarget(name)) is { Length: > 0 } value
                && value.Length % CredentialChunk.PayloadBytes == 0
                && !core.IsReadable(Encoding.UTF8.GetString(value));
        }
        catch (CredentialStoreException)
        {
            return false;
        }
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

    // At launch: a release without slots finds an account in the old index only, and its core then
    // clears the mail of every account it is not given. An index that was refused to the listing may be
    // whole, and the listing lacks its order, so it is left alone even if it could be read by now.
    private void RepairIndexes() => UpdateIndexes(keepsRefused: true);

    // The order goes into the new index before an account leaves the old one: the reading release writes
    // the old index without the accounts that moved, and the new one only where it finds one. The accounts
    // move even if this is refused: what a kill can then cost is the order.
    private void IndexBeforeMigrating()
    {
        if (release == CredentialRelease.Writing)
        {
            RepairIndexes();
        }
    }

    // Rewrites both indexes from the listing. The accounts do not depend on it, so a refusal is only
    // logged: what the operation stored or erased stands.
    private void UpdateIndexes(bool keepsRefused = false)
    {
        try
        {
            var listing = List();
            if (keepsRefused && listing.OldIndex.IsRefused)
            {
                return;
            }
            var stored = keepsRefused && listing.NewIndex.IsRefused ? IndexWrite.Refused : WriteIndex(listing.Ids);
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
    // accounts a release without slots has to find in it.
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
        var payload = JsonSerializer.SerializeToUtf8Bytes(ids, AppJson.Default.IReadOnlyListString);
        if (slots.Payload is not { } current || !current.AsSpan().SequenceEqual(payload))
        {
            _slots.Write(IndexSlotNames, payload, CredentialSlots.NoneSuperseded, slots);
        }
        return IndexWrite.Stored;
    }

    // A release without slots finds an account only here, so it names every one that has an old entry.
    private void WriteOldIndex(IReadOnlyList<string> ids, Index stored)
    {
        var isSame = stored is { IsStored: true, IsUnreadable: false } && stored.Ids.SequenceEqual(ids, StringComparer.Ordinal);
        if (!isSame && (stored.IsStored || ids.Count > 0))
        {
            var index = JsonSerializer.SerializeToUtf8Bytes(ids, AppJson.Default.IReadOnlyListString);
            if (stored.IsRefused)
            {
                _old.WriteOverUnread(OldIndexTarget, index);
            }
            else
            {
                _old.Write(OldIndexTarget, index);
            }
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
            var ids = JsonSerializer.Deserialize(Encoding.UTF8.GetString(json), AppJson.Default.IReadOnlyListString) ?? [];
            return new([.. ids.OfType<string>().Distinct(StringComparer.OrdinalIgnoreCase)], IsStored: true, IsUnreadable: false);
        }
        catch (Exception error) when (error is JsonException or CredentialStoreException)
        {
            Log.Warn("credential store: an account index could not be read; the accounts are listed without its order");
            return new([], IsStored: true, IsUnreadable: true, IsRefused: error is CredentialStoreException);
        }
    }
}
