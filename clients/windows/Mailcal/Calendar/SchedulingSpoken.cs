// The timeline as UI Automation sees it: a drawn canvas has no tree of its own, so each row, each
// block and the chosen time is a node, placed by the same SchedulingDraw rectangles the frame is
// drawn with and named in words, with an automation id a test can find it by.
using System;
using System.Collections.Generic;
using System.Globalization;
using Microsoft.UI.Xaml.Automation.Peers;
using Windows.Foundation;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Calendar;

/// <summary>The timeline as a group of spoken nodes.</summary>
internal sealed partial class SchedulingTimelinePeer(SchedulingTimeline owner) : FrameworkElementAutomationPeer(owner)
{
    protected override string GetClassNameCore() => "SchedulingTimeline";

    protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Group;

    protected override string GetNameCore() => L10n.SchedulingTitle();

    protected override IList<AutomationPeer> GetChildrenCore() => owner.Spoken(this);
}

/// <summary>Builds the timeline's nodes.</summary>
internal static class SchedulingSpoken
{
    /// <summary>Fills <paramref name="into"/> with a node per row, per block and for the chosen
    /// time. Rectangles follow <paramref name="scroll"/> live, so a scroll keeps the nodes.</summary>
    internal static void Build(
        List<AutomationPeer> into,
        SchedulingFrame frame,
        FrameworkElementAutomationPeer parent,
        Func<float> scroll,
        Func<double> scale,
        Func<(int Day, uint Start, int EndDay, uint End)?> chosen,
        bool use24Hour)
    {
        var culture = CultureInfo.CurrentCulture;
        foreach (var band in frame.Bands)
        {
            if (band.Kind != SchedulingBandKind.Row)
            {
                continue;
            }
            var row = frame.Rows[band.Row];
            var who = string.IsNullOrEmpty(row.Name) ? row.Address : row.Name;
            var top = SchedulingLayout.HeaderHeight + band.Top;
            var state = State(row.State, frame);
            into.Add(new SchedulingNode(
                state.Length == 0 ? who : $"{who}, {state}",
                $"SchedulingRow:{row.Address}",
                () => new Rect(0, top, Math.Max(parent.GetBoundingRectangle().Width / scale(), 0), band.Height),
                scale,
                parent));
            if (row.State is not SchedulingRowState.Answered answered)
            {
                continue;
            }
            for (var i = 0; i < answered.Blocks.Length; i++)
            {
                var block = answered.Blocks[i];
                var day = block.Day < frame.Days.Count ? frame.Days[(int)block.Day] : string.Empty;
                into.Add(new SchedulingNode(
                    $"{who}, {Kind(block.Kind)}, {day}, {CalendarFormat.TimeRange(block.StartMinutes, block.EndMinutes, use24Hour, culture)}",
                    $"SchedulingBlock:{row.Address}:{i}",
                    () => SchedulingDraw.BlockRect(block, band, scroll()),
                    scale,
                    parent));
            }
        }
        var said = frame.Chosen is { } at
            ? $"{Kind(SchedulingBlockKind.ThisMeeting)}, {(at.Day >= 0 && at.Day < frame.Days.Count ? frame.Days[at.Day] + ", " : string.Empty)}{CalendarFormat.TimeRange(at.Start, at.End, use24Hour, culture)}"
            : Kind(SchedulingBlockKind.ThisMeeting);
        into.Add(new SchedulingNode(
            said,
            "SchedulingChosen",
            () => chosen() is { } span ? SchedulingDraw.ChosenRect(span, frame.Bands, scroll()) : Rect.Empty,
            scale,
            parent));
    }

    /// <summary>What a row says, in words.</summary>
    internal static string State(SchedulingRowState state, SchedulingFrame frame) => state switch
    {
        SchedulingRowState.Loading => L10n.SchedulingLoading(),
        SchedulingRowState.Unknown unknown => frame.Unknown(unknown.Reason),
        SchedulingRowState.Answered { Blocks.Length: 0 } => L10n.SchedulingRowFree(),
        _ => string.Empty,
    };

    /// <summary>A block kind's name, as the legend gives it.</summary>
    internal static string Kind(SchedulingBlockKind kind) => kind switch
    {
        SchedulingBlockKind.Busy => L10n.SchedulingBlockBusy(),
        SchedulingBlockKind.Tentative => L10n.SchedulingBlockTentative(),
        SchedulingBlockKind.OutOfOffice => L10n.SchedulingBlockOutOfOffice(),
        SchedulingBlockKind.WorkingElsewhere => L10n.SchedulingBlockWorkingElsewhere(),
        SchedulingBlockKind.Unavailable => L10n.SchedulingBlockUnavailable(),
        SchedulingBlockKind.ThisMeeting => L10n.SchedulingBlockThisMeeting(),
        _ => L10n.SchedulingBlockNoInformation(),
    };

    /// <summary>Why a row has no busy times, in words.</summary>
    internal static string Unknown(SchedulingUnknownReason reason) => reason switch
    {
        SchedulingUnknownReason.NotFound => L10n.SchedulingUnknownNotFound(),
        SchedulingUnknownReason.NotPermitted => L10n.SchedulingUnknownNotPermitted(),
        SchedulingUnknownReason.RangeTooLarge => L10n.SchedulingUnknownRangeTooLarge(),
        _ => L10n.SchedulingUnknownNotAnswered(),
    };
}

/// <summary>One spoken thing on the timeline, with its own name, id and live rectangle.</summary>
internal sealed partial class SchedulingNode(
    string name, string id, Func<Rect> rect, Func<double> scale, FrameworkElementAutomationPeer parent)
    : AutomationPeer
{
    protected override string GetNameCore() => name;

    protected override string GetAutomationIdCore() => id;

    protected override string GetClassNameCore() => "SchedulingItem";

    protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Text;

    protected override bool IsContentElementCore() => true;

    protected override bool IsControlElementCore() => true;

    protected override bool IsKeyboardFocusableCore() => false;

    protected override bool IsEnabledCore() => true;

    protected override bool IsOffscreenCore() => rect().IsEmpty;

    protected override IList<AutomationPeer> GetChildrenCore() => [];

    protected override Rect GetBoundingRectangleCore()
    {
        var r = rect();
        if (r.IsEmpty)
        {
            return Rect.Empty;
        }
        var origin = parent.GetBoundingRectangle();
        var s = scale();
        return new Rect(origin.X + (r.X * s), origin.Y + (r.Y * s), Math.Max(r.Width * s, 0), Math.Max(r.Height * s, 0));
    }

    protected override Point GetClickablePointCore()
    {
        var r = GetBoundingRectangleCore();
        return new Point(r.X + (r.Width / 2), r.Y + (r.Height / 2));
    }

    protected override object GetPatternCore(PatternInterface patternInterface) => null!;

    protected override string GetLocalizedControlTypeCore() => string.Empty;

    protected override string GetHelpTextCore() => string.Empty;

    protected override string GetItemStatusCore() => string.Empty;

    protected override string GetItemTypeCore() => string.Empty;

    protected override string GetAcceleratorKeyCore() => string.Empty;

    protected override string GetAccessKeyCore() => string.Empty;

    protected override AutomationOrientation GetOrientationCore() => AutomationOrientation.None;

    protected override bool HasKeyboardFocusCore() => false;

    protected override bool IsPasswordCore() => false;

    protected override bool IsRequiredForFormCore() => false;

    protected override AutomationPeer? GetLabeledByCore() => null;

    protected override void SetFocusCore()
    {
        // Nothing to focus: the timeline is one canvas, and the node describes part of it.
    }
}
