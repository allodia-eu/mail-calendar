// The Move submenu of the row menu and the command bar (docs/row-actions.md rule 11,
// docs/folder-pane.md rule 24) apart from any WinUI type, so Mailcal.Tests can pin it: the tree
// the core's flat list of folders nests into, each item's automation id and accessible name, and
// what a pick sends. The core decides every folder, its order and whether it responds.

using System;
using System.Collections.Generic;
using System.Linq;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

/// <summary>
/// One entry of the Move submenu: a folder, and the folders the tree draws inside it. A recent
/// folder holds none.
/// </summary>
internal sealed record MoveEntry(SubmenuItem Item, MoveFolder Folder, IReadOnlyList<MoveEntry> Inside);

/// <summary>What a pick in the Move submenu sends: the rows into <paramref name="Key"/> of
/// <paramref name="Account"/>.</summary>
internal sealed record MovePick(string Account, string Key);

internal static class MoveSubmenuRules
{
    /// <summary>
    /// The submenu's sections, each a list of entries: the recent folders as they come, and the
    /// tree nested by <c>parent</c>, in the core's order. A folder whose parent is not listed is
    /// drawn at the top rather than lost.
    /// </summary>
    internal static IReadOnlyList<IReadOnlyList<MoveEntry>> Sections(RowSubmenu submenu) =>
        submenu.Sections.Select(section => Section(section.Items)).Where(entries => entries.Count > 0).ToList();

    private static IReadOnlyList<MoveEntry> Section(SubmenuItem[] items)
    {
        var recent = items.OfType<SubmenuItem.RecentFolder>()
            .Select(item => new MoveEntry(item, item.Recent, []))
            .ToList();
        var tree = items.OfType<SubmenuItem.Folder>().ToList();
        var keys = tree.Select(item => item.FolderValue.Key).ToHashSet();
        var inside = tree
            .Where(item => item.FolderValue.Parent is { } parent && keys.Contains(parent))
            .ToLookup(item => item.FolderValue.Parent!);
        // A chain that loops has no top and is never reached, so the walk cannot run forever.
        IReadOnlyList<MoveEntry> Level(IEnumerable<SubmenuItem.Folder> level) =>
            level.Select(item => new MoveEntry(item, item.FolderValue, Level(inside[item.FolderValue.Key]))).ToList();
        var top = tree.Where(item => item.FolderValue.Parent is not { } parent || !keys.Contains(parent));
        return [.. recent, .. Level(top)];
    }

    /// <summary>The automation id an item is found by: a recent folder's, a folder's own pick, and
    /// the submenu a folder holding others opens.</summary>
    internal static string AutomationId(MoveEntry entry) => entry.Item is SubmenuItem.RecentFolder
        ? $"MoveMenuRecent_{entry.Folder.Key}"
        : $"MoveMenu_{entry.Folder.Key}";

    /// <inheritdoc cref="AutomationId(MoveEntry)"/>
    internal static string OpensId(MoveEntry entry) => $"MoveMenuOpen_{entry.Folder.Key}";

    /// <summary>The folder's name as the pane words it, by <paramref name="words"/>: a role's word,
    /// otherwise its own name.</summary>
    internal static string Name(MoveFolder folder, Func<FolderRole?, string, string> words) =>
        words(folder.Role, folder.Name);

    /// <summary>Its accessible name: the folders it sits in and its own name, each as the pane names
    /// it, <c>Projects / Clients / Acme</c>.</summary>
    internal static string Path(MoveFolder folder, Func<FolderRole?, string, string> words) =>
        string.Join(" / ", folder.Path.Select(step => words(step.Role, step.Name)).Append(Name(folder, words)));

    /// <summary>Whether choosing the folder itself moves anything.</summary>
    internal static bool Responds(MoveFolder folder) => folder.Destination && folder.Enabled;

    /// <summary>What picking <paramref name="entry"/> over <paramref name="rows"/> sends, or
    /// <c>null</c> where the folder does not respond or the rows name no account.</summary>
    internal static MovePick? Pick(MoveEntry entry, IReadOnlyList<SelectedRow> rows) =>
        Responds(entry.Folder) && LabelsSubmenuRules.Account(rows) is { } account
            ? new MovePick(account, entry.Folder.Key)
            : null;
}
