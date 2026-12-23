// One value in its two slots (docs/credential-record.md, section 3): the bytes, and which slot is
// read when a write or an erase never finished.

using System.Text;
using Allodia.Mailcal.Services;
using Xunit;

namespace Allodia.Mailcal.Tests;

public sealed class CredentialSlotsTests
{
    private static readonly CredentialSlotNames Names = new("app:record:", ":id");

    public static TheoryData<string, ulong, string, string, int[]> Vectors => new()
    {
        {
            """{"v":1,"generation":1,"refresh_token":"rt-2"}""", 7,
            "435253310000000100000000000000070000002d",
            "560b40c40e2562c4f1f6d61d9a25b1222903075c10e6610127d11df1522be173", [129]
        },
        {
            "", 8, "4352533100000001000000000000000800000000",
            "3280e6f656bfa01479a0aeb5be28c189d0639176a3f64ef42bc9baa3d6201ff6", [84]
        },
        {
            new string('x', 5000), 9, "4352533100000003000000000000000900001388",
            "84c009154e2b7072a31ac314fd36559be56dc6f6e95b25ee3bdea9c49650d20a", [2132, 2132, 988]
        },
    };

    [Theory]
    [MemberData(nameof(Vectors))]
    public void AValueIsEncodedAsTheDocumentsVectorsAndReadBack(
        string payload, ulong sequence, string header, string check, int[] sizes)
    {
        var blobs = CredentialChunk.Encode(Encoding.UTF8.GetBytes(payload), sequence, CredentialSlots.NoneSuperseded);

        Assert.Equal(sizes, blobs.Select(blob => blob.Length));
        Assert.Equal(header, Convert.ToHexStringLower(blobs[0][..20]));
        Assert.Equal(new byte[32], blobs[0][20..52]);
        Assert.Equal(check, Convert.ToHexStringLower(blobs[0][52..84]));
        var stored = new FakeCredentialManager();
        Place(stored, 'b', blobs);
        var read = new CredentialSlots(stored).Read(Names);
        Assert.Equal((sequence, payload), (read.Current!.Sequence, Encoding.UTF8.GetString(read.Current.Payload)));
    }

    [Theory]
    [InlineData(2048, 1)]
    [InlineData(2049, 2)]
    [InlineData(64 * 2048, 64)]
    public void AValueFillsItsChunks(int bytes, int chunks)
    {
        var stored = new FakeCredentialManager();
        var slots = new CredentialSlots(stored);
        slots.Write(Names, new byte[bytes], CredentialSlots.NoneSuperseded, slots.Read(Names));
        Assert.Equal(chunks, stored.Targets.Count);
        Assert.Equal(bytes, slots.Read(Names).Payload!.Length);
    }

    [Fact]
    public void AValueOfMoreThanSixtyFourChunksIsRefusedBeforeAnythingIsWritten()
    {
        var stored = new FakeCredentialManager();
        var slots = new CredentialSlots(stored);
        Assert.Throws<CredentialStoreException>(() =>
            slots.Write(Names, new byte[(64 * 2048) + 1], CredentialSlots.NoneSuperseded, slots.Read(Names)));
        Assert.Empty(stored.Targets);
    }

    [Fact]
    public void TheHigherSequenceIsRead()
    {
        Assert.Equal("new", Read(('a', 7, "old"), ('b', 8, "new")).Text);
        Assert.Equal("new", Read(('a', 8, "new"), ('b', 7, "old")).Text);
    }

    [Fact]
    public void AValidSlotWinsOverATornOneWithAHigherSequence()
    {
        var stored = Stored(('a', 7, "whole"), ('b', 8, "torn"));
        stored[Names.Chunk('b', 0)] = stored[Names.Chunk('b', 0)][..^1];
        Assert.Equal("whole", Read(stored).Text);
    }

    [Fact]
    public void TwoTornSlotsAreDamagedAndCanBeWrittenAndErased()
    {
        var stored = Stored(('a', 7, "one"), ('b', 9, "two"));
        foreach (var slot in "ab")
        {
            stored[Names.Chunk(slot, 0)] = stored[Names.Chunk(slot, 0)][..^1];
        }
        Assert.Equal(CredentialSlotState.Damaged, Read(stored).State);

        var rewritten = stored.Copy();
        var slots = new CredentialSlots(rewritten);
        var written = slots.Write(Names, "again"u8.ToArray(), CredentialSlots.NoneSuperseded, slots.Read(Names));
        Assert.Equal(10UL, written.Sequence);
        Assert.Equal("again", Read(rewritten).Text);

        slots = new CredentialSlots(stored);
        slots.Erase(Names, slots.Read(Names));
        Assert.Empty(stored.Targets);
    }

