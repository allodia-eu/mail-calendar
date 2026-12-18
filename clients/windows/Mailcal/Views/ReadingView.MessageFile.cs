// What the reading view does differently for a message file opened from outside the app, such as a
// saved `.eml` (docs/os-integration.md), or an attachment opened as a message: its attachments are
// decoded from the bytes the core holds for the window, and it offers nothing that needs an account
// (docs/reading-actions.md, "A message from a file"). And how an attachment the core marks as a
// message opens, from any reading view. The core says which a message is (`ReadingBody.FromFile`,
// `MessageAttachment.OpensAsMessage`); this only follows it, never the window it was opened in.

using Allodia.Mailcal.Services;
using Allodia.Mailcal.ViewModels;
using Microsoft.UI.Xaml;

namespace Allodia.Mailcal.Views;

public sealed partial class ReadingView
{
    /// <summary>Whether the message on screen is a file rather than a message in a mailbox.</summary>
    private bool IsFromFile => BodySnapshot is { FromFile: true } body && body.Key == Opened?.Key;

    /// <summary>
    /// Shows the actions a mailbox message offers, or for a message from a file only the scheme
    /// toggle and the overflow with Print, and the attachment bar.
    /// </summary>
    /// <remarks>
    /// Reply, reply-all and forward seed a composer from a stored message; archive and delete move
    /// it out of a folder; Save as .eml is the file already in hand; Create rule needs an account's
    /// rules. A file has none of those behind it.
    /// </remarks>
    private void ApplyOrigin()
    {
        var mailbox = IsFromFile ? Visibility.Collapsed : Visibility.Visible;
        ReplyButton.Visibility = mailbox;
        ReplyAllButton.Visibility = mailbox;
        ForwardButton.Visibility = mailbox;
        ActionSeparator.Visibility = mailbox;
        ArchiveButton.Visibility = mailbox;
        DeleteButton.Visibility = mailbox;
        ExportEmlItem.Visibility = mailbox;
    }

    /// <summary>
    /// Opens <paramref name="attachment"/>, which the core marks as a message, in a reading window
    /// of its own, or brings forward the window already showing it (docs/reading-window.md).
    /// </summary>
    /// <remarks>
    /// A refusal is said here in the attachment bar, where a failed open is, and no window opens.
    /// </remarks>
    private async Task OpenAsMessageAsync(MessageAttachment attachment)
    {
        if (Opened is not { } opened || App.Shell is not { } shell)
        {
            return;
        }
        AttachmentError.Visibility = Visibility.Collapsed;
        if (await shell.OpenAttachmentAsMessageAsync(opened, IsFromFile, attachment.Id) is { } refusal)
        {
            ShowAttachmentError(MessageFiles.Refusal(
                refusal,
                L10n.MessageFileTooLarge(),
                L10n.MessageFileUnreadable(),
                L10n.MessageFileNotAMessage()));
        }
    }

    /// <summary>Saves one attachment from wherever this message came from. Off the UI thread.</summary>
    private Task<bool> DecodeAttachmentAsync(uint attachmentId, string destination)
    {
        if (Opened is not { } opened)
        {
            return Task.FromResult(false);
        }
        var model = _model;
        return IsFromFile
            ? Task.Run(() => model?.SaveMessageFileAttachment(opened.Key, attachmentId, destination) ?? false)
            : Task.Run(() => model?.SaveAttachment(opened.Account, opened.Key, attachmentId, destination) ?? false);
    }

    /// <summary>Saves every attachment from wherever this message came from. Off the UI thread.</summary>
    private Task<bool> SaveAllAttachmentsAsync(string directory)
    {
        if (Opened is not { } opened)
        {
            return Task.FromResult(false);
        }
        var model = _model;
        return IsFromFile
            ? Task.Run(() => model?.SaveAllMessageFileAttachments(opened.Key, directory) ?? false)
            : Task.Run(() => model?.SaveAllAttachments(opened.Account, opened.Key, directory) ?? false);
    }
}
