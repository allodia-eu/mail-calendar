// Opening a message file the OS hands the app, such as a `.eml` double-clicked in File Explorer
// (docs/os-integration.md, "Opening a message file"): read-only, in a reading window of its own.
//
// Program routes the activation here, or parks it in MessageFileInbox when the shell or the core is
// not up yet; nothing of it reaches the share path. Whether the file is a message is the core's
// answer, and a refusal is worded here and opens no window.

using Allodia.Mailcal.Dialogs;
using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal;

public sealed partial class MainWindow
{
    // The files being read right now, by window id. A second open of one still being read is
    // dropped rather than reading it twice: the first is already opening its window.
    private readonly HashSet<string> _openingMessageFiles = [];

    /// <summary>
    /// Opens each of <paramref name="paths"/> in a reading window of its own, or brings forward the
    /// window already showing it.
    /// </summary>
    /// <remarks>
    /// Before the core is open the files wait for it (docs/boot-sequence.md): a double-click on a
    /// file while the app is closed is the common case, and the core needs no account to read one.
    /// </remarks>
    internal void OpenMessageFiles(IReadOnlyList<string> paths)
    {
        if (!Model.HasCore)
        {
            MessageFileInbox.Add(paths);
            return;
        }
        foreach (var path in paths)
        {
            _ = OpenMessageFileAsync(path);
        }
    }

    /// <summary>Drains the files a launch parked, once the core is open.</summary>
    internal void TakePendingMessageFiles()
    {
        if (Model.HasCore && MessageFileInbox.Take() is { Count: > 0 } paths)
        {
            OpenMessageFiles(paths);
        }
    }

    private async Task OpenMessageFileAsync(string path)
    {
        string id;
        try
        {
            id = MessageFiles.WindowIdFor(path);
        }
        catch (Exception ex) when (ex is ArgumentException or NotSupportedException or PathTooLongException)
        {
            await RefuseMessageFileAsync(new MessageFileException.Unreadable());
            return;
        }
        // Not the path: a file's name is the user's own (docs/logging.md).
        Log.Info("message file: opening");
        if (!_openingMessageFiles.Add(id))
        {
            return;
        }
        try
        {
            var opened = await Model.OpenMessageFileAsync(id, path);
            if (opened.Reader is { } reader)
            {
                ShowReadingWindow(reader);
            }
            else
            {
                await RefuseMessageFileAsync(opened.Refusal);
            }
        }
        finally
        {
            _openingMessageFiles.Remove(id);
        }
    }

    // The file did not open, so no window opens; the mailbox comes forward to say why, the
    // activation having come from another app.
    private async Task RefuseMessageFileAsync(Exception? refusal)
    {
        Log.Info($"message file: refused ({refusal?.GetType().Name ?? "no reason"})");
        BringToForeground();
        if (Content?.XamlRoot is not { } root)
        {
            return;
        }
        await DialogHelper.TellAsync(
            root,
            MessageFiles.Refusal(
                refusal ?? new MessageFileException.Unreadable(),
                L10n.MessageFileTooLarge(),
                L10n.MessageFileUnreadable(),
                L10n.MessageFileNotAMessage()));
    }
}
