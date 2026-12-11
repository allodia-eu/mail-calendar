// How the scheduling timeline draws each block kind (docs/scheduling-assistant.md, rule 16): quietly,
// so the timeline supports the form rather than outshouting it. No fill takes more than half of its
// colour; Busy's hairline edge, in the full accent, is what keeps 3:1 against the surface (WCAG
// 1.4.11). Pure BCL, so Mailcal.Tests can state it; SchedulingPalette turns a tone into a colour
// for the theme on screen, and the legend's swatches are drawn from the same table.
using System;
using System.Collections.Generic;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Calendar;

/// <summary>Which colour a block is drawn in, before the theme picks its value.</summary>
internal enum SchedulingTone
{
    /// <summary>The desktop's accent.</summary>
    Accent,

    /// <summary>A muted plum of its own, for Out of office.</summary>
    Away,

    /// <summary>A neutral grey.</summary>
    Unavailable,

    /// <summary>The text colour, for the No information hatch.</summary>
    Text,
}

/// <summary>One kind's fill, edge and hatch, each as a share of its tone's colour.</summary>
internal sealed record SchedulingLook(
    SchedulingTone Tone, float Fill, float? Edge = null, float EdgeWidth = 1f, float? Hatch = null)
{
    /// <summary>The most of its colour any block is filled with.</summary>
    internal const float MaxFill = 0.5f;

    /// <summary>A block's share of its row's height.</summary>
    internal const float BlockShare = 2f / 3f;

    /// <summary>The chosen-time frame's fill, as a share of the accent.</summary>
    internal const float FrameFill = 0.12f;

    /// <summary>The chosen-time frame's hairline edge, as a share of the accent.</summary>
    internal const float FrameEdge = 0.5f;

    /// <summary>How a block of <paramref name="kind"/> is drawn.</summary>
    internal static SchedulingLook Of(SchedulingBlockKind kind) => kind switch
    {
        SchedulingBlockKind.Busy => new(SchedulingTone.Accent, 0.40f, Edge: 1f),
        SchedulingBlockKind.Tentative => new(SchedulingTone.Accent, 0.22f, Edge: 0.6f),
        SchedulingBlockKind.WorkingElsewhere => new(SchedulingTone.Accent, 0.10f, Edge: 0.4f),
        SchedulingBlockKind.OutOfOffice => new(SchedulingTone.Away, 0.40f, Edge: 0.8f),
        SchedulingBlockKind.Unavailable => new(SchedulingTone.Unavailable, 0.30f),
        SchedulingBlockKind.ThisMeeting => new(SchedulingTone.Accent, 0.08f, Edge: 1f, EdgeWidth: 1.5f),
        SchedulingBlockKind.NoInformation => new(SchedulingTone.Text, 0f, Hatch: 0.15f),
        _ => throw new ArgumentOutOfRangeException(nameof(kind), kind, null),
    };

    /// <summary>The block inside a row spanning <paramref name="top"/> for <paramref name="height"/>:
    /// two thirds of it, centred, so rows read as lanes with gaps between them.</summary>
    internal static (float Top, float Height) BlockSpan(float top, float height)
    {
        var block = height * BlockShare;
        return (top + ((height - block) / 2f), block);
    }

    /// <summary>The blocks a row in <paramref name="state"/> draws: an answered row's, and none for a
    /// row still being asked or one whose answer is unknown, which says its reason instead.</summary>
    internal static IReadOnlyList<SchedulingBlock> Blocks(SchedulingRowState state) =>
        state is SchedulingRowState.Answered answered ? answered.Blocks : [];
}
