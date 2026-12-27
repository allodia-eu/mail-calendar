//! The folder **tree**: which row a folder is drawn under, in what order, and how deep.
//!
//! The ordering of one flat level and the account switcher beside it are covered by
//! `mailcal-viewmodel`'s `view_tests`. The rules are `docs/folder-pane.md`.

use engine_core::{
    ids::MailboxId,
    mail::{Mailbox, MailboxRole},
};

use super::{FolderRole, FolderRow, folder_paths, sorted_folder_rows};

/// A mailbox with a role.
fn roled(key: &str, name: &str, role: MailboxRole) -> Mailbox {
    let mut mailbox = Mailbox::new(MailboxId::try_from(key).unwrap(), name);
    mailbox.role = Some(role);
    mailbox
}

/// A folder filed inside another one, the way every adapter reports it: its own name, and the
/// parent's id.
fn nested(key: &str, name: &str, parent: &str) -> Mailbox {
    let mut mailbox = Mailbox::new(MailboxId::try_from(key).unwrap(), name);
    mailbox.parent = Some(MailboxId::try_from(parent).unwrap());
    mailbox
}

/// A roleless top-level folder.
fn plain(key: &str, name: &str) -> Mailbox {
    Mailbox::new(MailboxId::try_from(key).unwrap(), name)
}

/// `(key, depth, parent)` per row, which is the shape every assertion here is about.
fn shape(rows: &[FolderRow]) -> Vec<(&str, u32, Option<&str>)> {
    rows.iter()
        .map(|row| (row.key.as_str(), row.depth, row.parent.as_deref()))
        .collect()
}

#[test]
fn a_folder_is_drawn_under_the_one_it_is_filed_in_depth_first() {
    // Listed in an order no pane would draw: a grandchild before its parent, a parent after
    // its own sibling. The projection is what puts each folder immediately beneath the folder
    // that holds it.
    let rows = sorted_folder_rows(&[
        nested("Clients/Acme/2024", "2024", "Clients/Acme"),
        plain("Zebra", "Zebra"),
        nested("Clients/Acme", "Acme", "Clients"),
        plain("Clients", "Clients"),
    ]);

    assert_eq!(
        shape(&rows),
        vec![
            ("Clients", 0, None),
            ("Clients/Acme", 1, Some("Clients")),
            ("Clients/Acme/2024", 2, Some("Clients/Acme")),
            ("Zebra", 0, None),
        ]
    );
    // A disclosure control belongs on the two that hold folders, and on neither of the others.
    let holds: Vec<bool> = rows.iter().map(|row| row.has_children).collect();
    assert_eq!(holds, vec![true, true, false, false]);
}

#[test]
fn siblings_keep_the_canonical_order_within_their_own_branch() {
    // The order one level of the pane has always had, applied to each level rather than to
    // the list as a whole: two branches, each sorted among itself and nowhere else.
    let rows = sorted_folder_rows(&[
        plain("B", "B"),
        plain("A", "A"),
        nested("B/zebra", "zebra", "B"),
        nested("A/zebra", "zebra", "A"),
        nested("B/apricot", "apricot", "B"),
        nested("A/apricot", "apricot", "A"),
    ]);

    let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
    assert_eq!(
        keys,
        vec!["A", "A/apricot", "A/zebra", "B", "B/apricot", "B/zebra"]
    );
}

