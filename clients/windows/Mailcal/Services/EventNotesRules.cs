// What the editor window's notes say to the shared editor bundle and read back from it
// (docs/event-editor.md §2): the bundle in its plain-text mode, the notes' own placeholder, and the
// notes as text. Free of WinUI, so Mailcal.Tests reads the script and the comparison.
using System.Text.Json;

namespace Allodia.Mailcal.Services;

internal static class EventNotesRules
{
    /// <summary>
    /// The script that puts the editor in its plain-text mode, empty, carrying
    /// <paramref name="placeholder"/>, then loads <paramref name="notes"/>. No notes load nothing:
    /// the editor's empty line would hide the placeholder.
    /// </summary>
    internal static string LoadScript(string notes, string placeholder)
    {
        var load = notes.Length == 0 ? string.Empty : $"window.setPlainText({JsonSerializer.Serialize(notes, AppJson.Default.String)});";
        return $"window.setComposerPlainText(true);window.setSignatureBody(\"\", {JsonSerializer.Serialize(placeholder, AppJson.Default.String)});{load}";
    }

    /// <summary>
    /// The notes as written, from what the editor answered: the notes it was given where it only
    /// gained the line break it ends its text with, or wrote <c>\n</c> where they had
    /// <c>\r\n</c>, which is not an edit.
    /// </summary>
    internal static string Written(string? read, string seed)
    {
        if (read is null)
        {
            return seed;
        }
        static string Plain(string value) => value.Replace("\r\n", "\n").TrimEnd();
        return Plain(read) == Plain(seed) ? seed : read;
    }
}
