use engine_api::{AccountId, Mailbox, MailboxCounts, MailboxId};
use mailcal_viewmodel::ListFilter;

use super::{FilteredList, FolderCount, FolderCountStore, Known};

fn account(id: &str) -> AccountId {
    AccountId::try_from(id).unwrap()
}

fn mailbox(id: &str) -> MailboxId {
    MailboxId::try_from(id).unwrap()
}

/// `folder` as the server lists it, holding `total`.
fn listed(folder: &str, total: Option<u32>) -> Mailbox {
    let mut listed = Mailbox::new(mailbox(folder), folder);
    listed.total_count = total;
    listed
}

fn holding(total: usize) -> FolderCount {
    FolderCount::of(&listed("any", None), MailboxCounts { total, unread: 0 })
}

/// Counts `folder` of `owner` at `total`, with nothing changing meanwhile.
fn counted(store: &FolderCountStore, owner: &str, folder: &str, total: usize) {
    let (owner, folder) = (account(owner), mailbox(folder));
    let seen = store.look_at_folder(&owner, &folder);
    store.keep_folder(&owner, &folder, seen, holding(total));
}

fn known(store: &FolderCountStore, owner: &str, folder: &str) -> Known<FolderCount> {
    store.folder(&account(owner), &mailbox(folder))
}

#[test]
fn a_count_stands_until_its_own_folder_changes() {
    let store = FolderCountStore::default();
    assert_eq!(known(&store, "a", "inbox"), Known::Unknown);
    counted(&store, "a", "inbox", 5);
    counted(&store, "a", "archive", 7);
    counted(&store, "b", "inbox", 9);

    store.mail_changed(&account("a"), Some(&mailbox("inbox")));

    assert_eq!(known(&store, "a", "inbox"), Known::Stale(holding(5)));
    assert_eq!(known(&store, "a", "archive"), Known::Current(holding(7)));
    assert_eq!(known(&store, "b", "inbox"), Known::Current(holding(9)));

    store.mail_changed(&account("a"), None);
    assert_eq!(known(&store, "a", "archive"), Known::Stale(holding(7)));
    assert_eq!(known(&store, "b", "inbox"), Known::Current(holding(9)));
}

#[test]
fn a_standing_count_follows_what_the_server_says_and_a_stale_one_does_not() {
    let store = FolderCountStore::default();
    counted(&store, "a", "inbox", 5);
    let (more, held) = (listed("inbox", Some(8)), holding(5).held);

    store.pair_folder(&account("a"), &more);
    let paired = FolderCount::of(&more, held);
    assert_eq!(known(&store, "a", "inbox"), Known::Current(paired));

    store.mail_changed(&account("a"), None);
    store.pair_folder(&account("a"), &listed("inbox", Some(9)));
    assert_eq!(known(&store, "a", "inbox"), Known::Stale(paired));
}

#[test]
fn a_change_while_counting_leaves_the_count_stale() {
    let store = FolderCountStore::default();
    let (owner, folder) = (account("a"), mailbox("inbox"));
    let seen = store.look_at_folder(&owner, &folder);
    store.mail_changed(&owner, Some(&folder));
    store.keep_folder(&owner, &folder, seen, holding(5));
    assert_eq!(known(&store, "a", "inbox"), Known::Stale(holding(5)));
}

#[test]
fn a_count_taken_before_the_mail_was_cleared_is_not_kept() {
    let store = FolderCountStore::default();
    let (owner, folder) = (account("a"), mailbox("inbox"));
    counted(&store, "a", "inbox", 5);
    let seen = store.look_at_folder(&owner, &folder);
    store.mail_cleared(Some(&owner));
    assert_eq!(known(&store, "a", "inbox"), Known::Unknown);
    store.keep_folder(&owner, &folder, seen, holding(5));
    assert_eq!(known(&store, "a", "inbox"), Known::Unknown);
}

#[test]
fn the_reserved_inbox_name_matches_in_any_case_and_no_other_name_does() {
    let store = FolderCountStore::default();
    counted(&store, "a", "Inbox", 5);
    counted(&store, "a", "Archive", 7);
    store.mail_changed(&account("a"), Some(&mailbox("INBOX")));
    store.mail_changed(&account("a"), Some(&mailbox("ARCHIVE")));
    assert_eq!(known(&store, "a", "Inbox"), Known::Stale(holding(5)));
    assert_eq!(known(&store, "a", "Archive"), Known::Current(holding(7)));
}

#[test]
fn a_filtered_count_belongs_to_its_list() {
    let store = FolderCountStore::default();
    let unread = FilteredList {
        accounts: vec![account("a")],
        mailboxes: Some(vec![(account("a"), mailbox("inbox"))]),
        filter: ListFilter::Unread,
    };
    let flagged = FilteredList {
        filter: ListFilter::Flagged,
        ..unread.clone()
    };
    let seen = store.look_at_filtered(&unread);
    store.keep_filtered(&unread, seen, 3);
    assert_eq!(store.filtered(&unread), Known::Current(3));
    assert_eq!(store.filtered(&flagged), Known::Unknown);

    store.mail_changed(&account("b"), None);
    assert_eq!(store.filtered(&unread), Known::Current(3));
    store.mail_changed(&account("a"), None);
    assert_eq!(store.filtered(&unread), Known::Stale(3));

    // A late answer for the list that is gone does not land on the one shown now.
    let seen = store.look_at_filtered(&unread);
    store.look_at_filtered(&flagged);
    store.keep_filtered(&unread, seen, 4);
    assert_eq!(store.filtered(&flagged), Known::Unknown);
}
