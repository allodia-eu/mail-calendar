// The search field in the window's top row: how wide it is, what typing in it does, and when the
// core hears about it. Split out of MainWindow.xaml.cs so the shell file stays about the shell; the
// scope menu, the recent searches and the form around it are MainWindow.SearchMenus.cs.
//
// The field is the WINDOW's, not the message list's. Its default scope is a whole mailbox and every
// mailbox is one choice away (docs/search.md, rules 2 and 4), so a control drawn over one column was
// acting on more than it; the caption is the only row here whose centre is not a pane's.

using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Allodia.Mailcal;

public sealed partial class MainWindow
{
    // How long the field stays quiet before the core is asked, matching macOS, Android and Linux
    // so a search costs the same on every platform.
    private static readonly TimeSpan SearchDebounce = TimeSpan.FromMilliseconds(250);

    private readonly SearchField _searchField = new();
    private DispatcherTimer? _searchDebounce;
    private string _pendingSearch = string.Empty;

    // What the caption's leading cluster takes: the pane toggle, the app icon and the app's name.
    // The name is localised and injected (docs/branding.md), so this is a floor rather than a
    // measurement, and it is the field that yields when the two would meet.
    private const double CaptionLeadingClusterDip = 240;

    // The field with its scope menu and form button never shrinks past the point where a subject
    // line is unreadable in it, and never grows into the full-width bar that reads as a browser's
    // address bar rather than a search.
    private const double SearchFieldMinDip = 400;
    private const double SearchFieldMaxDip = 680;

    /// <summary>
    /// Sizes the caption's search field, from the window it is in.
    /// </summary>
    /// <remarks>
    /// Set rather than bound, because there is nothing here to bind against: the field is centred
    /// over the whole caption, so what bounds it is what sits beside it, and the budget is what is
    /// left once the leading cluster is cleared on BOTH sides. Twice the nearer neighbour, not the
    /// sum of the two, because a centred control cannot take more room on one side than the other.
    /// </remarks>
    private void OnTitleBarSizeChanged(object sender, SizeChangedEventArgs e) =>
        SearchGroup.Width = Math.Clamp(
            e.NewSize.Width - (2 * CaptionLeadingClusterDip),
            SearchFieldMinDip,
            SearchFieldMaxDip);

    private void OnSearchChanged(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args)
    {
        // Moving through the recent searches writes each into the field; that is a highlight, not
        // a query. Typed input and the built-in clear (X) button, a ProgrammaticChange, are both
        // acted on, or clearing the box would leave search mode stuck on.
        if (args.Reason == AutoSuggestionBoxTextChangeReason.SuggestionChosen)
        {
            return;
        }
        var query = sender.Text;
        // The list's header re-labels itself for the search context immediately, whatever the
        // query costs: the header describes the field, not the results.
        Model.SearchQuery = query;
        if (string.IsNullOrEmpty(query))
        {
            // Leaving search is a navigation, not a query: never made to wait. Emptied by hand,
            // the field offers the recent searches again (rule 11).
            _searchDebounce?.Stop();
            AskCore(_searchField.Typed(query), query);
            ShowRecentSearches();
            return;
        }
        HideRecentSearches();
        ScheduleSearch(query);
    }

    /// <summary>Enter in the field, its search button, or a recent search picked: run it now and
    /// have the core remember it, rather than after the debounce.</summary>
    private void OnSearchSubmitted(AutoSuggestBox sender, AutoSuggestBoxQuerySubmittedEventArgs args)
    {
        var query = args.ChosenSuggestion as string ?? args.QueryText;
        HideRecentSearches();
        if (args.ChosenSuggestion is not null)
        {
            sender.Text = query;
            // The list is a popup of its own, and a press on it leaves the focus on the window's
            // first stop as it closes; the caret belongs back in the field, to refine the search.
            // Programmatic, so it does not ask for the recent searches again.
            sender.Focus(FocusState.Programmatic);
        }
        SubmitSearch(query);
    }

    /// <summary>Runs <paramref name="query"/> now and has the core remember it; a blank one leaves
    /// search instead. The field already says <paramref name="query"/>.</summary>
    private void SubmitSearch(string query)
    {
        _searchDebounce?.Stop();
        Model.SearchQuery = query;
        AskCore(_searchField.Submitted(query), query);
    }

    private void AskCore(SearchAsk ask, string query)
    {
        switch (ask)
        {
            case SearchAsk.Search:
                Model.Search(query);
                break;
            case SearchAsk.Leave:
                Model.Search(null);
                break;
            case SearchAsk.Submit:
                Model.SubmitSearch(query);
                break;
            case SearchAsk.Nothing:
            default:
                break;
        }
    }

    // Restart the debounce; the tick fires on the UI thread, where a dispatched intent belongs.
    // A search is a full-text query per account plus a store read per hit (docs/search.md,
    // "Typing does not mean searching"), so the core is asked once, when the typing stops, rather
    // than once per keystroke.
    private void ScheduleSearch(string query)
    {
        _pendingSearch = query;
        if (_searchDebounce is null)
        {
            _searchDebounce = new DispatcherTimer { Interval = SearchDebounce };
            _searchDebounce.Tick += (_, _) =>
            {
                _searchDebounce!.Stop();
                AskCore(_searchField.Settled(_pendingSearch, SearchBox.Text), _pendingSearch);
            };
        }
        _searchDebounce.Stop();
        _searchDebounce.Start();
    }
}
