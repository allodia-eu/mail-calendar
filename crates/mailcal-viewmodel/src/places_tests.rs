//! Which folder a move lands in, and which folders are Sent. Runs without the `engine` feature.

use engine_core::{
    ids::{AccountId, MailboxId},
    mail::{Mailbox, MailboxRole},
};

use super::{account_places, move_target, sent_ids};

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
    let places = account_places(&AccountId::try_from("acct-1").unwrap(), &mailboxes);
    assert_eq!(places.account, "acct-1");
    assert_eq!(places.inbox, Some(id("in")));
    assert_eq!(places.archive, Some(id("arc")));
    assert_eq!(places.trash, Some(id("bin")));
    assert_eq!(places.junk, None);
    assert_eq!(places.kept, [id("sent")]);
}
