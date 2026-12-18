// Opening a message file the OS hands the app, such as a `.eml` double-clicked in File Explorer
// (docs/os-integration.md, "Opening a message file"), and an attachment that is a message
// (docs/reading-window.md): read-only, each in a reading window of its own.
//
// Program routes the activation here, or parks it in MessageFileInbox when the shell or the core is
// not up yet; nothing of it reaches the share path. Whether the file is a message is the core's
// answer, and a refusal is worded here and opens no window.

using Allodia.Mailcal.Dialogs;
using Allodia.Mailcal.Services;
using Allodia.Mailcal.ViewModels;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal;

public sealed partial class MainWindow
{
    // The message windows being read right now, files and attachments alike, by window id. A second
    // open of one still being read is dropped rather than reading it twice: the first is already
    // opening its window.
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
        var refusal = await OpenAsMessageWindowAsync(id, () => Model.OpenMessageFileAsync(id, path));
        if (refusal is not null)
        {
            await RefuseMessageFileAsync(refusal);
        }
    }

    /// <summary>
    /// Opens attachment <paramref name="attachmentId"/> of <paramref name="opened"/> as a message in
    /// a reading window of its own, or brings forward the window already showing it, and answers
    /// the core's refusal, or null when a window opened (docs/reading-window.md).
    /// </summary>
    /// <remarks>
    /// <paramref name="fromFile"/> is the core's word on the message the attachment belongs to: one
    /// from a file or an attachment is read from the bytes its window holds, one in a mailbox
    /// through its account. The caller says a refusal where the attachment is, in its bar.
    /// </remarks>
    internal Task<Exception?> OpenAttachmentAsMessageAsync(OpenedMessage opened, bool fromFile, uint attachmentId)
    {
        var id = MessageFiles.AttachmentWindowIdFor(fromFile, opened.Account, opened.Key, attachmentId);
        Log.Info("message attachment: opening");
        return OpenAsMessageWindowAsync(id, () => fromFile
            ? Model.OpenMessageFileAttachmentAsync(id, opened.Key, attachmentId)
            : Model.OpenMessageAttachmentAsync(id, opened.Account, opened.Key, attachmentId));
    }

    // Shows the reading window `id`: brought forward when it is up, read by the core into a new one
    // otherwise. Answers the core's refusal, or null.
    private async Task<Exception?> OpenAsMessageWindowAsync(string id, Func<Task<MessageFileOpen>> read)
    {
        switch (MessageFiles.PlanFor(id, Model.HasReadingWindow, _openingMessageFiles.Contains))
        {
            case WindowOpen.BringForward:
                if (Model.ReadingWindowReader(id) is { } open)
                {
                    ShowReadingWindow(open);
                }
                return null;
            case WindowOpen.Drop:
                return null;
        }
        _openingMessageFiles.Add(id);
        try
        {
            var opened = await read();
            if (opened.Reader is { } reader)
            {
                ShowReadingWindow(reader);
                return null;
            }
            Log.Info($"message window: refused ({opened.Refusal?.GetType().Name ?? "no reason"})");
            return opened.Refusal ?? new MessageFileException.Unreadable();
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
