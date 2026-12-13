// The search form's fields: see SearchFormPanel.xaml. It holds no rule: what the fields mean as a
// query, and what a query means as fields, are the core's (MailcalApp.SearchQuery, SearchForm).

using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using uniffi.mailcal_bindings;
using Windows.System;

namespace Allodia.Mailcal.Views;

/// <summary>The search form shown from the search field's end.</summary>
public sealed partial class SearchFormPanel : UserControl
{
    private readonly SearchDate[] _dates = MailcalBindingsMethods.SearchDates();
    private SearchScope[] _scopes = [];
    // Set while the scope list is redrawn from the core, so the redraw is not sent back as a pick.
    private bool _drawing;

    /// <summary>Initialises the form.</summary>
    public SearchFormPanel()
    {
        InitializeComponent();
        foreach (var date in _dates)
        {
            DateBox.Items.Add(Services.MailboxModel.SearchDateLabel(date));
        }
    }

    /// <summary>A scope picked in Search in.</summary>
    internal event EventHandler<SearchScope>? ScopePicked;

    /// <summary>The form's Search, or Enter in one of its fields.</summary>
    internal event EventHandler? SearchRequested;

    /// <summary>Fills the fields from <paramref name="form"/>, as the form opens.</summary>
    internal void Fill(SearchForm form)
    {
        FromBox.Text = form.From;
        ToBox.Text = form.To;
        SubjectBox.Text = form.Subject;
        KeywordsBox.Text = form.Keywords;
        DateBox.SelectedIndex = Math.Max(0, Array.IndexOf(_dates, form.Date));
        HasFilesSwitch.IsOn = form.HasAttachment;
    }

    /// <summary>Draws Search in from the core's menu, checking the scope in force.</summary>
    internal void ShowScopes(SearchScopeMenu? menu)
    {
        _drawing = true;
        try
        {
            _scopes = menu?.Offered ?? [];
            ScopeBox.Items.Clear();
            foreach (var scope in _scopes)
            {
                ScopeBox.Items.Add(Services.MailboxModel.SearchScopeLabel(scope));
            }
            ScopeBox.SelectedIndex = menu is null ? -1 : Array.IndexOf(_scopes, menu.Chosen);
        }
        finally
        {
            _drawing = false;
        }
    }

    /// <summary>What the fields hold.</summary>
    internal SearchForm Read() => new(
        FromBox.Text,
        ToBox.Text,
        SubjectBox.Text,
        KeywordsBox.Text,
        DateBox.SelectedIndex >= 0 && DateBox.SelectedIndex < _dates.Length ? _dates[DateBox.SelectedIndex] : SearchDate.Any,
        HasFilesSwitch.IsOn);

    private void OnScopeChanged(object sender, SelectionChangedEventArgs e)
    {
        var at = ScopeBox.SelectedIndex;
        if (!_drawing && at >= 0 && at < _scopes.Length)
        {
            ScopePicked?.Invoke(this, _scopes[at]);
        }
    }

    private void OnSearch(object sender, RoutedEventArgs e) => SearchRequested?.Invoke(this, EventArgs.Empty);

    private void OnKeyDown(object sender, KeyRoutedEventArgs e)
    {
        // Enter in a text field searches, as a form's default button would; the lists and the
        // switch keep their own Enter.
        if (e.Key == VirtualKey.Enter && e.OriginalSource is TextBox)
        {
            e.Handled = true;
            SearchRequested?.Invoke(this, EventArgs.Empty);
        }
    }
}
