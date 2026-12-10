// The people in the reading header: who is a target of a menu, and what each line says
// (Services/ReadingPeople.cs, docs/reading-actions.md).
using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class ReadingPeopleTests
{
    private static readonly MailPerson Author = new("Shared Team", "team@example.test");
    private static readonly MailPerson Dee = new("Dee", "dee@example.test");

    [Fact]
    public void AMessageNobodySentOnBehalfOfNamesTheAuthorAlone()
    {
        var pieces = ReadingPeople.Sender(Author, null, "on behalf of");
        Assert.Equal(
            [new PersonPiece("Shared Team <team@example.test>", "team@example.test", "Shared Team")],
            pieces);
    }

    [Fact]
    public void ADelegatePrecedesTheAuthorAndEachIsATarget()
    {
        var pieces = ReadingPeople.Sender(Author, Dee, "on behalf of");
        Assert.Equal(3, pieces.Count);
        Assert.Equal("dee@example.test", pieces[0].Address);
        Assert.Null(pieces[1].Address);
        Assert.Equal("on behalf of", pieces[1].Text);
        Assert.Equal("team@example.test", pieces[2].Address);
    }

    [Fact]
    public void ARecipientLineHasOnePiecePerPersonAndACommaBetween()
    {
        var pieces = ReadingPeople.Line("To", [new("Bob", "bob@example.test"), new("", "carol@example.test")]);
        Assert.Equal(
            [
                new PersonPiece("To:", null),
                new PersonPiece("Bob <bob@example.test>,", "bob@example.test", "Bob"),
                new PersonPiece("carol@example.test", "carol@example.test", "carol@example.test"),
            ],
            pieces);
    }

    [Fact]
    public void AHeaderThatNamesNoOneDrawsNoLine() =>
        Assert.Empty(ReadingPeople.Line("Cc", []));
}
