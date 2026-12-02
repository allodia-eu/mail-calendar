// The contacts list's pure decisions. Each of these is a rule docs/contacts.md binds every client
// to, and each of them fails *plausibly* rather than loudly if it is got wrong:
//
//   * re-bucket the core's ordered rows and the list is silently ordered twice, by two rules;
//   * recount the merge disclosure and every ordinary contact reads "In 1 accounts";
//   * show a raw account id and the detail leaks how ids are built;
//   * pick the wrong empty state and someone who just searched is told their contacts are gone.

using System.Collections.Generic;
using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class ContactSectionTests
{
    private static ContactRow Row(string name, string section, uint accounts = 1) =>
        new(Id: name, DisplayName: name, PrimaryEmail: name + "@example.test",
            Section: section, Avatar: AvatarFixture.Core(name[..1]),
            AccountCount: accounts);

    private static ContactDetail Detail(params string[] accounts) =>
        new(Id: "p1", DisplayName: "Ada", Avatar: AvatarFixture.Core("A"),
            Emails: [], Phones: [], Organizations: [], Titles: [], Accounts: accounts,
            EditableCards: []);

    [Fact]
    public void TheFirstRowAlwaysCarriesItsSectionHeader()
    {
        List<ContactRow> rows = [Row("Ada", "A")];
        Assert.Equal("A", ContactSections.HeaderFor(rows, 0));
    }

    [Fact]
    public void OnlyTheFirstRowOfASectionCarriesTheHeader()
    {
        List<ContactRow> rows = [Row("Ada", "A"), Row("Alan", "A"), Row("Bob", "B")];
        Assert.Equal("A", ContactSections.HeaderFor(rows, 0));
        Assert.Null(ContactSections.HeaderFor(rows, 1));
        Assert.Equal("B", ContactSections.HeaderFor(rows, 2));
    }

    // Order in, order out: the header is decided by comparing with the row ABOVE, never by
    // re-bucketing on the section key. Re-grouping would be a second ordering that could disagree
    // with the core's, so a section that reappeared would get a second header rather than being
    // silently merged into the first, which is the honest rendering of a list we did not re-sort.
    [Fact]
    public void ARepeatedSectionGetsASecondHeaderRatherThanBeingRegrouped()
    {
        List<ContactRow> rows = [Row("Ada", "A"), Row("Bob", "B"), Row("Alan", "A")];
        Assert.Equal("A", ContactSections.HeaderFor(rows, 0));
        Assert.Equal("B", ContactSections.HeaderFor(rows, 1));
        Assert.Equal("A", ContactSections.HeaderFor(rows, 2));
    }

    [Fact]
    public void AnIndexOutsideTheListHasNoHeader()
    {
        List<ContactRow> rows = [Row("Ada", "A")];
        Assert.Null(ContactSections.HeaderFor(rows, 1));
        Assert.Null(ContactSections.HeaderFor(rows, -1));
        Assert.Null(ContactSections.HeaderFor([], 0));
    }

    // "In 1 accounts" on every ordinary contact is noise, and ungrammatical noise.
    [Fact]
    public void OnlyAMergedRowDisclosesItsAccounts()
    {
        Assert.False(ContactSections.DisclosesAccounts(0));
        Assert.False(ContactSections.DisclosesAccounts(1));
        Assert.True(ContactSections.DisclosesAccounts(2));
    }

    // The same asymmetry in the detail pane: with one account there is nothing to disambiguate, so
    // the per-value provenance tags are suppressed rather than repeating one name down the screen.
    [Fact]
    public void PerValueProvenanceShowsOnlyForAPersonSpanningSeveralAccounts()
    {
        Assert.False(ContactSections.SpansSeveralAccounts(Detail("work")));
        Assert.True(ContactSections.SpansSeveralAccounts(Detail("work", "home")));
    }

    // The core's ids are internal (`alice@test.local@jmap:127.0.0.1:18080`); the user knows their
    // accounts by address.
    [Fact]
    public void AnAccountIsNamedByTheAddressTheUserKnowsItBy()
    {
        var labels = new Dictionary<string, string> { ["a0"] = "alice@test.local" };
        Assert.Equal("alice@test.local", ContactSections.AccountLabel("a0", labels));
    }

    // An account removed since the snapshot falls back to its id rather than vanishing: a value with
    // no visible source is worse than an ugly one.
    [Fact]
    public void AnAccountWithNoLabelLeftFallsBackToItsId() =>
        Assert.Equal("a9", ContactSections.AccountLabel("a9", new Dictionary<string, string>()));

    [Fact]
    public void SeveralAccountsAreJoinedForOneProvenanceCaption()
    {
        var labels = new Dictionary<string, string>
        {
            ["a0"] = "alice@test.local",
            ["a1"] = "bob@test.local",
        };
        Assert.Equal(
            "alice@test.local, bob@test.local",
            ContactSections.AccountLabels(["a0", "a1"], labels));
    }

    [Fact]
    public void PeopleOnScreenMeanTheListShows() =>
        Assert.Equal(ContactsListState.Rows, ContactSections.ListState(3, string.Empty, narrowed: false));

    // A narrowed list is still the list, however few people it holds.
    [Fact]
    public void PeopleOnScreenUnderASearchStillMeanTheListShows() =>
        Assert.Equal(ContactsListState.Rows, ContactSections.ListState(1, "ada", narrowed: false));

    // The two empty states are deliberately different sentences: "No contacts yet" shown to someone
    // who has just searched reads as though theirs had vanished.
    [Fact]
    public void AnEmptyListWithNoSearchMeansNothingHasSyncedYet() =>
        Assert.Equal(ContactsListState.NoContacts, ContactSections.ListState(0, string.Empty, narrowed: false));

    [Fact]
    public void AnEmptyListUnderASearchMeansNoMatches() =>
        Assert.Equal(ContactsListState.NoResults, ContactSections.ListState(0, "zzz", narrowed: false));

    // A query of nothing but spaces is not a search, it narrows nothing in the core, so claiming
    // "no contacts match your search" would name a search the user did not make.
    [Fact]
    public void AWhitespaceQueryIsNotASearch() =>
        Assert.Equal(ContactsListState.NoContacts, ContactSections.ListState(0, "   ", narrowed: false));

    // Inside one address book, nobody there and no search is its own sentence: "No contacts yet"
    // would read as though every other book had emptied too (docs/contacts-pane.md, rule 6).
    [Fact]
    public void AnEmptyChosenBookSaysTheBookIsEmpty() =>
        Assert.Equal(ContactsListState.BookEmpty, ContactSections.ListState(0, string.Empty, narrowed: true));

    [Fact]
    public void ASearchInsideABookThatFindsNobodyIsNoResults() =>
        Assert.Equal(ContactsListState.NoResults, ContactSections.ListState(0, "zzz", narrowed: true));

    // The way out of the wrong book is on the empty screen, and only there: the whole list has no
    // wider list to widen to, and a list with people in it needs none.
    [Fact]
    public void OnlyASearchThatFindsNobodyInABookOffersEveryContact()
    {
        Assert.True(ContactSections.OffersSearchEverywhere(ContactsListState.NoResults, narrowed: true));
        Assert.False(ContactSections.OffersSearchEverywhere(ContactsListState.NoResults, narrowed: false));
        Assert.False(ContactSections.OffersSearchEverywhere(ContactsListState.BookEmpty, narrowed: true));
        Assert.False(ContactSections.OffersSearchEverywhere(ContactsListState.Rows, narrowed: true));
    }

    private static AddressBookRow Book(string id, string name, bool selected) =>
        new(Account: "a1", Id: id, Name: name, CanWrite: true, Selected: selected);

    // The core marks the chosen row; the client reads the mark and keeps no choice of its own.
    [Fact]
    public void TheChosenBookIsTheOneTheCoreMarked()
    {
        AddressBookGroup[] groups =
        [
            new(Account: "a1", Address: "a@example.test", Expanded: true, Books: [Book("b1", "Home", false)]),
            new(Account: "a2", Address: "b@example.test", Expanded: false, Books: [Book("b2", "Work", true)]),
        ];
        Assert.Equal("b2", ContactSections.ChosenBook(groups)?.Id);
    }

    [Fact]
    public void NoMarkedBookMeansEveryContact() =>
        Assert.Null(ContactSections.ChosenBook([new(Account: "a1", Address: "a@example.test", Expanded: true, Books: [Book("b1", "Home", false)])]));

    // A server may give a book no name; the client words it rather than drawing a blank title.
    [Theory]
    [InlineData("", "Address book")]
    [InlineData("Family", "Family")]
    public void AnUnnamedBookIsCalledAnAddressBook(string name, string shown) =>
        Assert.Equal(shown, ContactSections.BookName(Book("b1", name, false), "Address book"));
}
