// The mail list's filter and sort menu and its chip, as the words and intents a client draws them
// with (docs/list-view.md).
//
// Nothing is decided here: each item of the core's menu carries what choosing it asks for, so a
// pick sends exactly that, and the next snapshot redraws the marks. WinUI-free and L10n-free, the
// same shape as EmptyMailboxLine: the words are passed in, which lets Mailcal.Tests link this file.

using System;
using System.Collections.Generic;
using System.Linq;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

/// <summary>One line of the menu: a section heading (no <see cref="Choose"/>) or a choice in
/// <see cref="Group"/>.</summary>
internal sealed record ListViewEntry(string Label, string Group, bool Checked, Intent? Choose);

/// <summary>The words the menu is drawn in.</summary>
internal sealed record ListViewWords(
    string FilterBy,
    string SortBy,
    Func<ListFilter, string> Filter,
    Func<ListSortKey, string> Key,
    Func<ListDirectionLabel, string> Direction);

internal static class ListViewChoices
{
    /// <summary>The radio group of each part, so a pick in one never unchecks another's.</summary>
    internal const string FilterGroup = "list-filter";
    internal const string KeyGroup = "list-sort-key";
    internal const string DirectionGroup = "list-direction";

    /// <summary>What the chip's one press sends: all the mail again.</summary>
    internal static Intent ClearFilter() => new Intent.SetListFilter(null);

    /// <summary>The menu in the order to draw it (rule 2): <i>Filter by</i> and its filters,
    /// <i>Sort by</i> and its keys, then the two directions of the chosen key, which carry no
    /// heading of their own. A separator goes before each heading and before the directions.</summary>
    internal static IReadOnlyList<ListViewEntry> Entries(ListViewMenu menu, ListViewWords words)
    {
        var entries = new List<ListViewEntry> { Heading(words.FilterBy) };
        entries.AddRange(menu.Filters.Select(item => new ListViewEntry(
            words.Filter(item.Filter), FilterGroup, item.Checked, new Intent.SetListFilter(item.Choose))));
        entries.Add(Heading(words.SortBy));
        entries.AddRange(menu.SortKeys.Select(item => new ListViewEntry(
            words.Key(item.Key), KeyGroup, item.Checked, new Intent.SetListSort(item.Choose))));
        entries.AddRange(menu.Directions.Select(item => new ListViewEntry(
            words.Direction(item.Label), DirectionGroup, item.Checked, new Intent.SetListSort(item.Choose))));
        return entries;
    }

    /// <summary>Whether a separator goes between <paramref name="previous"/> and
    /// <paramref name="next"/>: wherever the group changes, except under a heading.</summary>
    internal static bool SeparatesFrom(ListViewEntry? previous, ListViewEntry next) =>
        previous is not null && previous.Choose is not null && previous.Group != next.Group;

    /// <summary>The Segoe Fluent glyph of a filter, on its chip and its empty list
    /// (docs/icons.md): the glyphs the list's own rows and actions use for the same thing.</summary>
    internal static string Glyph(ListFilter filter) => filter switch
    {
        ListFilter.Unread => "",
        ListFilter.Flagged => "",
        ListFilter.ToMe => "",
        ListFilter.HasFiles => "",
        _ => string.Empty,
    };

    private static ListViewEntry Heading(string label) => new(label, string.Empty, false, null);
}
