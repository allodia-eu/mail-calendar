// What sits around the caption's search field (docs/search.md): the scope menu at its start
// (rule 4), the recent searches under it (rules 11 and 12) and the search form at its end (rule
// 13). Each draws what the core decides and sends what is picked; none holds a rule.

using System.Collections.ObjectModel;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Allodia.Mailcal;

public sealed partial class MainWindow
{
    // The recent searches the suggestion list shows; emptied while anything is typed, since the
    // field opens its list on typing whenever it has items.
    private readonly ObservableCollection<string> _recentSearches = [];

    private void InitSearch()
    {
        SearchBox.ItemsSource = _recentSearches;
        // A press on the field it already has the focus of asks for the list too (rule 11): after
        // Escape put it away, say. Handled events included, because the field's text box handles
        // the press itself.
        SearchBox.AddHandler(UIElement.PointerReleasedEvent, new PointerEventHandler((_, _) =>
        {
            if (!SearchBox.IsSuggestionListOpen)
            {
                ShowRecentSearches();
            }
        }), handledEventsToo: true);
        SearchFormPanel.ScopePicked += (_, scope) => Model.SetSearchScope(scope);
        SearchFormPanel.SearchRequested += (_, _) => OnSearchFormSubmitted();
    }

    // The focus arriving from the keyboard or a press. Programmatic focus is the window placing
    // its first focus at launch, which is no one asking for anything.
    private void OnSearchFocused(object sender, RoutedEventArgs e)
    {
        SearchFocusFrame.Visibility = Visibility.Visible;
        if (e.OriginalSource is TextBox { FocusState: not FocusState.Programmatic })
        {
            ShowRecentSearches();
        }
    }

    // The bar keeps its focused frame while the focus only passes through the recent searches'
    // popup on its way back to the field: asked once the move has settled.
    private void OnSearchFocusLeft(object sender, RoutedEventArgs e) =>
        DispatcherQueue.TryEnqueue(() =>
        {
            if (!SearchHasFocus())
            {
                SearchFocusFrame.Visibility = Visibility.Collapsed;
            }
        });

    /// <summary>Lists the recent searches under the field, while it has the focus and is empty.</summary>
    private void ShowRecentSearches()
    {
        if (!SearchHasFocus() || SearchBox.Text.Length != 0)
        {
            return;
        }
        _recentSearches.Clear();
        foreach (var query in Model.RecentSearches())
        {
            _recentSearches.Add(query);
        }
        SearchBox.IsSuggestionListOpen =
            SearchField.OffersRecent(focused: true, SearchBox.Text, _recentSearches.Count);
    }

    private void HideRecentSearches()
    {
        _recentSearches.Clear();
        SearchBox.IsSuggestionListOpen = false;
    }

    /// <summary>A recent search's remove button: off the list on screen now, off the stored one
    /// by the core.</summary>
    private void OnForgetRecentSearch(object sender, RoutedEventArgs e)
    {
        if (sender is not FrameworkElement { Tag: string query })
        {
            return;
        }
        _recentSearches.Remove(query);
        Model.ForgetSearch(query);
        // The list is a popup of its own: a press on it takes the focus out of the field, and the
        // field shuts its list as it goes. Both are put back, the list once the shutting is done,
        // so the next one can be removed or picked at once.
        SearchBox.Focus(FocusState.Programmatic);
        DispatcherQueue.TryEnqueue(() =>
            SearchBox.IsSuggestionListOpen =
                SearchField.OffersRecent(SearchHasFocus(), SearchBox.Text, _recentSearches.Count));
    }

    // Whether the caret is in the search field: the element with the focus is inside it.
    private bool SearchHasFocus()
    {
        if (SearchBox.XamlRoot is not { } root)
        {
            return false;
        }
        for (var at = FocusManager.GetFocusedElement(root) as DependencyObject; at is not null; at = VisualTreeHelper.GetParent(at))
        {
            if (ReferenceEquals(at, SearchBox))
            {
                return true;
            }
        }
        return false;
    }

    /// <summary>Draws the core's scopes, the one in force checked. Every pick is sent, the checked
    /// one too: in the unified view All mailboxes stands for the current mailbox, and picking it
    /// there is a choice the core keeps once an account opens.</summary>
    private void OnSearchScopeMenuOpening(object? sender, object e)
    {
        SearchScopeFlyout.Items.Clear();
        if (Model.SearchScopes is not { } menu)
        {
            return;
        }
        foreach (var scope in menu.Offered)
        {
            var item = new RadioMenuFlyoutItem
            {
                Text = MailboxModel.SearchScopeLabel(scope),
                GroupName = "SearchScope",
                IsChecked = scope == menu.Chosen,
            };
            item.Click += (_, _) => Model.SetSearchScope(scope);
            SearchScopeFlyout.Items.Add(item);
        }
    }

    /// <summary>The form opens on what is in the field, read into its fields by the core.</summary>
    private void OnSearchFormOpening(object? sender, object e)
    {
        SearchFormPanel.ShowScopes(Model.SearchScopes);
        SearchFormPanel.Fill(Model.SearchFormFor(SearchFieldText()));
    }

    // What the field shows: its inner text box's text. The AutoSuggestBox's own Text catches up only
    // on the TextChanged that follows, so a form opened straight after text was set into the field
    // would otherwise open on the text before it.
    private string SearchFieldText() =>
        Inner(SearchBox) is { } box ? box.Text : SearchBox.Text;

    private static TextBox? Inner(DependencyObject parent)
    {
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
        {
            var child = VisualTreeHelper.GetChild(parent, i);
            if ((child as TextBox ?? Inner(child)) is { } box)
            {
                return box;
            }
        }
        return null;
    }

    /// <summary>The form's Search: the core writes the fields as a query, which goes into the
    /// field and runs; an empty one leaves search.</summary>
    private void OnSearchFormSubmitted()
    {
        var query = Model.SearchQueryFor(SearchFormPanel.Read());
        SearchFormFlyout.Hide();
        SearchBox.Text = query;
        HideRecentSearches();
        SubmitSearch(query);
    }
}
