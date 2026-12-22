// The format without slots: a value split over `<target>`, `<target>:1`, `<target>:2`, … and
// overwritten in place. Its reader stays for good: both channels update from any version straight
// to the newest.

using System.Globalization;

namespace Allodia.Mailcal.Services;

/// <summary>Reads, overwrites and deletes a value in the old format. The caller holds the store lock.</summary>
internal sealed class OldCredentialEntries(ICredentialManager manager)
{
    /// <summary>The value under <paramref name="target"/>, or null when it has no chunk 0.</summary>
    internal byte[]? Read(string target)
    {
        var chunks = Chunks(target);
        return chunks.Count == 0 ? null : [.. chunks.SelectMany(chunk => chunk)];
    }

    /// <summary>
    /// Stores <paramref name="value"/>, or throws with what was there still there. A value where there
    /// was none lands with its last write, so a process killed inside this leaves none. One that is
    /// there is overwritten in place: a kill leaves it damaged, and so does a system that also refuses
    /// to have it put back.
    /// </summary>
    internal void Write(string target, byte[] value) => Write(target, value, Chunks(target));

    /// <summary>Stores <paramref name="value"/> over one that would not be read, and so could not be put
    /// back.</summary>
    internal void WriteOverUnread(string target, byte[] value)
    {
        foreach (var (index, chunk) in value.Chunk(CredentialChunk.PayloadBytes).Index().Reverse())
        {
            manager.Write(Chunk(target, index), chunk);
        }
    }

    private void Write(string target, byte[] value, List<byte[]> before)
    {
        var after = value.Chunk(CredentialChunk.PayloadBytes).DefaultIfEmpty([]).ToArray();
        if (after.Length >= before.Count && manager.Read(Chunk(target, after.Length)) is not null)
        {
            // What an earlier write left past the end, which the new value would run on into.
            manager.Delete(Chunk(target, after.Length));
        }
        try
        {
            // From the last down: the chunks there were none of, which take the most room, come before
            // anything is overwritten, and a new value has its chunk 0, which is where every reader
            // starts, only once it has all the others.
            for (var index = after.Length - 1; index >= 0; index--)
            {
                manager.Write(Chunk(target, index), after[index]);
            }
            if (before.Count > after.Length)
            {
                manager.Delete(Chunk(target, after.Length));
            }
        }
        catch (CredentialStoreException)
        {
            PutBack(target, before, after.Length);
            throw;
        }
        // The value ends before these: a failure here is logged.
        DeleteRest(Enumerable.Range(0, before.Count).Skip(after.Length + 1).Reverse().Select(index => Chunk(target, index)));
    }

    // Every chunk is tried, whatever became of the one before it. The first of those that were not there
    // ends the old value, so it goes first.
    private void PutBack(string target, List<byte[]> before, int written)
    {
        var undone = true;
        for (var index = 0; index < before.Count; index++)
        {
            undone &= Try(() => manager.Write(Chunk(target, index), before[index]));
        }
        for (var index = before.Count; index < written; index++)
        {
            undone &= Try(() => manager.Delete(Chunk(target, index)));
        }
        if (!undone)
        {
            Log.Error("credential store: a refused write could not be undone, and may have damaged what it was to replace");
        }
    }

    private static bool Try(Action call)
    {
        try
        {
            call();
            return true;
        }
        catch (CredentialStoreException)
        {
            return false;
        }
    }

    private List<byte[]> Chunks(string target)
    {
        var chunks = new List<byte[]>();
        // An empty chunk ends the value, as it always has.
        while (manager.Read(Chunk(target, chunks.Count)) is { } blob && (blob.Length > 0 || chunks.Count == 0))
        {
            chunks.Add(blob);
        }
        return chunks;
    }

    /// <summary>Deletes chunk 0, which is the value's end: every reader starts there.</summary>
    internal void DeleteFirst(string target) => manager.Delete(target);

    /// <summary>Deletes the chunks <see cref="DeleteFirst"/> left, <paramref name="rest"/> being their
    /// targets. What stays is no value, so a refusal is only logged.</summary>
    internal void DeleteRest(IEnumerable<string> rest)
    {
        foreach (var target in rest)
        {
            try
            {
                manager.Delete(target);
            }
            catch (CredentialStoreException error)
            {
                Log.Warn($"credential store: a deleted entry's last chunks are still there ({error.Message})");
                return;
            }
        }
    }

    /// <summary>The value's chunks among <paramref name="targets"/> but for chunk 0, from the highest down.</summary>
    internal static IEnumerable<string> RestOf(string target, IEnumerable<string> targets) =>
        targets
            .Select(candidate => (candidate, chunk: SplitChunk(candidate)))
            .Where(it => it.chunk is { } chunk && chunk.Target.Equals(target, StringComparison.OrdinalIgnoreCase))
            .OrderByDescending(it => it.chunk!.Value.Index)
            .Select(it => it.candidate);

    /// <summary>Reads a name as a chunk's: its value's own name, and its number from 1 to 63.</summary>
    internal static (string Target, int Index)? SplitChunk(string name)
    {
        var colon = name.LastIndexOf(':');
        return colon > 0 && ChunkNumber.Parse(name.AsSpan(colon + 1)) is { } index and >= 1 and < CredentialChunk.MaxChunks
            ? (name[..colon], index)
            : null;
    }

    private static string Chunk(string target, int index) =>
        index == 0 ? target : string.Create(CultureInfo.InvariantCulture, $"{target}:{index}");
}
