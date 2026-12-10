// The recipient suggestion list's highlight (docs/contacts.md §4, "Suggestions answer the
// keyboard"): the row Return adds. The core says which row the list starts on; Down and Up move it
// while the caret stays in the field. Plain arithmetic, so Mailcal.Tests drives it directly.

using System;

namespace Allodia.Mailcal.Services;

/// <summary>Which row of a suggestion list is highlighted; <c>null</c> when none is.</summary>
internal static class SuggestionHighlight
{
    /// <summary>
    /// The row a list of <paramref name="count"/> starts on: the core's
    /// (<c>RecipientSuggestions.Highlighted</c>), or none when it names a row the list lacks.
    /// </summary>
    public static int? Start(uint? highlighted, int count) =>
        highlighted is { } row && row < (uint)Math.Max(count, 0) ? (int)row : null;

    /// <summary>Down: from none to the first row, then one row on, stopping at the last.</summary>
    public static int? Down(int? current, int count)
    {
        if (count <= 0)
        {
            return null;
        }
        return current is { } row ? Math.Clamp(row + 1, 0, count - 1) : 0;
    }

    /// <summary>Up: one row back; from the first row to none, the token as typed.</summary>
    public static int? Up(int? current, int count)
    {
        if (count <= 0 || current is not { } row || row <= 0)
        {
            return null;
        }
        return Math.Min(row - 1, count - 1);
    }
}
