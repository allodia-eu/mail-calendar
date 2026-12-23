// One value kept in two slots, `a` and `b`: a write fills the slot that is not current and becomes
// the value when its last chunk lands, so a process killed at any point leaves a whole one.

using System.Globalization;

namespace Allodia.Mailcal.Services;

/// <summary>Where one value's chunks are: <c>&lt;stem&gt;&lt;slot&gt;:&lt;n&gt;&lt;suffix&gt;</c>.</summary>
internal sealed record CredentialSlotNames(string Stem, string Suffix)
{
    internal string Chunk(char slot, int index) =>
        string.Create(CultureInfo.InvariantCulture, $"{Stem}{slot}:{index}{Suffix}");

    /// <summary>The index of the chunk <paramref name="target"/> names in <paramref name="slot"/>, or null
    /// when it is another value's.</summary>
    internal int? IndexOf(char slot, string target)
    {
        var start = $"{Stem}{slot}:";
        if (target.Length < start.Length + Suffix.Length
            || !target.StartsWith(start, StringComparison.OrdinalIgnoreCase)
            || !target.EndsWith(Suffix, StringComparison.OrdinalIgnoreCase))
        {
            return null;
        }
        return ChunkNumber.Parse(target.AsSpan(start.Length..(target.Length - Suffix.Length)));
    }
}

/// <summary>A chunk's number as a target spells it: decimal, without a leading zero.</summary>
internal static class ChunkNumber
{
    internal static int? Parse(ReadOnlySpan<char> text) =>
        int.TryParse(text, NumberStyles.None, CultureInfo.InvariantCulture, out var number)
        && (text.Length == 1 || text[0] != '0')
            ? number
            : null;
}

/// <summary>A valid slot.</summary>
internal sealed record CredentialSlot(char Name, ulong Sequence, byte[] Payload, byte[] Superseded, byte[] Check)
{
    /// <summary>An erase that has not finished cleaning up.</summary>
    internal bool IsErased => Payload.Length == 0;
}

internal enum CredentialSlotState
{
    /// <summary>Nothing is stored; an erased slot may still be there to clean up.</summary>
    Nothing,
    Stored,
    /// <summary>Something was stored and no slot holds it whole.</summary>
    Damaged,
    /// <summary>A layout of a newer release: not read, written or erased.</summary>
    Newer,
}

/// <summary>What the two slots say, and the slot that says it.</summary>
internal sealed record CredentialSlotsRead(CredentialSlotState State, CredentialSlot? Current)
{
    /// <summary>The stored value, or null when the slots hold none.</summary>
    internal byte[]? Payload => State == CredentialSlotState.Stored ? Current?.Payload : null;
}

/// <summary>Reads, replaces and erases a value in its two slots. The caller holds the store lock.</summary>
internal sealed class CredentialSlots(ICredentialManager manager)
{
    /// <summary>`superseded` of every write that is not a migration's copy.</summary>
    internal static readonly byte[] NoneSuperseded = new byte[CredentialChunk.DigestBytes];

    internal CredentialSlotsRead Read(CredentialSlotNames names)
    {
        var firstA = manager.Read(names.Chunk('a', 0));
        var firstB = manager.Read(names.Chunk('b', 0));
        if (CredentialChunk.IsNewer(firstA) || CredentialChunk.IsNewer(firstB))
        {
            return new(CredentialSlotState.Newer, null);
        }
        var a = Whole(names, 'a', firstA);
        var b = Whole(names, 'b', firstB);
        if (a is not null && b is not null && a.Sequence == b.Sequence)
        {
            // No writer makes two values of one sequence number.
            return a.Check.AsSpan().SequenceEqual(b.Check) ? Holding(a) : new(CredentialSlotState.Damaged, null);
        }
        if ((a?.Sequence ?? 0) > (b?.Sequence ?? 0))
        {
            return Holding(a!);
        }
        if (b is not null)
        {
            return Holding(b);
        }
        // A first write goes to `a` as sequence 1: alone, it is one that never finished.
        var neverFinished = firstB is null
            && (firstA is null || firstA.Length < CredentialChunk.HeaderBytes
                || CredentialChunk.Decode(firstA) is { Sequence: 1 });
        return new(neverFinished ? CredentialSlotState.Nothing : CredentialSlotState.Damaged, null);
    }