#[test]
fn a_role_bearing_folder_is_drawn_at_the_top_however_the_server_files_it() {
    // Gmail files Sent, Drafts and Trash inside a `[Gmail]` container over IMAP. Burying the
    // folder a person reaches for most inside something their provider invented is what no
    // mail client does, and we already give these folders our own name, so we give them their
    // own place too.
    let mut sent = roled("[Gmail]/Sent Mail", "Sent Mail", MailboxRole::Sent);
    sent.parent = Some(MailboxId::try_from("[Gmail]").unwrap());
    let mut important = roled("[Gmail]/Important", "Important", MailboxRole::Important);
    important.parent = Some(MailboxId::try_from("[Gmail]").unwrap());
    let rows = sorted_folder_rows(&[
        plain("[Gmail]", "[Gmail]"),
        sent,
        important,
        roled("INBOX", "Inbox", MailboxRole::Inbox),
        nested("[Gmail]/Spam-ish", "Spam-ish", "[Gmail]"),
    ]);

    assert_eq!(
        shape(&rows),
        vec![
            ("INBOX", 0, None),
            ("[Gmail]/Sent Mail", 0, None),
            // `Important` ranks after the six named roles but is still a role, so it is hoisted.
            ("[Gmail]/Important", 0, None),
            // The container stays, holding whatever has no role of its own.
            ("[Gmail]", 0, None),
            ("[Gmail]/Spam-ish", 1, Some("[Gmail]")),
        ]
    );
}

#[test]
fn a_providers_all_mail_gets_no_row_because_the_accounts_own_all_mail_is_that_place() {
    // An IMAP server's `\All` mailbox beside the account's own All Mail destination would be
    // the same words on two rows (rule 30).
    let mut all = roled("[Gmail]/All Mail", "All Mail", MailboxRole::All);
    all.parent = Some(MailboxId::try_from("[Gmail]").unwrap());
    let rows = sorted_folder_rows(&[
        roled("INBOX", "INBOX", MailboxRole::Inbox),
        all,
        plain("[Gmail]", "[Gmail]"),
    ]);

    assert_eq!(shape(&rows), vec![("INBOX", 0, None), ("[Gmail]", 0, None)]);
}

#[test]
fn the_archive_the_engine_makes_for_a_gmail_label_list_is_an_ordinary_archive_row() {
    // Gmail has no archive folder; the engine presents the home of archived mail as `ALL_MAIL`,
    // named Archive and carrying the Archive role, so it is drawn like any other Archive.
    let rows = sorted_folder_rows(&[
        roled("INBOX", "INBOX", MailboxRole::Inbox),
        roled("ALL_MAIL", "Archive", MailboxRole::Archive),
        nested("ALL_MAIL/Kept", "Kept", "ALL_MAIL"),
    ]);

    assert_eq!(
        shape(&rows),
        vec![
            ("INBOX", 0, None),
            ("ALL_MAIL", 0, None),
            ("ALL_MAIL/Kept", 1, Some("ALL_MAIL")),
        ]
    );
}

#[test]
fn the_services_own_records_get_no_row_and_its_chats_are_an_ordinary_folder() {
    // Microsoft 365's Sync Issues and the folders under it hold the service's bookkeeping, no
    // mail anyone filed; Conversation History holds the user's own chats, and reads as any
    // folder of theirs does (rule 35).
    let mut conflicts = roled("Conflicts", "Conflicts", MailboxRole::ServerRecords);
    conflicts.parent = Some(MailboxId::try_from("SyncIssues").unwrap());
    let rows = sorted_folder_rows(&[
        roled("Chats", "Conversation History", MailboxRole::ChatHistory),
        roled("SyncIssues", "Sync Issues", MailboxRole::ServerRecords),
        conflicts,
        plain("Acme", "Acme"),
        roled("INBOX", "Inbox", MailboxRole::Inbox),
    ]);

    assert_eq!(
        shape(&rows),
        vec![("INBOX", 0, None), ("Acme", 0, None), ("Chats", 0, None)]
    );
    assert_eq!(
        rows[2].role,
        Some(FolderRole::Other),
        "named by the server, drawn as its own"
    );
}

#[test]
fn a_folder_whose_parent_the_account_does_not_list_is_drawn_at_the_top() {
    // An unsubscribed or hidden intermediate: the row has to go somewhere, and it cannot go
    // under a row that is not there. Its own name is all it has, which is the trade for not
    // dropping it.
    let rows = sorted_folder_rows(&[nested("Work/Clients", "Clients", "Work")]);

    assert_eq!(shape(&rows), vec![("Work/Clients", 0, None)]);
}