    [Fact]
    public void AFirstWriteThatNeverFinishedIsNothing()
    {
        var first = Stored(('a', 1, new string('x', 3000)));
        first.Drop(Names.Chunk('a', 1));
        Assert.Equal(CredentialSlotState.Nothing, Read(first).State);

        foreach (var length in new[] { 0, 3, 4, 83 })
        {
            var cut = Stored(('a', 5, "x"));
            cut[Names.Chunk('a', 0)] = cut[Names.Chunk('a', 0)][..length];
            Assert.Equal(CredentialSlotState.Nothing, Read(cut).State);
        }
    }

    [Fact]
    public void AnythingElseWithoutAValidSlotIsDamaged()
    {
        var later = Stored(('a', 2, new string('x', 3000)));
        later.Drop(Names.Chunk('a', 1));
        Assert.Equal(CredentialSlotState.Damaged, Read(later).State);

        var alone = Stored(('b', 1, new string('x', 3000)));
        alone.Drop(Names.Chunk('b', 1));
        Assert.Equal(CredentialSlotState.Damaged, Read(alone).State);

        var foreign = new FakeCredentialManager { [Names.Chunk('a', 0)] = new byte[200] };
        Assert.Equal(CredentialSlotState.Damaged, Read(foreign).State);
    }

    [Fact]
    public void EqualSequencesAreOneValueOrDamaged()
    {
        var same = Read(('a', 7, "same"), ('b', 7, "same"));
        Assert.Equal(("same", 'a'), (same.Text, same.Slot));
        Assert.Equal(CredentialSlotState.Damaged, Read(('a', 7, "one"), ('b', 7, "two")).State);
    }

    [Fact]
    public void ChunksBeyondTheCountAreIgnored()
    {
        var stored = Stored(('a', 7, new string('x', 5000)));
        Place(stored, 'a', CredentialChunk.Encode("short"u8.ToArray(), 9, CredentialSlots.NoneSuperseded));
        Assert.Equal("short", Read(stored).Text);
    }

    [Fact]
    public void AChunkOfAnotherWriteOrAnotherPlaceIsNotRead()
    {
        var value = new string('x', 5000);
        var mixed = Stored(('a', 7, value), ('b', 6, "old"));
        mixed[Names.Chunk('a', 1)] = CredentialChunk.Encode(Encoding.UTF8.GetBytes(value), 5, CredentialSlots.NoneSuperseded)[1];
        Assert.Equal("old", Read(mixed).Text);

        var swapped = Stored(('a', 7, value), ('b', 6, "old"));
        (swapped[Names.Chunk('a', 1)], swapped[Names.Chunk('a', 0)]) = (swapped[Names.Chunk('a', 0)], swapped[Names.Chunk('a', 1)]);
        Assert.Equal("old", Read(swapped).Text);

        var flipped = Stored(('a', 7, value), ('b', 6, "old"));
        var blob = flipped[Names.Chunk('a', 2)].ToArray();
        blob[^1] ^= 1;
        flipped[Names.Chunk('a', 2)] = blob;
        Assert.Equal("old", Read(flipped).Text);
    }

    [Fact]
    public void ANewerLayoutIsNotTouched()
    {
        var stored = Stored(('a', 7, "whole"));
        stored[Names.Chunk('b', 0)] = "CRS2 whatever comes"u8.ToArray();
        var slots = new CredentialSlots(stored);
        var read = slots.Read(Names);
        Assert.Equal(CredentialSlotState.Newer, read.State);
        Assert.Throws<CredentialStoreException>(() => slots.Write(Names, [1], CredentialSlots.NoneSuperseded, read));
        Assert.Throws<CredentialStoreException>(() => slots.Erase(Names, read));
        Assert.Equal(2, stored.Targets.Count);
    }

    private static FakeCredentialManager Stored(params (char Slot, ulong Sequence, string Payload)[] values)
    {
        var stored = new FakeCredentialManager();
        foreach (var (slot, sequence, payload) in values)
        {
            Place(stored, slot, CredentialChunk.Encode(Encoding.UTF8.GetBytes(payload), sequence, CredentialSlots.NoneSuperseded));
        }
        return stored;
    }

    private static void Place(FakeCredentialManager stored, char slot, byte[][] blobs)
    {
        for (var index = 0; index < blobs.Length; index++)
        {
            stored[Names.Chunk(slot, index)] = blobs[index];
        }
    }

    private static (string? Text, char? Slot, CredentialSlotState State) Read(params (char, ulong, string)[] values) =>
        Read(Stored(values));

    private static (string? Text, char? Slot, CredentialSlotState State) Read(FakeCredentialManager stored)
    {
        var read = new CredentialSlots(stored).Read(Names);
        return (read.Payload is { } payload ? Encoding.UTF8.GetString(payload) : null, read.Current?.Name, read.State);
    }
}
