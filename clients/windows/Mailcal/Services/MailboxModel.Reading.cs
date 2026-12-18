// The reading-view half of MailboxModel (split out to keep each file under the 500-line
// limit): the open message's header + fetched body, the OpenMessage/CloseReading actions,
// and the shared-Rust HTML document wrapper the WebView2 loads. The Windows counterpart of
// macOS's MailboxModel.openMessage + ReadingView wiring. State stays in Rust; this only
// holds the projected snapshot the reading view binds to.

using System.Collections.Generic;
using System.Linq;
using Allodia.Mailcal.ViewModels;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    private OpenedMessage? _openedMessage;
    /// <summary>
    /// The message currently open in the reading pane (the row the user tapped), or <c>null</c>
    /// when nothing is selected (the pane shows its placeholder). The reading view re-renders on
    /// this change.
    /// </summary>
    public OpenedMessage? OpenedMessage
    {
        get => _openedMessage;
        private set => Set(ref _openedMessage, value);
    }

    private ReadingBody? _reading;
    /// <summary>
    /// The open message's fetched, sanitised body, pulled on a <c>Surface.Reading</c> signal.
    /// <c>null</c> until a snapshot for the open message arrives, until then, and while
    /// <see cref="ReadingBody.Key"/> still names the previous message, the reading view draws
    /// the body area empty. Only <see cref="ReadingBody.Pending"/> raises the loading ring.
    /// </summary>
    public ReadingBody? Reading
    {
        get => _reading;
        private set => Set(ref _reading, value);
    }

    /// <summary>
    /// Open a row for reading: record its header for the reading view, then fetch + sanitise
    /// the body. A flat row opens its own message; a conversation row opens its latest message
    /// (a thread has no key of its own, <see cref="MailRow.LatestKey"/> stands in), so reading
    /// works in threaded mode too. The header's key is the opened message key, so the reading
    /// view can match the body snapshot back to it.
    /// </summary>
    public void OpenMessage(MailRow row)
    {
        var opened = RowHeader(row);
        OpenedMessage = opened;
        OpenKey(opened.Account, opened.Key);
    }

    /// <summary>
    /// The reading header a list row carries, which is what any reader of that message opens with:
    /// the pane, and a window of its own (docs/reading-window.md).
    /// </summary>
    /// <remarks>
    /// One definition, because a window that derived its own header would draw a different subject
    /// or a different face from the row it was opened on. A conversation row has no key of its own,
    /// so it stands for its latest message, the one a click opens.
    /// </remarks>
    public static OpenedMessage RowHeader(MailRow row) => new()
    {
        Account = row.Account,
        Key = row.LatestKey,
        Subject = row.Title,
        RawSubject = row.RawSubject,
        From = row.Subtitle,
        Avatar = row.Avatar,
        Date = row.Date,
    };

    /// <summary>The same, for one message inside an expanded conversation.</summary>
    public static OpenedMessage ThreadMessageHeader(ThreadMessageItem message) => new()
    {
        Account = message.Account,
        Key = message.Key,
        Subject = message.Subject,
        RawSubject = message.RawSubject,
        From = message.FromText,
        Avatar = message.Avatar,
        Date = message.Date,
    };

    // The conversation rows expanded inline, by their list id ("t:account:thread"). Kept here so
    // a snapshot refresh restores expansion (the projection reads it) rather than collapsing every
    // open thread; a set, so re-adding an already-expanded thread is idempotent.
    private readonly HashSet<string> _expandedThreads = new();

    /// <summary>
    /// Toggles a conversation's inline expansion (revealing its whole thread as sub-rows).
    /// Expanding also opens its <see cref="Representative"/> in the reading pane, the desktop
    /// 3-pane behaviour, like macOS; collapsing leaves the pane as-is. <paramref name="openLatest"/>
    /// false leaves the opening to the caller, which opens a draft into its composer instead.
    /// </summary>
    public void ToggleThread(MailRow row, bool openLatest = true)
    {
        row.IsExpanded = !row.IsExpanded;
        if (row.IsExpanded)
        {
            _expandedThreads.Add(row.Id);
            if (!openLatest)
            {
                return;
            }
            if (Representative(row) is { } message)
            {
                OpenThreadMessage(message);
            }
            else
            {
                OpenMessage(row);
            }
        }
        else
        {
            _expandedThreads.Remove(row.Id);
        }
    }

    /// <summary>
    /// The message selecting a conversation opens: its newest, whatever its kind, a reply filed in
    /// Sent or a draft included (docs/row-actions.md, rule 2), or in Drafts the newest draft, which
    /// is the one its row summarises (docs/drafts.md).
    /// </summary>
    internal ThreadMessageItem? Representative(MailRow row) =>
        ConversationExpansion.Representative(
            row.Messages.Select(m => m.Key).ToList(), row.LatestKey, ShowingDrafts) is { } at
            ? row.Messages[at]
            : null;

    /// <summary>Opens one message of an expanded conversation (a sub-row) in the reading pane.</summary>
    public void OpenThreadMessage(ThreadMessageItem message)
    {
        OpenedMessage = ThreadMessageHeader(message);
        OpenKey(message.Account, message.Key);
    }

    /// <summary>
    /// Re-open the message currently in the reading view, the "retry" affordance after a
    /// load error. Reuses the existing header; just re-fetches the body.
    /// </summary>
    public void RetryOpen()
    {
        if (OpenedMessage is { } opened)
        {
            OpenKey(opened.Account, opened.Key);
        }
    }

    /// <summary>
    /// Clear any stale body so the view shows its loading state until this key's snapshot
    /// arrives, including on a retry of the same key after a load error, then ask the core
    /// to fetch + sanitise the message body.
    /// </summary>
    private void OpenKey(string account, string key)
    {
        Reading = null;
        _app?.Dispatch(new Intent.OpenMessage(account, key));
    }

    /// <summary>
    /// Puts the reading pane back on the message it was showing, or empties it when it was showing
    /// none.
    /// </summary>
    /// <remarks>
    /// For the double-click that opens a message in a window of its own: the list raises its click
    /// on the first press, so the pane has already opened the row by the time the second press says
    /// the user wanted a window, and the contract is that a double-click leaves the pane alone
    /// (docs/reading-window.md). Re-opening rather than un-doing, because the core's pane slot has
    /// been overwritten by then and the body has to be fetched back into it; the pane keeps drawing
    /// what it had while that runs (<see cref="ReadingHandover"/>), so nothing flickers.
    /// </remarks>
    public void RestoreReadingPane(OpenedMessage? previous)
    {
        // Already there: a double-click on the message the pane was reading, or on a row reached
        // by a modifier click, which opens nothing. Re-opening would drop the body and fetch it
        // again for no change on screen.
        if (previous is { } same
            && OpenedMessage is { } current
            && same.Account == current.Account
            && same.Key == current.Key)
        {
            return;
        }
        if (previous is null)
        {
            CloseReading();
            return;
        }
        OpenedMessage = previous;
        OpenKey(previous.Account, previous.Key);
    }

    /// <summary>Clear the open message (the reading pane falls back to its placeholder); called
    /// when the scope changes, switching account/folder or to the calendar.</summary>
    public void CloseReading()
    {
        OpenedMessage = null;
        Reading = null;
    }

    /// <summary>
    /// Where the reading pane goes once <paramref name="opened"/> leaves the list: the message the
    /// core names (<c>stop_after_removing</c>, docs/reading-actions.md, "Where the pane goes next"),
    /// which is the message clicking that row opens, or <c>null</c> when nothing is left.
    /// </summary>
    /// <remarks>
    /// Asked <em>before</em> the archive or delete is dispatched, while the message is still listed.
    /// Which conversations are expanded is this list's to know, so it names them.
    /// </remarks>
    internal MenuMessage? StopAfterRemoving(OpenedMessage opened)
    {
        var expanded = SelectionActions.Rows(Rows.Where(row => row.IsThread && row.IsExpanded));
        try
        {
            return _app?.StopAfterRemoving(opened.Account, opened.Key, expanded);
        }
        catch (Exception ex)
        {
            Log.Warn($"reading stop failed: {ex.GetType().Name}");
            return null;
        }
    }

    /// <summary>
    /// How the pane reads <paramref name="stop"/>, exactly as clicking its row would: a flat row
    /// opens its message, and a message of a conversation expands that conversation and opens it.
    /// <c>null</c> when the list no longer shows it.
    /// </summary>
    internal Action? ReadStop(MenuMessage stop)
    {
        foreach (var row in Rows.Where(row => row.Account == stop.Account))
        {
            if (!row.IsThread && row.Key == stop.Key)
            {
                return () => OpenMessage(row);
            }
            if (row.IsThread && row.Messages.FirstOrDefault(m => m.Key == stop.Key) is { } message)
            {
                return () =>
                {
                    if (!row.IsExpanded)
                    {
                        ToggleThread(row, openLatest: false);
                    }
                    OpenThreadMessage(message);
                };
            }
        }
        return null;
    }

    /// <summary>
    /// Wraps a sanitised HTML body fragment in the shared-Rust, strict-CSP document the
    /// locked-down WebView2 loads, built in the core so the security boundary and base
    /// styling are identical across clients. <paramref name="loadRemoteImages"/> reflects the
    /// user's per-message choice to load remote images; <paramref name="scheme"/> is the page it is
    /// drawn on (docs/reading-dark-mode.md).
    /// </summary>
    internal string RenderMessageHtml(string html, bool loadRemoteImages, MessageScheme scheme) =>
        MailcalBindingsMethods.RenderMessageHtml(html, loadRemoteImages, scheme);

    /// <summary>
    /// The page Print lays out for one message: <paramref name="lines"/> under the subject, as
    /// escaped text, above the body, inside the same strict-CSP document as
    /// <see cref="RenderMessageHtml"/> (docs/reading-actions.md).
    /// </summary>
    internal string RenderMessagePrintHtml(
        string subject,
        PrintHeaderLine[] lines,
        string? html,
        string? plain,
        bool loadRemoteImages) =>
        MailcalBindingsMethods.RenderMessagePrintHtml(subject, lines, html, plain, loadRemoteImages);

    /// <summary>
    /// Whether a link the user clicked in a rendered message should be opened in the OS
    /// default browser/handler. The launch policy (a strict scheme allowlist, mail is
    /// hostile input) is shared in Rust so every client decides identically and consistently
    /// with what the sanitiser keeps; only the actual launch is native.
    /// </summary>
    public bool ShouldOpenExternalLink(string url) =>
        MailcalBindingsMethods.ShouldOpenExternalLink(url);

    /// <summary>Save one decoded attachment to a host-selected path.</summary>
    internal bool SaveAttachment(string account, string key, uint attachmentId, string destinationPath)
    {
        if (_app is null)
        {
            return false;
        }
        try
        {
            _app.SaveAttachment(account, key, attachmentId, destinationPath);
            return true;
        }
        catch (Exception ex)
        {
            Log.Warn($"attachment save failed: {ex.GetType().Name}");
            return false;
        }
    }

    /// <summary>
    /// Write every attachment of a message into a folder the user picked
    /// (docs/reading-actions.md). The core numbers a name the folder already holds and removes
    /// what it wrote when a write fails.
    /// </summary>
    internal bool SaveAllAttachments(string account, string key, string directoryPath)
    {
        if (_app is null)
        {
            return false;
        }
        try
        {
            _app.SaveAllAttachments(account, key, directoryPath);
            return true;
        }
        catch (Exception ex)
        {
            Log.Warn($"save all attachments failed: {ex.GetType().Name}");
            return false;
        }
    }

    /// <summary>Whether the reading view offers Save all over this many attachments.</summary>
    public static bool OffersSaveAll(int attachmentCount) =>
        MailcalBindingsMethods.AttachmentsOfferSaveAll((uint)attachmentCount);

    /// <summary>
    /// Write one message out as the bytes that were delivered, at a host-selected path
    /// (docs/reading-actions.md).
    /// </summary>
    internal bool SaveMessageSource(string account, string key, string destinationPath)
    {
        if (_app is null)
        {
            return false;
        }
        try
        {
            _app.SaveMessageSource(account, key, destinationPath);
            return true;
        }
        catch (Exception ex)
        {
            Log.Warn($"message export failed: {ex.GetType().Name}");
            return false;
        }
    }

    /// <summary>The file name to offer when exporting a message with this subject.</summary>
    public static string ExportFileName(string subject) =>
        MailcalBindingsMethods.MessageExportFileName(subject);

    /// <summary>Pulls the reading pane's snapshot from the core (on a <c>Surface.Reading</c>
    /// signal).</summary>
    private void PullReading()
    {
        if (_app is null)
        {
            return;
        }
        Reading = Project(_app.ReadingView());
        BumpRulesOffered();
    }

    /// <summary>
    /// The core's reading snapshot as the reading views bind it.
    /// </summary>
    /// <remarks>
    /// Shared by the pane and by every detached reading window (docs/reading-window.md), because a
    /// window draws the pane's own view: two projections would be two answers to what one body
    /// looks like, and they would drift apart a field at a time.
    /// </remarks>
    private static ReadingBody Project(ReadingSnapshot snapshot) =>
        new()
        {
            Key = snapshot.Key,
            From = snapshot.From,
            Avatar = AvatarItem.From(snapshot.Avatar),
            To = snapshot.To,
            Cc = snapshot.Cc,
            Bcc = snapshot.Bcc,
            FromPerson = new(snapshot.FromName, snapshot.FromAddress),
            SentBy = snapshot.SentByAddress.Length == 0 ? null : new(snapshot.SentByName, snapshot.SentByAddress),
            ToPeople = snapshot.ToPeople,
            CcPeople = snapshot.CcPeople,
            BccPeople = snapshot.BccPeople,
            Html = snapshot.Html,
            Plain = snapshot.Plain,
            Attachments = snapshot.Attachments
                .Select(attachment => new MessageAttachment
                {
                    Id = attachment.Id,
                    FileName = attachment.FileName,
                    MediaType = attachment.MediaType,
                    Size = attachment.Size,
                    OpensAsMessage = attachment.OpensAsMessage,
                })
                .ToList(),
            HasRemoteImages = snapshot.HasRemoteImages,
            LoadError = snapshot.LoadError,
            Pending = snapshot.Pending,
            // Passed through as the core built it, see ReadingBody.Invitation for why this one is
            // not re-projected. Null for all but a genuine iMIP invitation.
            Invitation = snapshot.Invitation,
            ImportanceBanner = snapshot.ImportanceBanner,
            FromFile = snapshot.FromFile,
            Labels = snapshot.Labels,
        };

    /// <summary>
    /// Answer the invitation the open message carries, then refresh the calendar and this pane.
    /// </summary>
    /// <remarks>
    /// Named by the <b>message</b>, never by the event: the answer goes out as the address the
    /// invitation matched, which on an aliased account is not the account's primary identity, and
    /// only the core knows the address set (<c>docs/invitations.md</c> §4).
    /// <para>
    /// <paramref name="comment"/> must be <c>null</c> unless the card says <c>can_comment</c>, and
    /// <paramref name="notifyOrganizer"/> <c>true</c> unless it says <c>can_choose_notify</c>, a
    /// transport that cannot honour one refuses the whole answer rather than dropping it, so an
    /// unasked-for note loses the answer, not just the note.
    /// </para>
    /// <para>
    /// Not applied optimistically: the write settles behind the same <c>CalendarWriteStatus</c>
    /// every other calendar write reports on, and both surfaces are rebuilt from what the server
    /// holds. Hiding a declined meeting immediately would buy a few hundred milliseconds and cost a
    /// rollback path exercised only when something has already gone wrong.
    /// </para>
    /// </remarks>
    internal void RespondToInvitation(
        string account, string key, InvitationResponse response, string? comment, bool notifyOrganizer,
        string? replySubject = null)
    {
        // Counts and the answer only, a meeting's title, its organiser and its attendees are
        // message content, and the diagnostic log has to stay safe to attach to a support request
        // (docs/invitations.md → Logging and privacy). That is also why the reply subject is not
        // logged: it *contains* the meeting's title.
        Log.Info($"invitation: respond {response} notify={notifyOrganizer} note={comment?.Length ?? 0}");
        _app?.Dispatch(new Intent.RespondToInvitation(
            account, key, response, comment, notifyOrganizer, replySubject));
    }
}
