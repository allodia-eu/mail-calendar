// The A–Z grouping of the contacts list, the merge-disclosure gate, and the account labelling the
// detail pane's provenance rides on.
//
// The core decides which section each person files under (`ContactRow.Section`), including that an
// accented letter is a letter, and that everything else collects in one `#` bucket rather than each
// symbol minting its own. This turns that flat ordered list into the headers the list draws, and
// does nothing else: no sorting, no re-bucketing, no matching. All three live in the core precisely
// so that four clients cannot disagree about them.
//
// Plain BCL (the generated FFI records are data, and Mailcal.Tests links them), so every rule here
// is a check that can fail rather than a comment in a view.

using System.Collections.Generic;
using System.Linq;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

/// <summary>What the contacts list column has to show.</summary>
internal enum ContactsListState
{
    /// <summary>People to render.</summary>
    Rows,

    /// <summary>Nothing has synced yet (no search is narrowing it).</summary>
    NoContacts,

    /// <summary>A search is active and matched nobody.</summary>
    NoResults,

    /// <summary>The list is narrowed to an address book that holds nobody, and no search is
    /// narrowing it further (docs/contacts-pane.md, rule 6).</summary>
    BookEmpty,
}

/// <summary>The contacts list's pure decisions: section headers, the merge disclosure, provenance labels,
/// and the address book the list is narrowed to.</summary>
internal static class ContactSections
{
    /// <summary>
    /// The A–Z header to draw above the row at <paramref name="index"/>, or <c>null</c> when the
    /// previous row already carries it.
    /// </summary>
    /// <remarks>
    /// Compares with the PREVIOUS row rather than re-bucketing by key: the core hands back one flat
    /// ordered list, and re-grouping it here would be a second ordering that could disagree with the
    /// first, the same reason the Android list decides a header by comparing with the row above.
    /// Order in, order out.
    /// </remarks>
    internal static string? HeaderFor(IReadOnlyList<ContactRow> rows, int index)
    {
        if (index < 0 || index >= rows.Count)
        {
            return null;
        }
        if (index == 0)
        {
            return rows[index].Section;
        }
        return rows[index - 1].Section == rows[index].Section ? null : rows[index].Section;
    }

    /// <summary>
    /// Whether a row must disclose that it is a merge ("In N accounts").
    /// </summary>
    /// <remarks>
    /// Only above one. "In 1 accounts" on every ordinary contact is noise, and ungrammatical noise,
    /// docs/contacts.md §1. The count is of distinct <em>accounts</em>, which the core already
    /// collapsed to; a client must not recount from the source cards.
    /// </remarks>
    internal static bool DisclosesAccounts(uint accountCount) => accountCount > 1;

    /// <summary>
    /// Whether the whole person spans several accounts, so the detail pane's per-value provenance
    /// tags are worth showing.
    /// </summary>
    /// <remarks>
    /// With only one account there is nothing to disambiguate, so the tags are suppressed rather
    /// than repeating the same account name down the screen.
    /// </remarks>
    internal static bool SpansSeveralAccounts(ContactDetail detail) => detail.Accounts.Length > 1;

    /// <summary>
    /// The address the user knows account <paramref name="id"/> by, falling back to the id itself.
    /// </summary>
    /// <remarks>
    /// The core's ids are internal (<c>alice@test.local@jmap:127.0.0.1:18080</c>); showing one is
    /// both ugly and a leak of how ids are built. An id whose account has since been removed falls
    /// back to itself rather than vanishing, a value with no visible source is worse than an ugly one.
    /// </remarks>
    internal static string AccountLabel(string id, IReadOnlyDictionary<string, string> labels) =>
        labels.TryGetValue(id, out var label) ? label : id;

    /// <summary>The accounts carrying one value, joined for a provenance caption.</summary>
    internal static string AccountLabels(
        IReadOnlyList<string> ids,
        IReadOnlyDictionary<string, string> labels) =>
        string.Join(", ", ids.Select(id => AccountLabel(id, labels)));

    /// <summary>
    /// Which of the list column's states to show.
    /// </summary>
    /// <remarks>
    /// The empty states are deliberately different sentences: telling someone who has just
    /// searched "No contacts yet" reads as though theirs had vanished, and telling someone looking
    /// at one empty address book the same reads as though every other book had.
    /// </remarks>
    internal static ContactsListState ListState(int rowCount, string query, bool narrowed)
    {
        if (rowCount > 0)
        {
            return ContactsListState.Rows;
        }
        if (!string.IsNullOrWhiteSpace(query))
        {
            return ContactsListState.NoResults;
        }
        return narrowed ? ContactsListState.BookEmpty : ContactsListState.NoContacts;
    }

    /// <summary>
    /// Whether the empty list offers to search every contact: a search inside one address book that
    /// found nobody (docs/contacts-pane.md, rule 6).
    /// </summary>
    internal static bool OffersSearchEverywhere(ContactsListState state, bool narrowed) =>
        narrowed && state == ContactsListState.NoResults;

    /// <summary>The address book the core narrowed the list to, or <c>null</c> for every contact.</summary>
    internal static AddressBookRow? ChosenBook(IReadOnlyList<AddressBookGroup> groups) =>
        groups.SelectMany(group => group.Books).FirstOrDefault(book => book.Selected);

    /// <summary>
    /// Whether two pulls hold the same address books, field by field.
    /// </summary>
    /// <remarks>
    /// The generated records hold arrays, which a record compares by reference, so every pull would
    /// otherwise differ and the pane would redraw, losing keyboard focus, on each search keystroke.
    /// </remarks>
    internal static bool SameGroups(IReadOnlyList<AddressBookGroup> a, IReadOnlyList<AddressBookGroup> b) =>
        a.Count == b.Count
        && a.Zip(b).All(pair => pair.First.Account == pair.Second.Account
            && pair.First.Address == pair.Second.Address
            && pair.First.Expanded == pair.Second.Expanded
            && pair.First.Books.SequenceEqual(pair.Second.Books));

    /// <summary>A book's name, or <paramref name="unnamed"/> for one the server gave none.</summary>
    internal static string BookName(AddressBookRow book, string unnamed) =>
        string.IsNullOrEmpty(book.Name) ? unnamed : book.Name;
}
