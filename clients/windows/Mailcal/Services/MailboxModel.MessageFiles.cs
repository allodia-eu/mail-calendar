// The model's half of a message file opened from outside the app, such as a saved `.eml`
// (docs/os-integration.md, "Opening a message file"): asking the core to read it into a reading
// window's slot, and saving its attachments. The window is a reading window, registered in the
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

    private void RaiseCoreOpened() => CoreOpened?.Invoke();

    /// <summary>
    /// Opens the message file at <paramref name="path"/> in the reading slot <paramref name="id"/>
    /// and answers the reader its window draws, or the core's refusal.
    /// </summary>
    /// <remarks>
    /// The core reads the whole file, so it does so off the UI thread. The reader is built from the
    /// body the core published, there being no list row to carry a header: the subject, the sender
    /// and the message's own date all come from the file.
    /// </remarks>
    internal async Task<MessageFileOpen> OpenMessageFileAsync(string id, string path)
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
                app.OpenMessageFile(id, path);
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
