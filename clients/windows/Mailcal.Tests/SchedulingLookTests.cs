// How the scheduling timeline draws each block kind (docs/scheduling-assistant.md, rule 16): quiet
// fills, an edge where contrast needs one, two-thirds lanes, and nothing drawn for an Unknown row.
using System;
using System.Linq;
using Allodia.Mailcal.Calendar;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class SchedulingLookTests
{
    private static readonly SchedulingBlockKind[] Every = Enum.GetValues<SchedulingBlockKind>();

    [Fact]
    public void NoKindIsFilledWithMoreThanHalfItsColour()
    {
        Assert.All(Every, kind => Assert.InRange(SchedulingLook.Of(kind).Fill, 0f, SchedulingLook.MaxFill));
        Assert.True(SchedulingLook.FrameFill <= SchedulingLook.MaxFill);
    }

    [Fact]
    public void BusyIsALightAccentFillWithAFullAccentHairline()
    {
        var busy = SchedulingLook.Of(SchedulingBlockKind.Busy);
        Assert.Equal(new SchedulingLook(SchedulingTone.Accent, 0.40f, Edge: 1f, EdgeWidth: 1f), busy);
    }

    [Fact]
    public void SofterKindsAreLighterFillsWithFainterEdges()
    {
        (SchedulingBlockKind Kind, SchedulingTone Tone, float Fill, float Edge)[] expected =
        [
            (SchedulingBlockKind.Tentative, SchedulingTone.Accent, 0.22f, 0.6f),
            (SchedulingBlockKind.WorkingElsewhere, SchedulingTone.Accent, 0.10f, 0.4f),
            (SchedulingBlockKind.OutOfOffice, SchedulingTone.Away, 0.40f, 0.8f),
        ];
        foreach (var (kind, tone, fill, edge) in expected)
        {
            Assert.Equal(new SchedulingLook(tone, fill, Edge: edge), SchedulingLook.Of(kind));
        }
    }

    [Fact]
    public void UnavailableThisMeetingAndNoInformationHaveTheirOwnLooks()
    {
        Assert.Equal(new SchedulingLook(SchedulingTone.Unavailable, 0.30f), SchedulingLook.Of(SchedulingBlockKind.Unavailable));
        Assert.Equal(
            new SchedulingLook(SchedulingTone.Accent, 0.08f, Edge: 1f, EdgeWidth: 1.5f),
            SchedulingLook.Of(SchedulingBlockKind.ThisMeeting));
        Assert.Equal(
            new SchedulingLook(SchedulingTone.Text, 0f, Hatch: 0.15f),
            SchedulingLook.Of(SchedulingBlockKind.NoInformation));
    }

    [Fact]
    public void TheChosenTimeIsAFaintAccentWithAHairline()
    {
        Assert.Equal(0.12f, SchedulingLook.FrameFill);
        Assert.InRange(SchedulingLook.FrameEdge, 0.01f, 1f);
    }

    [Fact]
    public void ABlockIsTwoThirdsOfItsRowCentred()
    {
        var (top, height) = SchedulingLook.BlockSpan(100f, 36f);
        Assert.Equal(24f, height, 3);
        Assert.Equal(106f, top, 3);
    }

    [Fact]
    public void AnUnknownRowDrawsNoBlocks()
    {
        Assert.Empty(SchedulingLook.Blocks(new SchedulingRowState.Unknown(SchedulingUnknownReason.NotPermitted)));
        Assert.Empty(SchedulingLook.Blocks(new SchedulingRowState.Loading(new ControlState(Enabled: false, Running: true))));
        var block = new SchedulingBlock(0, 540, 600, SchedulingBlockKind.Busy);
        var answered = SchedulingLook.Blocks(new SchedulingRowState.Answered([block]));
        Assert.Equal(block, answered.Single());
    }
}
