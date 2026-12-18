// What the caption's search field asks the core for (docs/search.md, rules 10 and 11), and when it
// offers the recent searches under it.
//
// The search itself is the core's: the query, the scope, which searches are recent and what the
// form's fields mean as a query. This only decides which intent a change in the field is, so the
// field cannot ask twice for the text it already asked for: a picked search or a submitted form is
// written into the field, and the field's own debounce then reports that same text again.
//
// WinUI-free AND L10n-free on purpose, so Mailcal.Tests can link it.

using System.Linq;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

/// <summary>What a change in the search field asks the core for.</summary>
internal enum SearchAsk
{
    /// <summary>Nothing: the core already has this text, or there was no search to leave.</summary>
    Nothing,

    /// <summary><c>Intent.Search(query)</c>: typing, once it has settled.</summary>
    Search,

    /// <summary><c>Intent.Search(null)</c>: the field is empty, so search is left.</summary>
    Leave,

    /// <summary><c>Intent.SubmitSearch(query)</c>: run now and remember it.</summary>
    Submit,
}

/// <summary>The search field's state: the text the core was last asked about.</summary>
internal sealed class SearchField
{
    private string _query = string.Empty;

    /// <summary>The text the core was last asked about.</summary>
    internal string Query => _query;

    /// <summary>Whether a search is running. Blank, not empty: the core reads a whitespace-only
    /// query as no search at all.</summary>
    internal bool IsActive => !string.IsNullOrWhiteSpace(_query);

    /// <summary>The field holds <paramref name="text"/> once typing has settled, or at once when it
    /// was emptied.</summary>
    internal SearchAsk Typed(string text)
    {
        if (text == _query)
        {
            return SearchAsk.Nothing;
        }
        var wasActive = IsActive;
        _query = text;
        if (IsActive)
        {
            return SearchAsk.Search;
        }
        return wasActive ? SearchAsk.Leave : SearchAsk.Nothing;
    }

    /// <summary>The core ran <paramref name="text"/> itself (a pressed label, docs/search.md rule
    /// 15), and the field now shows it: the core is not asked for it again.</summary>
    internal void Adopted(string text) => _query = text;

    /// <summary>Enter in the field, a recent search picked, or the form's Search, with
    /// <paramref name="text"/>. A blank one is the field emptied, not a search to remember.</summary>
    internal SearchAsk Submitted(string text)
    {
        if (string.IsNullOrWhiteSpace(text))
        {
            return Typed(text);
        }
        _query = text;
        return SearchAsk.Submit;
    }

    /// <summary>Whether the recent searches show under the field: it has the focus, it is empty,
    /// and there is one to show.</summary>
    internal static bool OffersRecent(bool focused, string text, int recent) =>
        focused && text.Length == 0 && recent > 0;

    /// <summary>Whether two scope menus offer and check the same: the generated record compares
    /// its array by reference, so a fresh snapshot would always differ.</summary>
    internal static bool SameMenu(SearchScopeMenu? a, SearchScopeMenu? b) =>
        a is null || b is null
            ? a is null && b is null
            : a.Chosen == b.Chosen && a.Offered.SequenceEqual(b.Offered);
}
