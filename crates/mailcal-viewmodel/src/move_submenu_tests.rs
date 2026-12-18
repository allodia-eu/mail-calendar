use super::*;
use crate::folders::FolderDelete;

fn folder(key: &str, name: &str, parent: Option<&str>, depth: u32) -> FolderRow {
    FolderRow {
        key: key.to_owned(),
        name: name.to_owned(),
        role: None,
        unread: 0,
        parent: parent.map(str::to_owned),
        depth,
        has_children: false,
        expanded: false,
        visible: true,
        pending: false,
        in_trash: false,
        delete: FolderDelete::Trash,
        editable: true,
        accepts_folders: true,
        accepts_messages: true,
    }
}

fn inbox() -> FolderRow {
    FolderRow {
        role: Some(FolderRole::Inbox),
        editable: false,
        ..folder("inbox", "INBOX", None, 0)
    }
}

/// Inbox; Projects (holds no mail) › Acme, Beta; Receipts.
fn tree() -> Vec<FolderRow> {
    vec![
        inbox(),
        FolderRow {
            accepts_messages: false,
            ..folder("projects", "Projects", None, 0)
        },
        folder("acme", "Acme", Some("projects"), 1),
        folder("beta", "Beta", Some("projects"), 1),
        folder("receipts", "Receipts", None, 0),
    ]
}

fn tree_items(submenu: &RowSubmenu) -> Vec<(&str, bool, bool)> {
    submenu
        .sections
        .iter()
        .flatten()
        .filter_map(|item| match item {
            SubmenuItem::Folder(f) => Some((f.key.as_str(), f.destination, f.enabled)),
            _ => None,
        })
        .collect()
}

fn recent_keys(submenu: &RowSubmenu) -> Vec<&str> {
    submenu
        .sections
        .iter()
        .flatten()
        .filter_map(|item| match item {
            SubmenuItem::RecentFolder(f) => Some(f.key.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_tree_lists_every_destination_in_the_panes_order_and_leaves_out_the_folder_on_screen() {
    let submenu = move_submenu(&tree(), Some("inbox"), &[], &|_| true);
    assert_eq!(
        submenu.sections.len(),
        1,
        "no recent folders, no empty section"
    );
    assert_eq!(
        tree_items(&submenu),
        [
            ("projects", false, false),
            ("acme", true, true),
            ("beta", true, true),
            ("receipts", true, true),
        ],
        "a folder that takes no mail is listed for the ones inside it, and opens only them"
    );
}

#[test]
fn a_folder_is_drawn_inside_its_parent_and_named_by_its_path() {
    let submenu = move_submenu(&tree(), None, &[], &|_| true);
    let acme = submenu.sections[0]
        .iter()
        .find_map(|item| match item {
            SubmenuItem::Folder(f) if f.key == "acme" => Some(f),
            _ => None,
        })
        .unwrap();
    assert_eq!(acme.parent.as_deref(), Some("projects"));
    assert_eq!(
        acme.path,
        [FolderStep {
            name: "Projects".to_owned(),
            role: None
        }]
    );
}

#[test]
fn a_folder_the_move_would_take_nothing_to_is_listed_disabled() {
    let submenu = move_submenu(&tree(), None, &[], &|key| key != "receipts");
    let receipts = tree_items(&submenu)
        .into_iter()
        .find(|(key, ..)| *key == "receipts")
        .unwrap();
    assert_eq!(receipts, ("receipts", true, false));
}

#[test]
fn recent_folders_come_first_newest_first_and_only_where_they_are_still_destinations() {
    let recent = ["gone", "receipts", "projects", "inbox", "acme"].map(str::to_owned);
    let submenu = move_submenu(&tree(), Some("inbox"), &recent, &|_| true);
    assert_eq!(submenu.sections.len(), 2);
    assert_eq!(
        recent_keys(&submenu),
        ["receipts", "acme"],
        "a folder since removed, one that takes no mail and the one on screen are left out"
    );
}

#[test]
fn no_more_than_five_recent_folders_are_listed() {
    let rows: Vec<FolderRow> = (0..8)
        .map(|n| folder(&format!("f{n}"), &format!("F{n}"), None, 0))
        .collect();
    let recent: Vec<String> = (0..8).map(|n| format!("f{n}")).collect();
    let submenu = move_submenu(&rows, None, &recent, &|_| true);
    assert_eq!(recent_keys(&submenu), ["f0", "f1", "f2", "f3", "f4"]);
    assert_eq!(RECENT_MOVES, 5);
}

#[test]
fn an_account_with_nowhere_to_move_to_has_an_empty_submenu() {
    let submenu = move_submenu(&[inbox()], Some("inbox"), &["inbox".to_owned()], &|_| true);
    assert_eq!(submenu.sections.len(), 0, "{:?}", submenu.sections);
}

#[test]
fn a_parent_chain_that_loops_ends_rather_than_hanging() {
    let rows = vec![
        folder("a", "A", Some("b"), 1),
        folder("b", "B", Some("a"), 1),
    ];
    let submenu = move_submenu(&rows, None, &[], &|_| true);
    assert_eq!(tree_items(&submenu).len(), 2);
}

#[test]
fn a_folder_moved_to_goes_first_once_and_the_oldest_falls_off() {
    let mut recent = Vec::new();
    assert!(remember_folder(&mut recent, "a"));
    assert!(remember_folder(&mut recent, "b"));
    assert!(!remember_folder(&mut recent, "b"), "already the newest");
    assert!(remember_folder(&mut recent, "a"));
    assert_eq!(recent, ["a", "b"]);
    for n in 0..20 {
        remember_folder(&mut recent, &format!("f{n}"));
    }
    assert_eq!(recent.len(), 2 * RECENT_MOVES);
    assert_eq!(recent[0], "f19");
}
