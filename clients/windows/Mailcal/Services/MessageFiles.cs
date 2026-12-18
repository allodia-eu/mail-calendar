// A message file the OS hands the app, such as a saved `.eml` opened from File Explorer
// (docs/os-integration.md, "Opening a message file"), and an attachment that is a message
// (docs/reading-window.md): which reading window each belongs in, which launch carries a file, and
// the words for one that did not open.
//
// WinUI-free so Mailcal.Tests can reach it. Whether the bytes are a message is never decided here:
// the core reads the file and refuses it with a reason, and this only picks the words.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

/// <summary>Routing and wording for a message file opened from outside the app.</summary>
internal static class MessageFiles
{
    private const string Prefix = "file:";

    /// <summary>
    /// The core reader id for the window showing the file at <paramref name="path"/>.
    /// </summary>
    /// <remarks>
    /// Derived from the file, so opening the same file again reaches the window already up. The
    /// full path is folded to one case because Windows names one file in any case; the prefix keeps
    /// it apart from a mailbox message's <c>account/key</c> (<see cref="ReadingWindows.IdFor"/>).
    /// </remarks>
    internal static string WindowIdFor(string path) =>
        Prefix + Path.GetFullPath(path).ToUpperInvariant();

    /// <summary>
    /// The core reader id for the window showing attachment <paramref name="attachmentId"/> of the
    /// message <paramref name="key"/> as a message, so a second Open reaches the same window.
    /// </summary>
    /// <remarks>
    /// The same shape on every platform. A message from a file or an attachment is keyed by its
    /// window, so its own attachment extends that window's id; a mailbox message by its account
    /// and key.
    /// </remarks>
    internal static string AttachmentWindowIdFor(bool fromFile, string account, string key, uint attachmentId) =>
        fromFile ? $"{key}#{attachmentId}" : $"attachment:{account}/{key}#{attachmentId}";

    /// <summary>What a press on an attachment's Open does, from what the core said of the row and
    /// of the message it belongs to.</summary>
    internal static AttachmentOpen OpenFor(bool opensAsMessage, bool fromFile) =>
        !opensAsMessage ? AttachmentOpen.System
        : fromFile ? AttachmentOpen.MessageInFile
        : AttachmentOpen.MessageInMailbox;

    /// <summary>What to do about a request to open the reader <paramref name="id"/>.</summary>
    /// <remarks>
    /// An id already open is brought forward and the core is not asked again; one still being read
    /// is dropped, the first request opening its window.
    /// </remarks>
    internal static WindowOpen PlanFor(string id, Func<string, bool> isOpen, Func<string, bool> isOpening) =>
        isOpen(id) ? WindowOpen.BringForward
        : isOpening(id) ? WindowOpen.Drop
        : WindowOpen.Read;

    /// <summary>The message files in a process command line, the program itself left out.</summary>
    /// <remarks>
    /// The classic hand-off, and the unpackaged build's only one: Open With invokes
    /// <c>"Mailcal.exe" "C:\…\message.eml"</c>. The packaged build is activated through its file
    /// association instead. A flag, a mail link and a notification's activation argument are never
    /// a full path, so only a path reaches the core, which decides whether it is a message.
    /// </remarks>
    internal static IReadOnlyList<string> FromArguments(IEnumerable<string> args) =>
        args.Where(IsFilePath).ToList();

    /// <summary>The message files in a redirected launch's raw argument string.</summary>
    /// <remarks>
    /// A redirected launch hands the command-line tail over unsplit. A line that is one existing
    /// path is taken whole, so an unquoted path with a space in it survives; anything else is
    /// split as the shell splits it, a quoted run being one argument.
    /// </remarks>
    internal static IReadOnlyList<string> FromArgumentLine(string? line)
    {
        if (string.IsNullOrWhiteSpace(line))
        {
            return [];
        }
        var whole = line.Trim();
        if (!whole.Contains('"') && IsFilePath(whole) && File.Exists(whole))
        {
            return [whole];
        }
        return FromArguments(Split(whole));
    }

    /// <summary>The words for a file the core refused, from the reason it gave.</summary>
    /// <remarks>
    /// The words arrive as parameters, the catalog being out of this assembly's reach. An error
    /// that is not one of the core's reasons is worded as a file that could not be read, which is
    /// what it was to the person who opened it.
    /// </remarks>
    internal static string Refusal(Exception error, string tooLarge, string unreadable, string notAMessage) =>
        error switch
        {
            MessageFileException.TooLarge => tooLarge,
            MessageFileException.NotAMessage => notAMessage,
            _ => unreadable,
        };

    private static bool IsFilePath(string arg) =>
        Path.IsPathFullyQualified(arg)
        && !arg.EndsWith(".exe", StringComparison.OrdinalIgnoreCase);

    private static IEnumerable<string> Split(string line)
    {
        var current = new StringBuilder();
        var quoted = false;
        foreach (var c in line)
        {
            if (c == '"')
            {
                quoted = !quoted;
            }
            else if (char.IsWhiteSpace(c) && !quoted)
            {
                if (current.Length > 0)
                {
                    yield return current.ToString();
                    current.Clear();
                }
            }
            else
            {
                current.Append(c);
            }
        }
        if (current.Length > 0)
        {
            yield return current.ToString();
        }
    }
}

/// <summary>Where an attachment's Open goes.</summary>
internal enum AttachmentOpen
{
    /// <summary>Decoded to a temporary file and handed to the system's handler.</summary>
    System,

    /// <summary>Opened as a message from the mailbox message it is attached to.</summary>
    MessageInMailbox,

    /// <summary>Opened as a message from the bytes of the file or attachment window it is in.</summary>
    MessageInFile,
}

/// <summary>What a request to open a reading window comes to.</summary>
internal enum WindowOpen
{
    /// <summary>The window is up: it comes forward.</summary>
    BringForward,

    /// <summary>The same window is being read already: nothing more.</summary>
    Drop,

    /// <summary>The core reads it into a new window.</summary>
    Read,
}

/// <summary>The message files a launch carried, until the core is open to read them.</summary>
/// <remarks>
/// A double-click on a <c>.eml</c> while the app is closed is the common case: Main parks the file
/// here, and the shell drains it once the core has opened (docs/boot-sequence.md). Locked, because
/// an activation is delivered on a background thread and the drain runs on the UI thread.
/// </remarks>
internal static class MessageFileInbox
{
    private static readonly object Gate = new();
    private static List<string> _pending = [];

    /// <summary>Parks <paramref name="paths"/> behind any already waiting.</summary>
    internal static void Add(IEnumerable<string> paths)
    {
        lock (Gate)
        {
            _pending.AddRange(paths);
        }
    }

    /// <summary>Takes every parked file, leaving none behind, so each opens once.</summary>
    internal static IReadOnlyList<string> Take()
    {
        lock (Gate)
        {
            var taken = _pending;
            _pending = [];
            return taken;
        }
    }
}
