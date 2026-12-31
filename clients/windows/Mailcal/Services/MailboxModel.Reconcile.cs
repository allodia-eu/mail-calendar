// When two projected accounts, or two folders, draw alike: what the folder pane's list is updated by
// (AccountList.Update). Split from MailboxModel.Projection.cs to keep that file under the 500-line
// limit.

using System.Linq;
using Allodia.Mailcal.ViewModels;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    /// <summary>Whether two projected accounts are the same in every way the sidebar draws.</summary>
    private static bool Same(AccountItem a, AccountItem b) =>
        a.Id == b.Id
        && a.Email == b.Email
        // The label is drawn (the composer's From), so a name that moved with nothing else has to
        // reach the projection, exactly as an unread count does.
        && a.SendLabel == b.SendLabel
        && a.Expanded == b.Expanded
        && a.ManagesFolders == b.ManagesFolders
        && a.Folders.Count == b.Folders.Count
        && a.Folders.Zip(b.Folders).All(pair => SameFolder(pair.First, pair.Second));

    /// <summary>Whether two projected folders draw alike. The place in the tree and what the row
    /// offers count too: a folder moved under the same key (every transport but IMAP keeps it)
    /// changes nothing else, and a change that has just reached the server changes only
    /// <see cref="FolderItem.Pending"/>. Expansion is left out on purpose, it is moved locally first
    /// (<see cref="SetFolderExpanded"/>) and a snapshot from before that must not spring it back.</summary>
    private static bool SameFolder(FolderItem a, FolderItem b) =>
        a.Key == b.Key
        && a.Name == b.Name
        && a.Role == b.Role
        && a.Unread == b.Unread
        && a.Parent == b.Parent
        && a.HasChildren == b.HasChildren
        && a.Pending == b.Pending
        && a.Delete == b.Delete
        && a.Editable == b.Editable
        && a.AcceptsFolders == b.AcceptsFolders
        && a.AcceptsMessages == b.AcceptsMessages;
}