    /// <summary>Stores <paramref name="payload"/> over what <paramref name="read"/> found, and answers with
    /// the slot that now holds it.</summary>
    internal CredentialSlot Write(CredentialSlotNames names, byte[] payload, byte[] superseded, CredentialSlotsRead read)
    {
        if (read.State == CredentialSlotState.Newer)
        {
            throw new CredentialStoreException("a newer release stored this in a layout this one does not know");
        }
        var target = read.Current?.Name == 'a' ? 'b' : 'a';
        var sequence = 1 + (read.State == CredentialSlotState.Damaged
            ? HighestSequence(names)
            : read.Current?.Sequence ?? 0);
        var blobs = CredentialChunk.Encode(payload, sequence, superseded);
        for (var index = 0; index < blobs.Length; index++)
        {
            manager.Write(names.Chunk(target, index), blobs[index]);
        }
        // The last chunk was the commit, if the system stored what it was given.
        if (Whole(names, target, manager.Read(names.Chunk(target, 0))) is not { } written
            || written.Sequence != sequence || !written.Payload.AsSpan().SequenceEqual(payload))
        {
            throw new CredentialStoreException("a stored credential did not read back as it was written");
        }
        try
        {
            DeleteChunks(names, target, from: blobs.Length);
        }
        catch (CredentialStoreException error)
        {
            Log.Warn($"credential store: a larger value's last chunks could not be deleted ({error.Message})");
        }
        return written;
    }

    /// <summary>Erases the value. Once this returns nothing is stored, even where a chunk is left.</summary>
    internal void Erase(CredentialSlotNames names, CredentialSlotsRead read)
    {
        if (read is { State: CredentialSlotState.Nothing, Current: null })
        {
            CleanUp(() => DeleteBoth(names));
            return;
        }
        CredentialSlot empty;
        try
        {
            empty = read.Current is { IsErased: true } erased ? erased : Write(names, [], NoneSuperseded, read);
        }
        catch (CredentialStoreException)
        {
            // The empty value can take a credential more, and there may be no room for one. A value that
            // no other slot stands beside is gone with its chunk 0.
            var first = "ab".Where(slot => manager.Read(names.Chunk(slot, 0)) is not null).ToList();
            if (first.Count != 1)
            {
                throw;
            }
            manager.Delete(names.Chunk(first[0], 0));
            CleanUp(() => DeleteBoth(names));
            return;
        }
        FinishErase(names, empty);
    }

    /// <summary>Deletes what an erase left behind. The empty value goes last, and stays while a chunk of
    /// the other slot does: without it, that slot could be the only valid one.</summary>
    internal void FinishErase(CredentialSlotNames names, CredentialSlot erased)
    {
        CleanUp(() =>
        {
            DeleteChunks(names, erased.Name == 'a' ? 'b' : 'a', from: 0);
            DeleteChunks(names, erased.Name, from: 0);
        });
    }

    /// <summary>Deletes every chunk of both slots, or throws at the first that stays.</summary>
    internal void DeleteBoth(CredentialSlotNames names)
    {
        DeleteChunks(names, 'a', from: 0);
        DeleteChunks(names, 'b', from: 0);
    }

    private static CredentialSlotsRead Holding(CredentialSlot current) =>
        new(current.IsErased ? CredentialSlotState.Nothing : CredentialSlotState.Stored, current);

    private static void CleanUp(Action delete)
    {
        try
        {
            delete();
        }
        catch (CredentialStoreException error)
        {
            Log.Warn($"credential store: an erased value's chunks are still there; tried again later ({error.Message})");
        }
    }

    // The slot's value when every chunk it counts is there and of one write, or null.
    private CredentialSlot? Whole(CredentialSlotNames names, char slot, byte[]? first)
    {
        if (first is null || CredentialChunk.Decode(first) is not { Index: 0 } header
            || header.Count is < 1 or > CredentialChunk.MaxChunks
            || header.Count != CredentialChunk.CountFor(header.Length))
        {
            return null;
        }
        var payload = new List<byte>((int)header.Length);
        for (var index = 0; index < header.Count; index++)
        {
            var blob = index == 0 ? first : manager.Read(names.Chunk(slot, index));
            var last = index == header.Count - 1;
            if (blob is null || CredentialChunk.Decode(blob) is not { } chunk
                || chunk.Index != index || !chunk.SameWrite(header)
                || (!last && blob.Length != CredentialChunk.HeaderBytes + CredentialChunk.PayloadBytes))
            {
                return null;
            }
            payload.AddRange(blob.AsSpan(CredentialChunk.HeaderBytes));
        }
        var value = payload.ToArray();
        return value.Length == header.Length && CredentialChunk.Matches(first, header, value)
            ? new(slot, header.Sequence, value, header.Superseded, header.Check)
            : null;
    }

    private ulong HighestSequence(CredentialSlotNames names)
    {
        var highest = 0UL;
        foreach (var slot in "ab")
        {
            foreach (var index in Chunks(names, slot))
            {
                if (manager.Read(names.Chunk(slot, index)) is { } blob && CredentialChunk.Decode(blob) is { } header)
                {
                    highest = Math.Max(highest, header.Sequence);
                }
            }
        }
        return highest;
    }

    private void DeleteChunks(CredentialSlotNames names, char slot, int from)
    {
        foreach (var index in Chunks(names, slot).Where(index => index >= from).OrderDescending())
        {
            manager.Delete(names.Chunk(slot, index));
        }
    }

    private IEnumerable<int> Chunks(CredentialSlotNames names, char slot) =>
        manager.List($"{names.Stem}{slot}:").Select(target => names.IndexOf(slot, target)).OfType<int>();
}
