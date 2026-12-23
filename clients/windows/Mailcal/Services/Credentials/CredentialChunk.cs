// One credential of a slot: an 84 byte header, then up to 2,048 bytes of the value.

using System.Buffers.Binary;
using System.Security.Cryptography;

namespace Allodia.Mailcal.Services;

/// <summary>The header every chunk of one write shares, but for <see cref="Index"/>.</summary>
internal sealed record CredentialChunkHeader(
    int Index, int Count, ulong Sequence, uint Length, byte[] Superseded, byte[] Check)
{
    /// <summary>Whether <paramref name="other"/> belongs to the same write.</summary>
    internal bool SameWrite(CredentialChunkHeader other) =>
        Count == other.Count && Sequence == other.Sequence && Length == other.Length
        && Superseded.AsSpan().SequenceEqual(other.Superseded) && Check.AsSpan().SequenceEqual(other.Check);
}

/// <summary>The bytes of a chunk, encoded and decoded.</summary>
internal static class CredentialChunk
{
    internal const int HeaderBytes = 84;
    internal const int PayloadBytes = 2048;
    internal const int MaxChunks = 64;
    internal const int DigestBytes = 32;

    private const int CheckOffset = 52;
    private static ReadOnlySpan<byte> Magic => "CRS1"u8;

    /// <summary>How many chunks hold <paramref name="length"/> bytes; an empty value has one.</summary>
    internal static long CountFor(long length) => Math.Max(1, (length + PayloadBytes - 1) / PayloadBytes);

    /// <summary>Every blob of one write, in the order it is written.</summary>
    internal static byte[][] Encode(byte[] payload, ulong sequence, byte[] superseded)
    {
        var count = CountFor(payload.Length);
        if (count > MaxChunks)
        {
            throw new CredentialStoreException($"a value of {payload.Length} bytes is too large to store");
        }
        var header = new byte[HeaderBytes];
        Magic.CopyTo(header);
        BinaryPrimitives.WriteUInt16BigEndian(header.AsSpan(6), (ushort)count);
        BinaryPrimitives.WriteUInt64BigEndian(header.AsSpan(8), sequence);
        BinaryPrimitives.WriteUInt32BigEndian(header.AsSpan(16), (uint)payload.Length);
        superseded.CopyTo(header.AsSpan(20));
        CheckOf(header, payload).CopyTo(header.AsSpan(CheckOffset));

        var blobs = new byte[count][];
        for (var index = 0; index < count; index++)
        {
            BinaryPrimitives.WriteUInt16BigEndian(header.AsSpan(4), (ushort)index);
            var offset = index * PayloadBytes;
            blobs[index] = [.. header, .. payload.AsSpan(offset, Math.Min(PayloadBytes, payload.Length - offset))];
        }
        return blobs;
    }

    /// <summary>The header <paramref name="blob"/> begins with, or null when it holds none of this layout.</summary>
    internal static CredentialChunkHeader? Decode(ReadOnlySpan<byte> blob) =>
        blob.Length < HeaderBytes || !blob.StartsWith(Magic)
            ? null
            : new CredentialChunkHeader(
                BinaryPrimitives.ReadUInt16BigEndian(blob[4..]),
                BinaryPrimitives.ReadUInt16BigEndian(blob[6..]),
                BinaryPrimitives.ReadUInt64BigEndian(blob[8..]),
                BinaryPrimitives.ReadUInt32BigEndian(blob[16..]),
                blob.Slice(20, DigestBytes).ToArray(),
                blob.Slice(CheckOffset, DigestBytes).ToArray());

    /// <summary>Whether <paramref name="blob"/> is of a layout this release does not know.</summary>
    internal static bool IsNewer(ReadOnlySpan<byte> blob) =>
        blob.Length >= Magic.Length && blob.StartsWith(Magic[..3])
        && char.IsAsciiDigit((char)blob[3]) && blob[3] != Magic[3];

    /// <summary>Whether <paramref name="payload"/> is the whole value <paramref name="firstBlob"/> begins.</summary>
    internal static bool Matches(ReadOnlySpan<byte> firstBlob, CredentialChunkHeader header, byte[] payload)
    {
        var blank = firstBlob[..HeaderBytes].ToArray();
        blank.AsSpan(CheckOffset, DigestBytes).Clear();
        return CheckOf(blank, payload).AsSpan().SequenceEqual(header.Check);
    }

    // `header` is chunk 0's, its check still zero.
    private static byte[] CheckOf(byte[] header, byte[] payload)
    {
        using var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        hash.AppendData(header);
        hash.AppendData(payload);
        return hash.GetHashAndReset();
    }
}
