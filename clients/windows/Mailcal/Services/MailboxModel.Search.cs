// Mail search around the caption's field (docs/search.md): the scope menu the core decides, the
// recent searches under the field, the search form's conversions, and the intents each sends.
//
// Every rule is the core's. Which intent a change in the field is decides SearchField, pure and
// gated by Mailcal.Tests; this half holds the core's menu for the view and crosses the boundary.

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    private SearchScopeMenu? _searchScopes;

    /// <summary>Takes the search state off a snapshot: how far back it looked, and the scopes on
    /// offer with the one in force.</summary>
    private void ApplySearch(MailboxListSnapshot snapshot)
    {
        SearchHorizon = snapshot.SearchHorizon;
        FollowRowLabels();
        if (!SearchField.SameMenu(_searchScopes, snapshot.SearchScopes))
        {
            _searchScopes = snapshot.SearchScopes;
            Raise(nameof(SearchScopeText));
        }
    }

    /// <summary>The scope menu as the core last decided it, read when the menu or the form
    /// opens; <c>null</c> before the first snapshot.</summary>
    internal SearchScopeMenu? SearchScopes => _searchScopes;

    /// <summary>The scope in force, named on the menu's button (rule 4).</summary>
    public string SearchScopeText =>
        SearchScopeLabel(_searchScopes?.Chosen ?? SearchScope.CurrentMailbox);

    /// <summary>A scope's name, in the menu and the form's Search in.</summary>
    internal static string SearchScopeLabel(SearchScope scope) => scope switch
    {
        SearchScope.CurrentFolder => L10n.SearchScopeCurrentFolder(),
        SearchScope.Subfolders => L10n.SearchScopeSubfolders(),
        SearchScope.CurrentMailbox => L10n.SearchScopeCurrentMailbox(),
        _ => L10n.SearchScopeAllMailboxes(),
    };

    /// <summary>A date preset's name, in the form's Date.</summary>
    internal static string SearchDateLabel(SearchDate date) => date switch
    {
        SearchDate.Today => L10n.SearchDateToday(),
        SearchDate.Last7Days => L10n.SearchDateLast7Days(),
        SearchDate.Last30Days => L10n.SearchDateLast30Days(),
        SearchDate.Last12Months => L10n.SearchDateLast12Months(),
        _ => L10n.SearchDateAny(),
    };

    /// <summary>Runs <paramref name="query"/>, or leaves search (<c>null</c>), as typed.</summary>
    public void Search(string? query) =>
        _app?.Dispatch(new Intent.Search(string.IsNullOrEmpty(query) ? null : query));

    /// <summary>Runs <paramref name="query"/> now and has the core remember it (rule 11).</summary>
    internal void SubmitSearch(string query) => _app?.Dispatch(new Intent.SubmitSearch(query));

    /// <summary>Takes <paramref name="query"/> off the recent searches (rule 12).</summary>
    internal void ForgetSearch(string query) => _app?.Dispatch(new Intent.ForgetSearch(query));

    /// <summary>Narrows or widens search. Sent for every pick, the scope already in force too: in
    /// the unified view All mailboxes stands for the current mailbox, and the core decides.</summary>
    internal void SetSearchScope(SearchScope scope) => _app?.Dispatch(new Intent.SetSearchScope(scope));

    /// <summary>The recent searches, newest first, as the core keeps them. Read from memory.</summary>
    internal IReadOnlyList<string> RecentSearches() => _app?.RecentSearches() ?? [];

    /// <summary>What is in the field, read into the form's fields (rule 13).</summary>
    internal SearchForm SearchFormFor(string query) =>
        _app?.SearchForm(query) ?? new SearchForm(string.Empty, string.Empty, string.Empty, string.Empty, SearchDate.Any, false);

    /// <summary>The query the form's fields ask for, as it could have been typed.</summary>
    internal string SearchQueryFor(SearchForm form) => _app?.SearchQuery(form) ?? string.Empty;
}
