// The recipient suggestion list's highlight (docs/contacts.md §4, "Suggestions answer the
// keyboard"): where the list starts, and how Down and Up move it.

using Allodia.Mailcal.Services;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class SuggestionHighlightTests
{
    [Fact]
    public void TheListStartsOnTheRowTheCoreNames()
    {
        Assert.Equal(0, SuggestionHighlight.Start(0, 3));
        Assert.Equal(2, SuggestionHighlight.Start(2, 3));
    }

    // A whole address that matches no row starts with none, so Return adds what was typed.
    [Fact]
    public void NoRowNamedMeansNoneHighlighted()
    {
        Assert.Null(SuggestionHighlight.Start(null, 3));
    }

    [Fact]
    public void ARowTheListLacksIsNotHighlighted()
    {
        Assert.Null(SuggestionHighlight.Start(3, 3));
        Assert.Null(SuggestionHighlight.Start(0, 0));
    }

    [Fact]
    public void DownFromNoneTakesTheFirstRow()
    {
        Assert.Equal(0, SuggestionHighlight.Down(null, 3));
    }

    [Fact]
    public void DownMovesOneRowAndStopsAtTheLast()
    {
        Assert.Equal(1, SuggestionHighlight.Down(0, 3));
        Assert.Equal(2, SuggestionHighlight.Down(1, 3));
        Assert.Equal(2, SuggestionHighlight.Down(2, 3));
    }

    [Fact]
    public void UpFromTheFirstRowClearsTheHighlight()
    {
        Assert.Null(SuggestionHighlight.Up(0, 3));
    }

    [Fact]
    public void UpMovesOneRowBack()
    {
        Assert.Equal(1, SuggestionHighlight.Up(2, 3));
    }

    [Fact]
    public void UpFromNoneStaysAtNone()
    {
        Assert.Null(SuggestionHighlight.Up(null, 3));
    }

    [Fact]
    public void AnEmptyListHighlightsNothing()
    {
        Assert.Null(SuggestionHighlight.Down(null, 0));
        Assert.Null(SuggestionHighlight.Down(0, 0));
        Assert.Null(SuggestionHighlight.Up(1, 0));
    }
}