#[test]
fn every_folder_gets_a_row_even_when_the_parents_form_a_cycle() {
    // No server should be able to report this. If one does, a folder missing from the pane is
    // a folder whose mail the user has no way to open, so each still gets a row.
    let rows = sorted_folder_rows(&[nested("A", "A", "B"), nested("B", "B", "A")]);

    let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
    assert_eq!(keys.len(), 2);
    assert!(keys.contains(&"A") && keys.contains(&"B"));
    assert!(rows.iter().all(|row| row.depth == 0));
}

#[test]
fn a_flat_list_names_a_folder_by_the_folders_it_sits_inside() {
    // The sync-settings push list has no indent to say where a folder is, and every adapter now
    // names a folder by its own name alone: two rows reading `2024` would be one word each.
    let rows = sorted_folder_rows(&[
        plain("Clients", "Clients"),
        nested("Clients/Acme", "2024", "Clients"),
        nested("Clients/Beta", "2024", "Clients"),
        plain("Zebra", "Zebra"),
    ]);

    assert_eq!(
        folder_paths(&rows),
        vec![
            "Clients".to_owned(),
            "Clients / 2024".to_owned(),
            "Clients / 2024".to_owned(),
            "Zebra".to_owned(),
        ]
    );
}

#[test]
fn a_path_is_built_from_the_parents_not_from_the_name() {
    // A folder the pane hoisted to the top has no prefix, and neither has an orphan: the walk
    // follows the rows own parents, so it says exactly what the pane draws.
    let mut sent = roled("[Gmail]/Sent Mail", "Sent Mail", MailboxRole::Sent);
    sent.parent = Some(MailboxId::try_from("[Gmail]").unwrap());
    let rows = sorted_folder_rows(&[
        plain("[Gmail]", "[Gmail]"),
        sent,
        nested("Work/Clients", "Clients", "Work"),
    ]);

    let paths = folder_paths(&rows);
    assert!(paths.contains(&"Sent Mail".to_owned()), "{paths:?}");
    assert!(paths.contains(&"Clients".to_owned()), "{paths:?}");
}

#[test]
fn the_projection_leaves_expansion_open_for_the_core_to_stamp() {
    // `App::restamp_expansion` is what fills these in, at publish time, so a rebuild that
    // began before the user's chevron cannot publish the state as it was then. Until then a
    // folder that holds folders reads as open, which is what an untouched one is.
    let rows = sorted_folder_rows(&[
        plain("Clients", "Clients"),
        nested("Clients/Acme", "Acme", "Clients"),
    ]);

    assert!(rows[0].expanded);
    assert!(rows.iter().all(|row| row.visible));
    // Never "expanded" with nothing inside: there would be no tree to open.
    assert!(!rows[1].expanded);
}

#[test]
fn a_hidden_folder_does_not_leave_its_children_without_a_row() {
    // The all-mail folder is dropped, so what is filed inside it has no parent to be drawn
    // under and goes to the top rather than vanishing.
    let all = roled("All", "All Mail", MailboxRole::All);
    let rows = sorted_folder_rows(&[all, nested("All/Kept", "Kept", "All")]);

    assert_eq!(shape(&rows), vec![("All/Kept", 0, None)]);
}

#[test]
fn a_folder_listed_twice_is_its_first_listing() {
    // An id names one folder. Listed twice, it gets one row, and that row is the first listing,
    // although the second sorts first by name.
    let rows = sorted_folder_rows(&[plain("Work", "Zeta"), plain("Work", "Alpha")]);

    assert_eq!(shape(&rows), vec![("Work", 0, None)]);
    assert_eq!(rows[0].name, "Zeta");
}

