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
        if (manager.Read(target) is not { } first)
        {
            return null;
        }
        var value = new List<byte>(first);
        // An empty chunk ends the value, as it always has.
        for (var index = 1; manager.Read(Chunk(target, index)) is { Length: > 0 } blob; index++)
        {
            value.AddRange(blob);
        }
        return value.ToArray();
    }

    /// <summary>Overwrites the value in place. A process killed inside this leaves a damaged one.</summary>
    internal void Write(string target, byte[] value)
    {
        var count = (int)CredentialChunk.CountFor(value.Length);
        for (var index = 0; index < count; index++)
        {
            var offset = index * CredentialChunk.PayloadBytes;
            var length = Math.Min(CredentialChunk.PayloadBytes, value.Length - offset);
            manager.Write(Chunk(target, index), value.AsSpan(offset, length).ToArray());
        }
        for (var index = count; manager.Read(Chunk(target, index)) is not null; index++)
        {
            manager.Delete(Chunk(target, index));
        }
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
