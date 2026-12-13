// The filter and sort menu and its chip (docs/list-view.md, rules 2 to 4).
//
// The core decides every mark and what each pick asks for; what can go wrong here is the drawing:
// a part out of order, a pick sending something other than the item's own `choose`, or a chip
// that needs more than one press. None of that is visible to a build, and the WinUI half cannot be
// reached from this assembly.
using System.Linq;
using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class ListViewChoicesTests
{
    private static readonly ListViewWords Words = new(
        "Filter by",
        "Sort by",
        filter => filter.ToString(),
        key => key.ToString(),
        label => label.ToString());

    private static ListSort Sort(ListSortKey key, ListSortDirection direction) => new(key, direction);

    /// <summary>A menu as the core sends it with Unread in force and the list sorted by sender,
    /// A on top.</summary>
    private static ListViewMenu Menu() => new(
        [
            new ListFilterItem(ListFilter.Unread, true, null),
            new ListFilterItem(ListFilter.Flagged, false, ListFilter.Flagged),
            new ListFilterItem(ListFilter.ToMe, false, ListFilter.ToMe),
            new ListFilterItem(ListFilter.HasFiles, false, ListFilter.HasFiles),
        ],
        [
            new ListSortKeyItem(ListSortKey.Date, false, Sort(ListSortKey.Date, ListSortDirection.Descending)),
            new ListSortKeyItem(ListSortKey.From, true, Sort(ListSortKey.From, ListSortDirection.Ascending)),
            new ListSortKeyItem(ListSortKey.Subject, false, Sort(ListSortKey.Subject, ListSortDirection.Ascending)),
            new ListSortKeyItem(ListSortKey.Size, false, Sort(ListSortKey.Size, ListSortDirection.Descending)),
            new ListSortKeyItem(ListSortKey.Importance, false, Sort(ListSortKey.Importance, ListSortDirection.Descending)),
            new ListSortKeyItem(ListSortKey.Flag, false, Sort(ListSortKey.Flag, ListSortDirection.Descending)),
        ],
        [
            new ListDirectionItem(ListDirectionLabel.AOnTop, true, Sort(ListSortKey.From, ListSortDirection.Ascending)),
            new ListDirectionItem(ListDirectionLabel.ZOnTop, false, Sort(ListSortKey.From, ListSortDirection.Descending)),
        ]);

    [Fact]
    public void TheMenuReadsFiltersThenSortKeysThenTheTwoDirections()
    {
        var labels = ListViewChoices.Entries(Menu(), Words).Select(entry => entry.Label);
        Assert.Equal(
            new[]
            {
                "Filter by", "Unread", "Flagged", "ToMe", "HasFiles",
                "Sort by", "Date", "From", "Subject", "Size", "Importance", "Flag",
                "AOnTop", "ZOnTop",
            },
            labels);
    }

    [Fact]
    public void ASeparatorStandsBeforeEachPartButNeverUnderAHeading()
    {
        var entries = ListViewChoices.Entries(Menu(), Words);
        var separatedBefore = entries
            .Select((entry, at) => (entry, at))
            .Where(pair => ListViewChoices.SeparatesFrom(pair.at == 0 ? null : entries[pair.at - 1], pair.entry))
            .Select(pair => pair.entry.Label);
        Assert.Equal(new[] { "Sort by", "AOnTop" }, separatedBefore);
    }

    [Fact]
    public void EveryPickSendsExactlyWhatItsItemCarries()
    {
        var entries = ListViewChoices.Entries(Menu(), Words);
        Intent? Pick(string label) => entries.Single(entry => entry.Label == label).Choose;

        // The checked filter carries no filter, so picking it again clears it (rule 3).
        Assert.Equal(new Intent.SetListFilter(null), Pick("Unread"));
        Assert.Equal(new Intent.SetListFilter(ListFilter.HasFiles), Pick("HasFiles"));
        Assert.Equal(new Intent.SetListSort(Sort(ListSortKey.Size, ListSortDirection.Descending)), Pick("Size"));
        Assert.Equal(new Intent.SetListSort(Sort(ListSortKey.From, ListSortDirection.Descending)), Pick("ZOnTop"));
    }

    [Fact]
    public void TheMarksAreTheCoresAndEachPartIsItsOwnRadioGroup()
    {
        var entries = ListViewChoices.Entries(Menu(), Words);
        Assert.Equal(new[] { "Unread", "From", "AOnTop" }, entries.Where(entry => entry.Checked).Select(entry => entry.Label));
        Assert.Equal(
            new[] { ListViewChoices.FilterGroup, ListViewChoices.KeyGroup, ListViewChoices.DirectionGroup },
            entries.Where(entry => entry.Choose is not null).Select(entry => entry.Group).Distinct());
        Assert.All(entries.Where(entry => entry.Choose is null), heading => Assert.False(heading.Checked));
    }

    [Fact]
    public void TheChipClearsTheFilterInOnePress()
    {
        Assert.Equal(new Intent.SetListFilter(null), ListViewChoices.ClearFilter());
    }

    [Fact]
    public void EveryFilterHasItsOwnGlyph()
    {
        var glyphs = new[] { ListFilter.Unread, ListFilter.Flagged, ListFilter.ToMe, ListFilter.HasFiles }
            .Select(ListViewChoices.Glyph)
            .ToList();
        Assert.DoesNotContain(string.Empty, glyphs);
        Assert.Equal(glyphs.Count, glyphs.Distinct().Count());
    }
}
