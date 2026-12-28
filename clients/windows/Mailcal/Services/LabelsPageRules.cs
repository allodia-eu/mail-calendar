// What drawing the core's label records takes (docs/labels.md), apart from any WinUI type so
// Mailcal.Tests can pin it: whether work runs on Settings → Labels, which swatch a theme draws,
// which palette colour a label has, what a press in the picker sends and how its check box shows
// the core's state. No rule about a label is decided here.

using System.Linq;
using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;

namespace Allodia.Mailcal.Services;

internal static class LabelsPageRules
{
    /// <summary>Whether work a control on the page started runs: what starts the page's quiet hold
    /// (docs/waiting.md rule 8).</summary>
    internal static bool Runs(LabelsPage page) =>
        new ControlState?[] { page.Picker, page.Add }
            .Concat(page.Labels.SelectMany(row => new[] { row.Rename, row.Recolour, row.Delete }))
            .Any(control => control is { Running: true });

    /// <summary>The swatch a label is drawn with in the theme an element is in.</summary>
    internal static Swatch SwatchOf(LabelLook look, bool dark) => dark ? look.Dark : look.Light;

    /// <summary>Where the label's colour sits among the colours the page offers, or -1 where it
    /// has none of them.</summary>
    internal static int ColourAt(IReadOnlyList<LabelPaletteColour> colours, string? colour)
    {
        for (var at = 0; colour is not null && at < colours.Count; at++)
        {
            if (string.Equals(colours[at].Colour, colour, StringComparison.OrdinalIgnoreCase))
            {
                return at;
            }
        }
        return -1;
    }

    /// <summary>Whether picking <paramref name="picked"/> for a label coloured
    /// <paramref name="current"/> changes it: the colour it already has, or no colour on one with
    /// none, sends nothing.</summary>
    internal static bool Recolours(string? current, string? picked) =>
        !string.Equals(current, picked, StringComparison.OrdinalIgnoreCase);

    /// <summary>What a press on a picker's label sends: the core says whether it adds the label to
    /// the messages that lack it or takes it off every one.</summary>
    internal static (string[] Add, string[] Remove) Press(PickerLabel label) =>
        label.AddsOnPress ? ([label.Look.Id], []) : ([], [label.Look.Id]);

    /// <summary>A check box's state for the core's: ticked, clear, or the platform's indeterminate
    /// mark for a selection only some of whose messages carry the label.</summary>
    internal static bool? Checked(LabelState state) => state switch
    {
        LabelState.On => true,
        LabelState.Off => false,
        _ => null,
    };
}

/// <summary>The labels a row or a reading header draws, of one account, and how many the core left
/// out (docs/labels.md rule 21). Compared by what it holds, since the generated array is not.</summary>
internal sealed record RowLabels(string Account, IReadOnlyList<LabelLook> Shown, uint More)
{
    /// <summary>No labels.</summary>
    internal static readonly RowLabels None = new(string.Empty, [], 0);

    /// <summary>Whether there is nothing to draw.</summary>
    internal bool IsEmpty => Shown.Count == 0 && More == 0;

    /// <inheritdoc/>
    public bool Equals(RowLabels? other) =>
        other is not null && Account == other.Account && More == other.More && Shown.SequenceEqual(other.Shown);

    /// <inheritdoc/>
    public override int GetHashCode() => HashCode.Combine(Account, More, Shown.Count);
}
