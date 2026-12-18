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

    /// <summary>A snapshot was applied: the field shows a search the core started itself, as
    /// already run so it is not asked for again, and empties when that search ends.</summary>
    private void FollowSearchInForce(string? inForce)
    {
        if (_searchField.FollowCore(inForce) is not { } shown)
        {
            return;
        }
        _searchDebounce?.Stop();
        HideRecentSearches();
        SearchBox.Text = shown;
        Model.SearchQuery = shown;
    }
}
