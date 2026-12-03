// The contacts pane's half of MailboxModel (docs/contacts-pane.md): every account's address books,
// as the contacts snapshot carries them, and the two things a person does with them. The core
// narrows the list, marks the chosen row and remembers which groups are open; this holds the last
// snapshot's answer and nothing of its own.

using System;
using System.Collections.Generic;
using Microsoft.UI.Xaml;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    private IReadOnlyList<AddressBookGroup> _addressBooks = [];

    /// <summary>The address books under their accounts, in the core's order, from the last pull.</summary>
    internal IReadOnlyList<AddressBookGroup> AddressBooks => _addressBooks;

    /// <summary>Raised when a pull brings address books that differ from those drawn.</summary>
    internal event Action? AddressBooksChanged;

    /// <summary>The address book the list is narrowed to, or <c>null</c> for every contact.</summary>
    internal AddressBookRow? ChosenAddressBook => ContactSections.ChosenBook(_addressBooks);

    /// <summary>The list's title: the chosen book's name, so a narrowed list never passes for the
    /// whole one (rule 5).</summary>
    public string ContactsListTitle => ChosenAddressBook is { } book
        ? ContactSections.BookName(book, L10n.ContactsAddressBook())
        : L10n.ContactsTitle();

    /// <summary>The way out of a search inside one book that found nobody (rule 6).</summary>
    public Visibility ContactsSearchEverywhereVisibility =>
        ContactSections.OffersSearchEverywhere(ContactsState, ChosenAddressBook is not null)
            ? Visibility.Visible
            : Visibility.Collapsed;

    /// <summary>
    /// Narrows the list to one address book, or widens it to every contact for <c>null</c>. The
    /// core answers with a <c>Surface.Contacts</c> signal carrying the narrowed list and the marked
    /// row; the search, if any, stays.
    /// </summary>
    internal void ChooseAddressBook(AddressBookRow? book)
    {
        Log.Info(book is null ? "contacts: every address book" : "contacts: one address book");
        _app?.Dispatch(new Intent.SelectAddressBook(
            book is null ? null : new AddressBookRef(book.Account, book.Id)));
    }

    /// <summary>Opens or shuts one account's address books in the pane; the core persists it.</summary>
    internal void SetAddressBookGroupExpanded(string account, bool expanded)
    {
        Log.Info($"contacts: address book group expanded={expanded}");
        DispatchPreference(new PreferenceIntent.SetAddressBookGroupExpanded(account, expanded));
    }

    /// <summary>Takes the pulled address books. A change of chosen book re-reads where a new
    /// contact goes, since the core preselects a chosen writable book (rule 8).</summary>
    private void ApplyAddressBooks(AddressBookGroup[] groups)
    {
        if (ContactSections.SameGroups(_addressBooks, groups))
        {
            return;
        }
        var before = ChosenAddressBook;
        _addressBooks = groups;
        var after = ChosenAddressBook;
        Raise(nameof(ContactsListTitle));
        RaiseContactsListState();
        AddressBooksChanged?.Invoke();
        if (before?.Account != after?.Account || before?.Id != after?.Id)
        {
            _ = LoadContactBooksAsync();
        }
    }
}
