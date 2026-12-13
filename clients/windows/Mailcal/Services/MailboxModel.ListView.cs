// The mail list's filter and sort (docs/list-view.md): the menu the core decides and the filter in
// force, for the header's button and chip and the empty panel.
//
// The words and intents are ListViewChoices, pure, and therefore gated by Mailcal.Tests; this half
// is only the property change notification the view binds to and the dispatch a pick makes.

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    private ListViewMenu? _listMenu;
    private ListFilter? _listFilter;

    /// <summary>Takes the list's view off a snapshot: the menu, which is <c>null</c> on a search
    /// and the Outbox (rule 1), and the filter in force.</summary>
    private void ApplyListView(MailboxListSnapshot snapshot)
    {
        var menuChanged = (_listMenu is null) != (snapshot.ListMenu is null);
        _listMenu = snapshot.ListMenu;
        var filterChanged = Set(ref _listFilter, snapshot.ListView.Filter);
        if (menuChanged)
        {
            Raise(nameof(HasListMenu));
        }
        if (menuChanged || filterChanged)
        {
            Raise(nameof(ListFilterChipVisible));
            Raise(nameof(ListFilterText));
            Raise(nameof(ListFilterGlyph));
        }
    }

    /// <summary>The menu as the core last decided it, read when the flyout opens.</summary>
    internal ListViewMenu? ListMenu => _listMenu;

    /// <summary>Whether the list offers the filter and sort button at all.</summary>
    public bool HasListMenu => _listMenu is not null;

    /// <summary>Whether the chip stands beside the button: a filter is in force (rule 4).</summary>
    public bool ListFilterChipVisible => _listMenu is not null && _listFilter is not null;

    /// <summary>The chip's name for the filter in force (empty when none is).</summary>
    public string ListFilterText => _listFilter is { } filter ? ListFilterLabel(filter) : string.Empty;

    /// <summary>The chip's glyph for the filter in force (empty when none is).</summary>
    public string ListFilterGlyph =>
        _listFilter is { } filter ? ListViewChoices.Glyph(filter) : string.Empty;

    /// <summary>The words the menu is drawn in.</summary>
    internal static ListViewWords ListViewWords() => new(
        L10n.ListViewFilterBy(),
        L10n.ListViewSortBy(),
        ListFilterLabel,
        key => key switch
        {
            ListSortKey.From => L10n.ListSortFrom(),
            ListSortKey.Subject => L10n.ListSortSubject(),
            ListSortKey.Size => L10n.ListSortSize(),
            ListSortKey.Importance => L10n.ListSortImportance(),
            ListSortKey.Flag => L10n.ListSortFlag(),
            _ => L10n.ListSortDate(),
        },
        label => label switch
        {
            ListDirectionLabel.OldestOnTop => L10n.ListOrderOldestOnTop(),
            ListDirectionLabel.AOnTop => L10n.ListOrderAOnTop(),
            ListDirectionLabel.ZOnTop => L10n.ListOrderZOnTop(),
            ListDirectionLabel.SmallestOnTop => L10n.ListOrderSmallestOnTop(),
            ListDirectionLabel.LargestOnTop => L10n.ListOrderLargestOnTop(),
            ListDirectionLabel.LowOnTop => L10n.ListOrderLowOnTop(),
            ListDirectionLabel.HighOnTop => L10n.ListOrderHighOnTop(),
            ListDirectionLabel.UnflaggedOnTop => L10n.ListOrderUnflaggedOnTop(),
            ListDirectionLabel.FlaggedOnTop => L10n.ListOrderFlaggedOnTop(),
            _ => L10n.ListOrderNewestOnTop(),
        });

    /// <summary>A filter's name, on the menu, the chip and nowhere else.</summary>
    internal static string ListFilterLabel(ListFilter filter) => filter switch
    {
        ListFilter.Flagged => L10n.ListFilterFlagged(),
        ListFilter.ToMe => L10n.ListFilterToMe(),
        ListFilter.HasFiles => L10n.ListFilterHasFiles(),
        _ => L10n.ListFilterUnread(),
    };

    /// <summary>The sentence for a list the filter emptied (rule 10).</summary>
    private static string ListEmptyFiltered(ListFilter filter) => filter switch
    {
        ListFilter.Flagged => L10n.ListEmptyFlagged(),
        ListFilter.ToMe => L10n.ListEmptyToMe(),
        ListFilter.HasFiles => L10n.ListEmptyHasFiles(),
        _ => L10n.ListEmptyUnread(),
    };

    /// <summary>Sends what a menu item or the chip asks for; the next snapshot redraws both.</summary>
    internal void SetListView(Intent intent) => _app?.Dispatch(intent);
}
