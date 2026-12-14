//! What a search covers and its order. Runs without the `engine` feature.

use std::cmp::Ordering;

use engine_core::{
    ids::MailboxId,
    mail::{Mailbox, MailboxRole},
    time::UtcDateTime,
};

use super::{HitFilter, SearchScope, SearchScopeMenu, search_order, search_scope_menu, searched};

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
fn all_mailboxes_searches_every_account_without_its_trash() {
    let accounts = accounts();
    let out = searched(
        SearchScope::AllMailboxes,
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
    assert_eq!(out, [(&"b", HitFilter::Within(vec!["b-trash".into()]))]);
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
            (&"a", HitFilter::Within(vec!["a-inbox".into()])),
            (&"b", HitFilter::Within(vec!["b-inbox".into()])),
        ]
    );
}

#[test]
fn a_filter_keeps_what_its_scope_holds() {
    let except = HitFilter::ExceptTrash(Some("t".into()));
    assert!(except.keeps(["i"]));
    assert!(!except.keeps(["i", "t"]), "a copy in Trash is left out");
    assert!(HitFilter::ExceptTrash(None).keeps(["t"]));
    assert!(HitFilter::Within(vec!["i".into()]).keeps(["x", "i"]));
    assert!(!HitFilter::Within(vec!["i".into()]).keeps(["x"]));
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

fn child(key: &str, parent: &str) -> Mailbox {
    let mut mailbox = Mailbox::new(MailboxId::try_from(key).unwrap(), key);
    mailbox.parent = Some(MailboxId::try_from(parent).unwrap());
    mailbox
}

#[test]
fn the_default_is_the_current_mailbox() {
    assert_eq!(SearchScope::default(), SearchScope::CurrentMailbox);
}

#[test]
fn the_current_mailbox_is_the_open_account_without_its_trash() {
    let accounts = accounts();
    let out = searched(
        SearchScope::CurrentMailbox,
        Some(&"b"),
        Some("b-inbox"),
        &accounts,
    );
    assert_eq!(
        out,
        [(&"b", HitFilter::ExceptTrash(Some("b-trash".into())))]
    );
}

#[test]
fn in_the_unified_view_the_current_mailbox_is_every_account() {
    let accounts = accounts();
    assert_eq!(
        searched(SearchScope::CurrentMailbox, None, None, &accounts),
        searched(SearchScope::AllMailboxes, None, None, &accounts),
    );
}

#[test]
fn subfolders_take_in_every_folder_inside_at_any_depth() {
    let mut accounts = accounts();
    accounts[0].1.extend([
        child("a-projects", "a-inbox"),
        child("a-2026", "a-projects"),
        child("a-other", "a-trash"),
    ]);
    let open = searched(
        SearchScope::Subfolders,
        Some(&"a"),
        Some("a-projects"),
        &accounts,
    );
    assert_eq!(
        open,
        [(
            &"a",
            HitFilter::Within(vec!["a-projects".into(), "a-2026".into()])
        )]
    );
    let unified = searched(SearchScope::Subfolders, None, None, &accounts);
    assert_eq!(
        unified[0],
        (
            &"a",
            HitFilter::Within(vec!["a-inbox".into(), "a-projects".into(), "a-2026".into()])
        )
    );
    assert_eq!(
        unified[1],
        (&"b", HitFilter::Within(vec!["b-inbox".into()]))
    );
}

#[test]
fn a_folder_cycle_does_not_loop() {
    let accounts = vec![("a", vec![child("x", "y"), child("y", "x")])];
    let out = searched(SearchScope::Subfolders, Some(&"a"), Some("x"), &accounts);
    assert_eq!(
        out,
        [(&"a", HitFilter::Within(vec!["x".into(), "y".into()]))]
    );
}

#[test]
fn the_menu_offers_every_scope_while_an_account_is_open() {
    assert_eq!(
        search_scope_menu(SearchScope::Subfolders, true),
        SearchScopeMenu {
            offered: vec![
                SearchScope::CurrentFolder,
                SearchScope::Subfolders,
                SearchScope::CurrentMailbox,
                SearchScope::AllMailboxes,
            ],
            chosen: SearchScope::Subfolders,
        }
    );
}

#[test]
fn the_unified_menu_reads_the_current_mailbox_as_all_of_them() {
    let menu = search_scope_menu(SearchScope::CurrentMailbox, false);
    assert!(!menu.offered.contains(&SearchScope::CurrentMailbox));
    assert_eq!(menu.chosen, SearchScope::AllMailboxes);
    assert_eq!(
        search_scope_menu(SearchScope::CurrentFolder, false).chosen,
        SearchScope::CurrentFolder
    );
}
