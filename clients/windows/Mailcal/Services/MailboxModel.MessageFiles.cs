// The model's half of a message file opened from outside the app, such as a saved `.eml`
// (docs/os-integration.md, "Opening a message file"), and of an attachment opened as a message
// (docs/reading-window.md): asking the core to publish it into a reading window's slot, and saving
// its attachments. The window is a reading window, registered in the
// same map (MailboxModel.ReadingWindows.cs), so the reload and close paths cover it unchanged.

using System;
using System.Threading.Tasks;
using Allodia.Mailcal.ViewModels;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

/// <summary>What opening a message file came to: the window's reader, or why the core refused.</summary>
internal readonly record struct MessageFileOpen(WindowReader? Reader, Exception? Refusal);

public sealed partial class MailboxModel
{
    /// <summary>
    /// Raised on the UI thread once the core has opened, whichever way this launch opened it.
    /// </summary>
    /// <remarks>
    /// For what arrived before there was a core to hand it to: a message file double-clicked while
    /// the app was closed needs no account, only the core (docs/boot-sequence.md).
    /// </remarks>
    internal event Action? CoreOpened;

    private void RaiseCoreOpened()
    {
        StartListFeed();
        CoreOpened?.Invoke();
    }

    /// <summary>Whether a window is open on the reading slot <paramref name="id"/>.</summary>
    internal bool HasReadingWindow(string id) => _readingWindows.ContainsKey(id);

    /// <summary>The reader of the window open on the slot <paramref name="id"/>, or null.</summary>
    internal WindowReader? ReadingWindowReader(string id) => _readingWindows.GetValueOrDefault(id);

    /// <summary>
    /// Opens the message file at <paramref name="path"/> in the reading slot <paramref name="id"/>
    /// and answers the reader its window draws, or the core's refusal.
    /// </summary>
    internal Task<MessageFileOpen> OpenMessageFileAsync(string id, string path) =>
        OpenAsMessageAsync(id, app => app.OpenMessageFile(id, path));

    /// <summary>
    /// Opens attachment <paramref name="attachmentId"/> of the mailbox message
    /// <paramref name="account"/>/<paramref name="key"/> as a message in the slot
    /// <paramref name="id"/>. The core fetches the part when its source is not cached.
    /// </summary>
    internal Task<MessageFileOpen> OpenMessageAttachmentAsync(string id, string account, string key, uint attachmentId) =>
        OpenAsMessageAsync(id, app => app.OpenMessageAttachment(id, account, key, attachmentId));

    /// <summary>
    /// Opens attachment <paramref name="attachmentId"/> of the message the window
    /// <paramref name="fileWindow"/> shows, itself from a file or an attachment, as a message in the
    /// slot <paramref name="id"/>, from the bytes that window holds.
    /// </summary>
    internal Task<MessageFileOpen> OpenMessageFileAttachmentAsync(string id, string fileWindow, uint attachmentId) =>
        OpenAsMessageAsync(id, app => app.OpenMessageFileAttachment(id, fileWindow, attachmentId));

    /// <summary>
    /// Asks the core to publish a message into the reading slot <paramref name="id"/> and answers
    /// the reader its window draws, or the core's refusal.
    /// </summary>
    /// <remarks>
    /// The core reads a file or fetches a part, so it does so off the UI thread. The reader is
    /// built from the body the core published, there being no list row to carry a header: the
    /// subject, the sender and the message's own date all come from the message.
    /// </remarks>
    private async Task<MessageFileOpen> OpenAsMessageAsync(string id, Action<MailcalApp> open)
    {
        if (_readingWindows.TryGetValue(id, out var existing))
        {
            return new(existing, null);
        }
        if (_app is not { } app)
        {
            return new(null, new MessageFileException.Unreadable());
        }
        ReadingSnapshot snapshot;
        try
        {
            snapshot = await Task.Run(() =>
            {
                open(app);
                return app.ReadingWindowView(id);
            });
        }
        catch (Exception error)
        {
            return new(null, error);
        }
        var body = Project(snapshot);
        var reader = new WindowReader(
            new OpenedMessage
            {
                Key = id,
                Subject = snapshot.Subject,
                RawSubject = snapshot.Subject,
                From = snapshot.From,
                Avatar = body.Avatar,
                Date = snapshot.Date,
            },
            id);
        reader.TakeBody(body);
        _readingWindows[id] = reader;
        return new(reader, null);
    }

    /// <summary>Saves one attachment of the message file the window <paramref name="id"/> shows.</summary>
    internal bool SaveMessageFileAttachment(string id, uint attachmentId, string destinationPath)
    {
        if (_app is null)
        {
            return false;
        }
        try
        {
            _app.SaveMessageFileAttachment(id, attachmentId, destinationPath);
            return true;
        }
        catch (Exception ex)
        {
            Log.Warn($"attachment save failed: {ex.GetType().Name}");
            return false;
        }
    }

    /// <summary>
    /// Writes every attachment of the message file the window <paramref name="id"/> shows into a
    /// folder, named as a mailbox message's are (docs/reading-actions.md).
    /// </summary>
    internal bool SaveAllMessageFileAttachments(string id, string directoryPath)
    {
        if (_app is null)
        {
            return false;
        }
        try
        {
            _app.SaveAllMessageFileAttachments(id, directoryPath);
            return true;
        }
        catch (Exception ex)
        {
            Log.Warn($"save all attachments failed: {ex.GetType().Name}");
            return false;
        }
    }
}
