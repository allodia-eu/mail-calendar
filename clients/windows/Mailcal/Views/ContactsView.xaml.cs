// The contacts surface's wiring: the search field, the list selection, opening one person, and
// the create, edit and delete affordances beside them.
//
// Deliberately thin. Everything that can be *wrong* about this screen, which row starts an A–Z
// section, whether a row must disclose that it is a merge, which of the two empty states applies,
// and how an account id becomes an address the user recognises, lives in Services/ContactSections.cs
// and is tested headlessly in Mailcal.Tests. What is here is wiring.
//
// Opening a person is awaited OFF the UI thread (MailboxModel.OpenContactAsync): `contact_detail` is
// network-free but blocks on the core's runtime and lands on the store's connection thread, so a
// click made while a sync holds that connection would otherwise stall the window.

using System.Threading.Tasks;
using Allodia.Mailcal.Dialogs;
using Allodia.Mailcal.Services;
using Allodia.Mailcal.ViewModels;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

/// <summary>The contacts detail view: the A–Z people list beside one person's detail.</summary>
public sealed partial class ContactsView : UserControl
{
    /// <summary>The row the user picked, so the highlight survives a snapshot reconcile.</summary>
    private string? _selectedRowId;

    /// <summary>Suppresses the search dispatch while the field is being cleared programmatically.</summary>
    private bool _settingSearchText;

    /// <summary>The shared app model (set by the host via <see cref="Init"/>).</summary>
    public MailboxModel? Model { get; private set; }

    /// <summary>Initialises the control.</summary>
    public ContactsView() => this.InitializeComponent();

    /// <summary>Binds the view to the shared model.</summary>
    public void Init(MailboxModel model)
    {
        Model = model;
        // A refresh replaces row objects in place, which drops the ListView's selection; re-apply it
        // from the id the user actually picked, so a background address-book sync doesn't unhighlight
        // the person whose detail is on screen beside it.
        model.Contacts.CollectionChanged += (_, _) => RestoreSelection();
    }

    /// <summary>
    /// Called as Contacts comes on screen: empties the search field.
    /// </summary>
    /// <remarks>
    /// The other half of the same action, clearing the query in the <b>core</b>, is
    /// <see cref="MailboxModel.ShowContacts"/>'s. Both are needed: the field is view state, the query
    /// is the core's, and either left behind is a narrowing the user can no longer see. The dispatch
    /// is suppressed here so exactly one clear reaches the core.
    /// </remarks>
    public void OnShown()
    {
        _settingSearchText = true;
        SearchBox.Text = string.Empty;
        _settingSearchText = false;
        ClearSearchButton.Visibility = Visibility.Collapsed;
        // Read here rather than when the New button is pressed, because the answer decides
        // whether that button exists at all. Fire-and-forget: it hops off the UI thread.
        _ = Model?.LoadContactBooksAsync();
    }

    private async void OnNewContact(object sender, RoutedEventArgs e)
    {
        if (Model is null)
        {
            return;
        }
        await ShowEditorAsync(null, Blank(), Model.ContactBooks);
    }

    /// <summary>
    /// The Edit button beside an open person.
    /// </summary>
    /// <remarks>
    /// One editable card opens straight into the form. Several is a question only the user can
    /// answer, because a person is several accounts' cards and an edit writes to exactly one of
    /// them (docs/contacts.md §3).
    /// </remarks>
    private async void OnEditContact(object sender, RoutedEventArgs e)
    {
        if (Model?.OpenedContact is not { } person)
        {
            return;
        }
        var cards = Model.EditableCardsOf(person);
        if (await PickCardAsync(ContactCardChoiceDialog.ToEdit(cards), cards) is not { } card)
        {
            return;
        }
        // Seeded from the CARD and never from the person on screen: the person is a merge, so its
        // values belong to different accounts' cards, and saving them into one would file the work
        // address book's details in the personal one. A card that has gone since the click opens
        // no editor: seeding one from nothing would offer to save a blank card over it.
        var seed = await Model.ContactCardAsync(person.Id, card.Account, card.Card);
        if (seed is null)
        {
            return;
        }
        await ShowEditorAsync(
            new EditedCard(person.Id, card.Account, card.Card),
            seed,
            System.Array.Empty<ContactBookChoice>());
    }

