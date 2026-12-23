//! Which folder a move lands in, and which folders are Sent. Runs without the `engine` feature.

use engine_core::{
    ids::{AccountId, MailboxId},
    mail::{Mailbox, MailboxRole},
};

use super::{account_places, move_source, move_target, sent_ids};

/// A mailbox with a role.
fn roled(key: &str, name: &str, role: MailboxRole) -> Mailbox {
    let mut mailbox = plain(key, name);
    mailbox.role = Some(role);
    mailbox
}

/// A mailbox without a role.
fn plain(key: &str, name: &str) -> Mailbox {
    Mailbox::new(MailboxId::try_from(key).unwrap(), name)
}

/// The folder keyed `key`.
fn id(key: &str) -> MailboxId {
    MailboxId::try_from(key).unwrap()
}

/// The key of the folder a move to `role` lands in.
fn target<'a>(mailboxes: &'a [Mailbox], role: &MailboxRole) -> Option<&'a str> {
    move_target(mailboxes, role).map(|mailbox| mailbox.id.key().as_str())
}

#[test]
fn a_role_is_found_by_its_special_use_tag() {
    let mailboxes = [
        roled("in", "Inbox", MailboxRole::Inbox),
        roled("arc", "Old mail", MailboxRole::Archive),
        roled("bin", "Rubbish", MailboxRole::Trash),
        roled("spam", "Filtered", MailboxRole::Junk),
    ];
    assert_eq!(target(&mailboxes, &MailboxRole::Archive), Some("arc"));
    assert_eq!(target(&mailboxes, &MailboxRole::Trash), Some("bin"));
    assert_eq!(target(&mailboxes, &MailboxRole::Junk), Some("spam"));
    assert_eq!(target(&mailboxes, &MailboxRole::Inbox), Some("in"));
}

#[test]
fn the_tag_wins_over_a_conventional_name_wherever_either_is_listed() {
    let mailboxes = [
        plain("named", "Archive"),
        roled("tagged", "Kept", MailboxRole::Archive),
    ];
    assert_eq!(target(&mailboxes, &MailboxRole::Archive), Some("tagged"));
}

#[test]
fn of_several_folders_with_the_role_the_first_listed_wins() {
    let mailboxes = [
        roled("first", "Archive", MailboxRole::Archive),
        roled("second", "Archive 2", MailboxRole::Archive),
    ];
    assert_eq!(target(&mailboxes, &MailboxRole::Archive), Some("first"));
    let named = [plain("a", "Archief"), plain("b", "Archive")];
    assert_eq!(target(&named, &MailboxRole::Archive), Some("a"));
}

#[test]
fn an_untagged_folder_is_found_by_the_leaf_of_its_name_in_any_case() {
    for (name, role) in [
        ("Archieven", MailboxRole::Archive),
        ("INBOX.Archive", MailboxRole::Archive),
        ("Mail/ARCHIV", MailboxRole::Archive),
        ("Deleted Items", MailboxRole::Trash),
        ("INBOX/Papierkorb", MailboxRole::Trash),
        ("Ongewenste e-mail", MailboxRole::Junk),
        ("Courrier indésirable", MailboxRole::Junk),
    ] {
        let mailboxes = [roled("in", "Inbox", MailboxRole::Inbox), plain("x", name)];
        assert_eq!(target(&mailboxes, &role), Some("x"), "{name}");
    }
}

#[test]
fn a_name_only_contains_the_word_is_no_match() {
    let mailboxes = [
        plain("x", "Archive of 2019 projects"),
        plain("y", "Trashy novels"),
    ];
    assert_eq!(target(&mailboxes, &MailboxRole::Archive), None);
    assert_eq!(target(&mailboxes, &MailboxRole::Trash), None);
}

#[test]
fn archive_falls_back_to_all_mail_and_nothing_else_does() {
    let mailboxes = [
        roled("in", "INBOX", MailboxRole::Inbox),
        roled("all", "All Mail", MailboxRole::All),
    ];
    assert_eq!(target(&mailboxes, &MailboxRole::Archive), Some("all"));
    assert_eq!(target(&mailboxes, &MailboxRole::Trash), None);
    assert_eq!(target(&mailboxes, &MailboxRole::Junk), None);
}

#[test]
fn a_named_archive_wins_over_all_mail() {
    let mailboxes = [
        roled("all", "All Mail", MailboxRole::All),
        plain("named", "Archive"),
    ];
    assert_eq!(target(&mailboxes, &MailboxRole::Archive), Some("named"));
}

#[test]
fn no_folder_resolves_on_an_account_without_one() {
    let mailboxes = [
        roled("in", "Inbox", MailboxRole::Inbox),
        plain("p", "Projects"),
    ];
    assert_eq!(target(&mailboxes, &MailboxRole::Archive), None);
    assert_eq!(target(&[], &MailboxRole::Archive), None);
}

