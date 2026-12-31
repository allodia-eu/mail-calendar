// One mailbox-list row as the list draws it, built from the core's snapshot row, and when two of
// them are the same row: what the reconcile keeps a row's container by (MailboxModel.Projection.cs).

using System.Linq;
using Allodia.Mailcal.ViewModels;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    /// <summary>Draws the snapshot's rows and takes its total.</summary>
    private void DrawSnapshotRows(MailboxListSnapshot snapshot, string zone, bool use24Hour)
    {
        var rows = snapshot.Rows.Select(row => DrawnRow(row, zone, use24Hour))
            // Withhold the rows a swipe is hiding. A deferred Delete/Archive dispatches nothing until
            // its undo window closes, so the core still projects the row, this is the only place it
            // can be kept off the list (MailboxModel.SwipeSettings.cs).
            .Where(built => !IsRowHidden(built.Id))
            .ToList();
        InPlace.Reconcile(Rows, rows, row => row.Id, SameRow, (row, wanted) => row.CopyFrom(wanted));
        // Record what there is in all and release the "show more" guard: this snapshot is the answer
        // to any in-flight request, so the view may ask for the next page once it scrolls again.
        _total = snapshot.Total;
        _totalIsExact = snapshot.TotalIsExact;
        _loadMorePending = false;
        RaiseHasMore();
    }

    // The total can pass the rows without a row being added, which no scroll event tells. Raised on
    // that change alone: a row a swipe withholds keeps this true, and asking on every snapshot
    // would then ask without end.
    private void RaiseHasMore()
    {
        if (HasMore != _hadMore)
        {
            _hadMore = HasMore;
            Raise(nameof(HasMore));
        }
    }

    private MailRow DrawnRow(SnapshotRow row, string zone, bool use24Hour)
    {
        var built = BuildRow(row, zone, use24Hour);
        // Restore inline-expansion state after a refresh (it's UI state, not in the core's row),
        // so a background sync doesn't collapse a conversation the user has open.
        if (built.IsThread)
        {
            built.IsExpanded = _expandedThreads.Contains(built.Id);
        }
        return built;
    }

    private static MailRow BuildRow(SnapshotRow row, string zone, bool use24Hour) => row switch
    {
        SnapshotRow.Flat flat => new MailRow
        {
            Id = "m:" + flat.Row.Account + ":" + flat.Row.Key,
            Account = flat.Row.Account,
            IsThread = false,
            Key = flat.Row.Key,
            LatestKey = flat.Row.Key,
            Title = string.IsNullOrEmpty(flat.Row.Subject) ? L10n.MailNoSubject() : flat.Row.Subject,
            RawSubject = flat.Row.Subject,
            Subtitle = flat.Row.From,
            Avatar = AvatarItem.From(flat.Row.Avatar),
            DateText = TimeZones.RelativeDate(flat.Row.Date, zone, use24Hour),
            Date = flat.Row.Date,
            Unread = flat.Row.Unread,
            Flagged = flat.Row.Flagged,
            Draft = flat.Row.Draft,
            HasAttachment = flat.Row.HasAttachment,
            Importance = flat.Row.Importance,
            MessageCount = 1,
            Labels = RowLabelsOf(flat.Row.Account, flat.Row.Labels, flat.Row.MoreLabels),
        },
        SnapshotRow.Thread thread => new MailRow
        {
            Id = "t:" + thread.Row.Account + ":" + thread.Row.ThreadId,
            Account = thread.Row.Account,
            IsThread = true,
            Key = thread.Row.ThreadId,
            LatestKey = thread.Row.LatestKey,
            Title = string.IsNullOrEmpty(thread.Row.Subject) ? L10n.MailNoSubject() : thread.Row.Subject,
            RawSubject = thread.Row.Subject,
            Subtitle = thread.Row.LatestFrom,
            Avatar = AvatarItem.From(thread.Row.Avatar),
            DateText = TimeZones.RelativeDate(thread.Row.LatestDate, zone, use24Hour),
            Date = thread.Row.LatestDate,
            // A conversation is unread if anything in it is, the header is a summary, and the
            // unread dot and the bold weight both read off this.
            Unread = thread.Row.UnreadCount > 0,
            // Flagged while anything on it is, which is when its menu offers Clear flag.
            Flagged = thread.Row.Flagged,
            HasAttachment = thread.Row.HasAttachment,
            Importance = thread.Row.Importance,
            MessageCount = thread.Row.MessageCount,
            // The union of its messages' labels (docs/labels.md rule 21).
            Labels = RowLabelsOf(thread.Row.Account, thread.Row.Labels, thread.Row.MoreLabels),
            // The whole conversation as sub-rows the expanded thread reveals (newest first).
            Messages = thread.Row.Messages.Select(m => new ThreadMessageItem
            {
                Account = m.Account,
                Key = m.Key,
                Subject = string.IsNullOrEmpty(thread.Row.Subject) ? L10n.MailNoSubject() : thread.Row.Subject,
                RawSubject = thread.Row.Subject,
                FromText = m.From,
                Avatar = AvatarItem.From(m.Avatar),
                DateText = TimeZones.RelativeDate(m.Date, zone, use24Hour),
                Date = m.Date,
                PreviewText = m.Preview,
                Unread = m.Unread,
                Flagged = m.Flagged,
                Outgoing = m.Outgoing,
                Draft = m.Draft,
                HasAttachment = m.HasAttachment,
                Importance = m.Importance,
                Labels = RowLabelsOf(m.Account, m.Labels, m.MoreLabels),
            }).ToList(),
        },
        _ => throw new InvalidOperationException("unknown snapshot row kind"),
    };

    // The avatar is part of what makes two rows the same row, because a photo arrives in a LATER
    // snapshot than the row it belongs to (docs/avatars.md, "Resolution never blocks a row"). Left
    // out, every other field would match, the reconcile would keep the container it already had,
    // and no face would ever appear on a row that has one, with nothing about the result looking
    // wrong. The instant is compared for a like reason: the relative label can stay as it was
    // ("Mon") while the date a row opens with has moved.
    private static bool SameRow(MailRow a, MailRow b) =>
        a.IsThread == b.IsThread && a.Title == b.Title && a.Subtitle == b.Subtitle
        && a.DateText == b.DateText && a.Date == b.Date
        && a.Unread == b.Unread && a.Flagged == b.Flagged && a.Draft == b.Draft
        && a.HasAttachment == b.HasAttachment && a.Importance == b.Importance
        && a.MessageCount == b.MessageCount
        && a.Avatar == b.Avatar
        && a.Labels.Equals(b.Labels)
        && MailRow.SameSubRows(a.Messages, b.Messages);
}
