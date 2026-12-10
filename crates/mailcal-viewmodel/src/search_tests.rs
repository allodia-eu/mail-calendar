//! What a search covers and its order. Runs without the `engine` feature.

use std::cmp::Ordering;

use engine_core::{
    ids::MailboxId,
    mail::{Mailbox, MailboxRole},
    time::UtcDateTime,
};

use super::{HitFilter, SearchScope, search_order, searched};

fn roled(key: &str, role: MailboxRole) -> Mailbox {
    let mut mailbox = Mailbox::new(MailboxId::try_from(key).unwrap(), key);
    mailbox.role = Some(role);
    mailbox
}

/// Two accounts, `a` and `b`, each with an Inbox and a Trash, and `c` with neither.
fn accounts() -> Vec<(&'static str, Vec<Mailbox>)> {
    vec![
        (
            "a",
            vec![
                roled("a-inbox", MailboxRole::Inbox),
                roled("a-trash", MailboxRole::Trash),
            ],
        ),
        (
            "b",
            vec![
                roled("b-inbox", MailboxRole::Inbox),
                roled("b-trash", MailboxRole::Trash),
            ],
        ),
        ("c", Vec::new()),
    ]
}

fn at(text: &str) -> UtcDateTime {
    text.parse().unwrap()
}

#[test]
fn all_folders_searches_every_account_without_its_trash() {
    let accounts = accounts();
    let out = searched(
        SearchScope::AllFolders,
        Some(&"a"),
        Some("a-inbox"),
        &accounts,
    );
    assert_eq!(
        out,
        [
            (&"a", HitFilter::ExceptTrash(Some("a-trash".into()))),
            (&"b", HitFilter::ExceptTrash(Some("b-trash".into()))),
            (&"c", HitFilter::ExceptTrash(None)),
        ]
    );
}

#[test]
fn the_current_folder_is_the_open_accounts_folder_alone() {
    let accounts = accounts();
    let out = searched(
        SearchScope::CurrentFolder,
        Some(&"b"),
        Some("b-trash"),
        &accounts,
    );
    assert_eq!(out, [(&"b", HitFilter::Only("b-trash".into()))]);
    let whole = searched(SearchScope::CurrentFolder, Some(&"b"), None, &accounts);
    assert_eq!(whole, [(&"b", HitFilter::Everything)]);
}

#[test]
fn in_the_unified_view_the_current_folder_is_every_inbox() {
    let accounts = accounts();
    let out = searched(SearchScope::CurrentFolder, None, None, &accounts);
    assert_eq!(
        out,
        [
            (&"a", HitFilter::Only("a-inbox".into())),
            (&"b", HitFilter::Only("b-inbox".into())),
        ]
    );
}

#[test]
fn a_filter_keeps_what_its_scope_holds() {
    let except = HitFilter::ExceptTrash(Some("t".into()));
    assert!(except.keeps(["i"]));
    assert!(!except.keeps(["i", "t"]), "a copy in Trash is left out");
    assert!(HitFilter::ExceptTrash(None).keeps(["t"]));
    assert!(HitFilter::Only("i".into()).keeps(["x", "i"]));
    assert!(!HitFilter::Only("i".into()).keeps(["x"]));
    assert!(HitFilter::Everything.keeps([]));
}

#[test]
fn results_come_newest_first_then_by_key_and_undated_last() {
    let mut rows = [
        (Some(at("2026-01-01T00:00:00Z")), "b"),
        (None, "a"),
        (Some(at("2026-03-01T00:00:00Z")), "z"),
        (Some(at("2026-01-01T00:00:00Z")), "a"),
    ];
    rows.sort_by(|x, y| search_order(*x, *y));
    let keys: Vec<&str> = rows.iter().map(|(_, key)| *key).collect();
    assert_eq!(keys, ["z", "a", "b", "a"]);
    assert_eq!(rows[3].0, None);
    assert_eq!(
        search_order((None, 1), (None, 2)),
        Ordering::Less,
        "two undated results still have an order"
    );
}