#[test]
fn a_hoisted_folder_keeps_its_role_and_leaves_its_container_childless() {
    let mut sent = roled("[Gmail]/Sent Mail", "Sent Mail", MailboxRole::Sent);
    sent.parent = Some(MailboxId::try_from("[Gmail]").unwrap());
    let rows = sorted_folder_rows(&[plain("[Gmail]", "[Gmail]"), sent]);

    let sent = rows
        .iter()
        .find(|row| row.key.ends_with("Sent Mail"))
        .unwrap();
    assert_eq!(sent.role, Some(FolderRole::Sent));
    assert_eq!(sent.parent, None);
    let container = rows.iter().find(|row| row.key == "[Gmail]").unwrap();
    assert!(!container.has_children);
}

#[cfg(feature = "serde")]
#[test]
fn a_row_crosses_json_and_comes_back_equal() {
    let rows = sorted_folder_rows(&[
        roled("INBOX", "Inbox", MailboxRole::Inbox),
        plain("Clients", "Clients"),
        nested("Clients/Acme", "Acme", "Clients"),
    ]);

    let json = serde_json::to_string(&rows).unwrap();
    let back: Vec<FolderRow> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, rows);
    assert!(json.contains("\"role\":\"inbox\""), "{json}");
}

#[cfg(feature = "serde")]
#[test]
fn a_row_serialises_to_exactly_these_fields() {
    let row = FolderRow {
        key: "Clients".to_owned(),
        name: "Clients".to_owned(),
        role: None,
        unread: 3,
        parent: None,
        depth: 0,
        has_children: true,
        expanded: true,
        visible: true,
        pending: false,
        in_trash: false,
        delete: super::FolderDelete::Trash,
        editable: false,
        accepts_folders: true,
        accepts_messages: false,
    };

    assert_eq!(
        serde_json::to_string(&row).unwrap(),
        concat!(
            r#"{"key":"Clients","name":"Clients","role":null,"unread":3,"parent":null,"#,
            r#""depth":0,"has_children":true,"expanded":true,"visible":true,"pending":false,"#,
            r#""in_trash":false,"delete":"trash","editable":false,"accepts_folders":true,"accepts_messages":false}"#,
        )
    );
}

#[cfg(feature = "serde")]
#[test]
fn every_role_has_a_fixed_wire_name() {
    let names: Vec<String> = [
        FolderRole::Inbox,
        FolderRole::Drafts,
        FolderRole::Sent,
        FolderRole::Archive,
        FolderRole::Junk,
        FolderRole::Trash,
        FolderRole::Important,
        FolderRole::Other,
    ]
    .iter()
    .map(|role| serde_json::to_string(role).unwrap())
    .collect();

    assert_eq!(
        names,
        [
            r#""inbox""#,
            r#""drafts""#,
            r#""sent""#,
            r#""archive""#,
            r#""junk""#,
            r#""trash""#,
            r#""important""#,
            r#""other""#,
        ]
    );
}

#[cfg(feature = "serde")]
#[test]
fn a_role_this_build_does_not_know_reads_as_other() {
    let role: FolderRole = serde_json::from_str(r#""snoozed""#).unwrap();
    assert_eq!(role, FolderRole::Other);
}

/// What the JSON above is to a browser host: an absent role or parent is `null` there, never a
/// missing key, and a value is its wire name.
#[cfg(feature = "ts")]
#[test]
fn the_typescript_declarations_say_what_the_json_holds() {
    use tsify::Tsify;

    let row = FolderRow::DECL;
    assert!(row.contains("role: FolderRole | null;"), "{row}");
    assert!(row.contains("parent: string | null;"), "{row}");
    assert!(FolderRole::DECL.contains(r#""inbox""#));
    assert!(super::FolderDelete::DECL.contains(r#""permanent""#));
    assert!(crate::FolderNameCheck::DECL.contains(r#""surrounded""#));
}