    /// <summary>
    /// The Delete button beside an open person.
    /// </summary>
    /// <remarks>
    /// Deletes one account's card, never the person: with several, the user picks which, and the
    /// confirmation names that account whichever way it was reached (docs/contacts.md §3).
    /// </remarks>
    private async void OnDeleteContact(object sender, RoutedEventArgs e)
    {
        if (Model?.OpenedContact is not { } person)
        {
            return;
        }
        var cards = Model.EditableCardsOf(person);
        if (await PickCardAsync(ContactCardChoiceDialog.ToDelete(cards), cards) is not { } card)
        {
            return;
        }
        var confirm = new ContactDeleteDialog(card.Label) { XamlRoot = XamlRoot };
        if (await DialogHelper.ShowAsync(confirm) == ContentDialogResult.Primary)
        {
            Model.DeleteContact(person.Id, card.Account, card.Card);
        }
    }

    /// <summary>The one card, or the one the user picks among several; <c>null</c> for none or a
    /// cancelled question.</summary>
    private async Task<ContactCardChoice?> PickCardAsync(
        ContactCardChoiceDialog chooser,
        System.Collections.Generic.IReadOnlyList<ContactCardChoice> cards)
    {
        if (cards.Count <= 1)
        {
            return cards.Count == 0 ? null : cards[0];
        }
        chooser.XamlRoot = XamlRoot;
        return await DialogHelper.ShowAsync(chooser) == ContentDialogResult.Primary
            ? chooser.Picked
            : null;
    }

    private async Task ShowEditorAsync(
        EditedCard? editing,
        ContactEdit seed,
        System.Collections.Generic.IReadOnlyList<ContactBookChoice> books)
    {
        var editor = new ContactEditorDialog(editing, seed, books) { XamlRoot = XamlRoot };
        if (await DialogHelper.ShowAsync(editor) == ContentDialogResult.Primary
            && editor.Intent is { } intent)
        {
            Model?.SaveContact(intent);
        }
    }

    /// <summary>An empty form. The core's own defaults; nothing here invents a value.</summary>
    private static ContactEdit Blank() =>
        new(string.Empty, string.Empty, string.Empty, string.Empty, [], []);

    private void OnSearchChanged(object sender, TextChangedEventArgs e)
    {
        ClearSearchButton.Visibility =
            SearchBox.Text.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        if (_settingSearchText)
        {
            return;
        }
        // Into the CORE, not a filter over the loaded rows: the core matches name, email, phone,
        // organisation and title, so every client narrows identically.
        Model?.SearchContacts(SearchBox.Text);
    }

    private void OnClearSearch(object sender, RoutedEventArgs e) => SearchBox.Text = string.Empty;

    /// <summary>Widens a search that found nobody in the chosen book to every contact, keeping the
    /// search (docs/contacts-pane.md, rule 6).</summary>
    private void OnSearchEverywhere(object sender, RoutedEventArgs e) => Model?.ChooseAddressBook(null);

    private void OnPersonSelected(object sender, SelectionChangedEventArgs e)
    {
        if (PeopleList.SelectedItem is not ContactItem person)
        {
            return;
        }
        _selectedRowId = person.Id;
        // Fire-and-forget: the lookup hops off the UI thread and settles the model's OpenedContact,
        // which the detail pane binds to.
        _ = Model?.OpenContactAsync(person.Id);
    }

    private void RestoreSelection()
    {
        if (Model is null)
        {
            return;
        }
        // The row may be gone, searched away, or merged into another person. The detail stays up
        // either way: the core keeps retired ids pointing at the survivor, so what is on screen is
        // still a real person, and blanking it would look like the click had failed.
        foreach (var person in Model.Contacts)
        {
            if (person.Id == _selectedRowId)
            {
                PeopleList.SelectedItem = person;
                return;
            }
        }
    }
}
