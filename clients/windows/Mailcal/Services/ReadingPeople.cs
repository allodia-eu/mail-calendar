// The people in the reading header as the pieces a line is drawn from (docs/reading-actions.md,
// "People in the header"): words, or a person who is the target of a menu. Pure and WinUI-free, so
// Mailcal.Tests states what a line holds without a window.

using System;
using System.Collections.Generic;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

/// <summary>One piece of a header line: words (<see cref="Address"/> null), or a person.</summary>
/// <param name="Text">What is drawn.</param>
/// <param name="Address">The person's address, which the menu acts on; null for words.</param>
/// <param name="Name">What a screen reader calls the person, or the "+N more" target; empty for words.</param>
/// <param name="Hidden">For the "+N more" target, how many people it expands to; zero for every other piece.</param>
internal readonly record struct PersonPiece(string Text, string? Address, string Name = "", int Hidden = 0)
{
    /// <summary>Whether it is words, drawn as text: neither a person nor the "+N more" target,
    /// which has no address of its own but is pressed all the same.</summary>
    internal bool IsWords => Address is null && Hidden == 0;
}

/// <summary>Builds the lines of the reading header from the core's structured people.</summary>
internal static class ReadingPeople
{
    /// <summary>A person as the header writes them: <c>Name &lt;email&gt;</c>, or the bare address.</summary>
    internal static string Label(MailPerson person) =>
        person.Name.Length == 0 ? person.Address : $"{person.Name} <{person.Address}>";

    /// <summary>What a screen reader calls a person: their name, else their address.</summary>
    internal static string CalledBy(MailPerson person) =>
        person.Name.Length == 0 ? person.Address : person.Name;

    private static PersonPiece Piece(MailPerson person, string suffix = "") =>
        new(Label(person) + suffix, person.Address, CalledBy(person));

    /// <summary>
    /// The sender line: the author, preceded by whoever sent the message on their behalf
    /// ("Dee on behalf of Shared Team"), each a separate person.
    /// </summary>
    internal static IReadOnlyList<PersonPiece> Sender(MailPerson from, MailPerson? sentBy, string connective) =>
        sentBy is { } delegateSender
            ? [Piece(delegateSender), new PersonPiece(connective, null), Piece(from)]
            : [Piece(from)];

    /// <summary>
    /// The sender as one string, as the header reads it (and a printout): the author, preceded by
    /// the delegate and the connective when there is one.
    /// </summary>
    internal static string SenderText(MailPerson from, MailPerson? sentBy, string connective) =>
        sentBy is { } delegateSender
            ? $"{Label(delegateSender)} {connective} {Label(from)}"
            : Label(from);

    /// <summary>
    /// A To, Cc or Bcc line: its label, then every person as a piece of their own, all but the
    /// last followed by a comma. The last <paramref name="hidden"/> people (the core's fold, never
    /// more than the line holds) are left out and one "+N more" piece ends the line instead.
    /// Empty when the header names no one.
    /// </summary>
    internal static IReadOnlyList<PersonPiece> Line(
        string label, IReadOnlyList<MailPerson> people, int hidden = 0, string more = "", string moreName = "")
    {
        if (people.Count == 0)
        {
            return [];
        }
        hidden = Math.Clamp(hidden, 0, people.Count);
        var pieces = new List<PersonPiece>(people.Count + 2) { new($"{label}:", null) };
        for (var i = 0; i < people.Count - hidden; i++)
        {
            pieces.Add(Piece(people[i], i < people.Count - 1 ? "," : ""));
        }
        if (hidden > 0)
        {
            pieces.Add(new PersonPiece(more, null, moreName, hidden));
        }
        return pieces;
    }
}
