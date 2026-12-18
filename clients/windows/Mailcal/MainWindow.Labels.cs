// A label pressed on a row or in a reading header (docs/labels.md rule 29): the core searches the
// label's account for it, and the search field opens showing the query the core runs, which the
// client never writes (docs/search.md rule 15).

namespace Allodia.Mailcal;

public sealed partial class MainWindow
{
    /// <summary>Searches for the mail carrying <paramref name="label"/> within
    /// <paramref name="account"/>, in the mailbox, whichever window the label was pressed in.</summary>
    internal void SearchLabel(string account, string label)
    {
        Model.ShowMail();
        Model.SearchLabel(account, label);
    }

    /// <summary>The core started a pressed label's search: the field shows its query, as already
    /// run, so the field does not ask for it again.</summary>
    private void ShowLabelSearch(string query)
    {
        _searchDebounce?.Stop();
        _searchField.Adopted(query);
        HideRecentSearches();
        SearchBox.Text = query;
        Model.SearchQuery = query;
    }
}
