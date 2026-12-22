// One mailbox-list row as the list draws it, built from the core's snapshot row, and when two of
// them are the same row: what the reconcile keeps a row's container by (MailboxModel.Projection.cs).

using System.Linq;
using Allodia.Mailcal.ViewModels;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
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