#[test]
fn sent_is_every_folder_tagged_or_named_sent() {
    let mailboxes = [
        roled("in", "Inbox", MailboxRole::Inbox),
        roled("sent", "Outgoing", MailboxRole::Sent),
        plain("verzonden", "INBOX.Verzonden items"),
        plain("p", "Sent to the printer"),
    ];
    assert_eq!(sent_ids(&mailboxes), [id("sent"), id("verzonden")]);
}

#[test]
fn an_account_s_places_are_what_each_move_resolves() {
    let mailboxes = [
        roled("in", "Inbox", MailboxRole::Inbox),
        plain("arc", "Archive"),
        roled("bin", "Trash", MailboxRole::Trash),
        roled("sent", "Sent", MailboxRole::Sent),
    ];
    let places = account_places(
        &AccountId::try_from("acct-1").unwrap(),
        &mailboxes,
        Some(false),
    );
    assert_eq!(places.account, "acct-1");
    assert_eq!(places.inbox, Some(id("in")));
    assert_eq!(places.archive, Some(id("arc")));
    assert_eq!(places.trash, Some(id("bin")));
    assert_eq!(places.junk, None);
    assert_eq!(places.kept, [id("sent")]);
    assert_eq!(places.beside_trash, [id("in"), id("arc"), id("sent")]);
}

fn label(key: &str) -> Mailbox {
    let mut mailbox = plain(key, key);
    mailbox.kind = engine_core::mail::MailboxKind::Label;
    mailbox
}

fn source(mailboxes: &[Mailbox], filed: &[&str], shown: Option<&str>) -> Option<String> {
    let filed: Vec<MailboxId> = filed.iter().map(|key| id(key)).collect();
    move_source(mailboxes, &filed, shown, &id("archive")).map(|id| id.key().as_str().to_owned())
}

#[test]
fn a_move_leaves_the_folder_in_view_and_never_a_label() {
    let mailboxes = [
        roled("inbox", "Inbox", MailboxRole::Inbox),
        plain("projects", "Projects"),
        label("Label_1"),
    ];
    let filed = ["inbox", "projects", "Label_1"];
    assert_eq!(
        source(&mailboxes, &filed, Some("projects")).as_deref(),
        Some("projects")
    );
    // A label in view is not a place to leave: the Inbox is.
    assert_eq!(
        source(&mailboxes, &filed, Some("Label_1")).as_deref(),
        Some("inbox")
    );
}

#[test]
fn without_a_folder_in_view_the_inbox_comes_first_then_the_first_place() {
    let mailboxes = [
        plain("projects", "Projects"),
        roled("inbox", "Inbox", MailboxRole::Inbox),
        plain("other", "Other"),
    ];
    assert_eq!(
        source(&mailboxes, &["projects", "inbox"], None).as_deref(),
        Some("inbox")
    );
    assert_eq!(
        source(&mailboxes, &["other", "projects"], None).as_deref(),
        Some("projects")
    );
    assert_eq!(
        source(&mailboxes, &["inbox"], Some("projects")).as_deref(),
        Some("inbox")
    );
}

#[test]
fn a_message_filed_in_no_place_has_no_source() {
    let mailboxes = [
        roled("inbox", "Inbox", MailboxRole::Inbox),
        label("Label_1"),
    ];
    assert_eq!(source(&mailboxes, &["Label_1"], None), None);
    assert_eq!(source(&mailboxes, &[], None), None);
}

#[test]
fn a_view_over_mail_filed_elsewhere_is_no_place_to_leave() {
    let mailboxes = [
        roled("inbox", "Inbox", MailboxRole::Inbox),
        roled("important", "Important", MailboxRole::Important),
    ];
    assert_eq!(
        source(&mailboxes, &["inbox", "important"], Some("important")).as_deref(),
        Some("inbox")
    );
    assert_eq!(source(&mailboxes, &["important"], Some("important")), None);
}

#[test]
fn a_move_to_trash_names_no_folder_to_leave() {
    let mailboxes = [
        roled("inbox", "Inbox", MailboxRole::Inbox),
        plain("projects", "Projects"),
        roled("bin", "Trash", MailboxRole::Trash),
    ];
    let filed = [id("inbox"), id("projects")];
    assert_eq!(
        move_source(&mailboxes, &filed, Some("projects"), &id("bin")),
        None
    );
}

#[test]
fn nothing_is_beside_trash_but_a_folder_that_holds_mail_of_its_own() {
    let mailboxes = [
        roled("inbox", "Inbox", MailboxRole::Inbox),
        roled("bin", "Trash", MailboxRole::Trash),
        roled("all", "All Mail", MailboxRole::All),
        roled("starred", "Starred", MailboxRole::Flagged),
        label("Label_1"),
    ];
    let account = AccountId::try_from("acct-1").unwrap();
    let places = account_places(&account, &mailboxes, Some(false));
    assert_eq!(places.beside_trash, [id("inbox")]);
    let labelled = account_places(&account, &mailboxes, Some(true));
    assert_eq!(
        labelled.beside_trash,
        [],
        "a label stays on a message in Trash"
    );
}
