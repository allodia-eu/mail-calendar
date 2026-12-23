// Which intent a change in the caption's search field asks the core for (docs/search.md, rules 10
// and 11), and when the field offers the recent searches.
//
// The failure these catch is invisible on screen: a picked recent search or a submitted form is
// written into the field, the field's debounce then reports the same text, and a second Search for
// it reruns a query the core already answered.
using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class SearchFieldTests
{
    [Fact]
    public void TypingSearchesAndTheSameTextAgainAsksNothing()
    {
        var field = new SearchField();
        Assert.Equal(SearchAsk.Search, field.Typed("planning"));
        Assert.Equal(SearchAsk.Nothing, field.Typed("planning"));
        Assert.Equal(SearchAsk.Search, field.Typed("planning q3"));
    }

    [Fact]
    public void EmptyingTheFieldLeavesSearchOnceAndOnlyWhenOneRuns()
    {
        var field = new SearchField();
        Assert.Equal(SearchAsk.Nothing, field.Typed(string.Empty));
        field.Typed("bob");
        Assert.Equal(SearchAsk.Leave, field.Typed(string.Empty));
        Assert.Equal(SearchAsk.Nothing, field.Typed(string.Empty));
    }

    [Fact]
    public void ADebounceThatRunsOutAfterTheFieldWasEmptiedAsksNothing()
    {
        // The tick can already be queued when the timer is stopped. Asked for then, the core
        // searches under an empty field, and nothing on screen offers a way out of it.
        var field = new SearchField();
        field.Typed(string.Empty);
        Assert.Equal(SearchAsk.Nothing, field.Settled("invoice", string.Empty));
        Assert.False(field.IsActive);
        Assert.Equal(SearchAsk.Nothing, field.Settled("invoice", "invoice q3"));
        Assert.Equal(SearchAsk.Search, field.Settled("invoice q3", "invoice q3"));
    }

    [Fact]
    public void WhitespaceIsNoSearchAtAll()
    {
        // The core reads a blank query as none; a client calling it a search would draw a horizon
        // line over an ordinary folder.
        var field = new SearchField();
        Assert.Equal(SearchAsk.Nothing, field.Typed("   "));
        Assert.False(field.IsActive);
    }

    [Fact]
    public void SubmittingRemembersEvenTextAlreadySearched()
    {
        // Enter after the debounce has run is still a search the person meant (rule 11).
        var field = new SearchField();
        field.Typed("from:bob");
        Assert.Equal(SearchAsk.Submit, field.Submitted("from:bob"));
    }

    [Fact]
    public void TheDebounceAfterASubmittedSearchAsksNothing()
    {
        // A recent search picked, or the form's query, is written into the field after it is
        // submitted; the field's own change then must not search for it again.
        var field = new SearchField();
        Assert.Equal(SearchAsk.Submit, field.Submitted("from:bob planning"));
        Assert.Equal(SearchAsk.Nothing, field.Typed("from:bob planning"));
    }

    [Fact]
    public void ABlankSubmitLeavesSearchRatherThanRememberingNothing()
    {
        var field = new SearchField();
        field.Submitted("planning");
        Assert.Equal(SearchAsk.Leave, field.Submitted(string.Empty));
        Assert.Equal(SearchAsk.Nothing, field.Submitted("  "));
    }

    [Theory]
    [InlineData(true, "", 2, true)]
    [InlineData(false, "", 2, false)]
    [InlineData(true, "p", 2, false)]
    [InlineData(true, "", 0, false)]
    public void TheRecentSearchesShowOnlyUnderAFocusedEmptyField(bool focused, string text, int recent, bool shown) =>
        Assert.Equal(shown, SearchField.OffersRecent(focused, text, recent));

    [Fact]
    public void TwoMenusAreTheSameByWhatTheyOfferNotByTheirArray()
    {
        var offered = new[] { SearchScope.CurrentFolder, SearchScope.AllMailboxes };
        var a = new SearchScopeMenu(offered, SearchScope.AllMailboxes);
        var b = new SearchScopeMenu([SearchScope.CurrentFolder, SearchScope.AllMailboxes], SearchScope.AllMailboxes);
        Assert.True(SearchField.SameMenu(a, b));
        Assert.False(SearchField.SameMenu(a, b with { Chosen = SearchScope.CurrentFolder }));
        Assert.False(SearchField.SameMenu(a, null));
        Assert.True(SearchField.SameMenu(null, null));
    }

    [Fact]
    public void ASearchTheCoreStartsIsShownAsAlreadyRun()
    {
        var field = new SearchField();
        Assert.Null(field.FollowCore(null));
        Assert.Equal("label:keyword:work", field.FollowCore("label:keyword:work"));
        Assert.Null(field.FollowCore("label:keyword:work"));
        Assert.Equal(SearchAsk.Nothing, field.Typed("label:keyword:work"));
        Assert.Equal(SearchAsk.Search, field.Typed("label:keyword:work invoice"));
    }

    [Fact]
    public void TheFieldEmptiesWhenASearchTheCoreStartedEnds()
    {
        var field = new SearchField();
        field.FollowCore("label:keyword:work");
        field.Typed("label:keyword:work");
        Assert.Equal(string.Empty, field.FollowCore(null));
        Assert.False(field.IsActive);
        Assert.Null(field.FollowCore(null));
    }

    [Fact]
    public void ASearchTypedIsNotEmptiedWhenTheCoreHoldsNone()
    {
        var field = new SearchField();
        field.FollowCore("label:keyword:work");
        field.Typed("invoice");
        Assert.Null(field.FollowCore(null));
        Assert.True(field.IsActive);

        var submitted = new SearchField();
        submitted.FollowCore("label:keyword:work");
        submitted.Submitted("invoice");
        Assert.Null(submitted.FollowCore(null));
    }

    [Fact]
    public void ASnapshotStillHoldingTheSearchTheFieldLeftDoesNotTakeItBack()
    {
        var field = new SearchField();
        field.FollowCore("label:keyword:work");
        field.Typed("invoice");
        Assert.Null(field.FollowCore("label:keyword:work"));
        Assert.Null(field.FollowCore("invoice"));
        Assert.Equal("label:keyword:home", field.FollowCore("label:keyword:home"));
    }

    [Fact]
    public void TheSameLabelPressedAgainAfterTheFieldWasEmptiedIsShown()
    {
        var field = new SearchField();
        field.FollowCore("label:keyword:work");
        field.Typed(string.Empty);
        Assert.Null(field.FollowCore(null));
        Assert.Equal("label:keyword:work", field.FollowCore("label:keyword:work"));
    }
}
