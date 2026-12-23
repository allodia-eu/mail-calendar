//! What a conversation's move takes and where it goes (`docs/row-actions.md`, rule 4). Runs
//! without the `engine` feature.

use engine_core::{
    ids::{AccountId, MailboxId, ProviderKey},
    mail::{Mailbox, MailboxRole},
};

use super::{
    ConversationMessage, ConversationMove, MoveRole, NoMove, conversation_move_to_role,
    conversation_moves, stays_put,
};
use crate::{AccountPlaces, account_places};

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

/// A message filed in `folders`.
fn filed(key: &str, folders: &[&str]) -> ConversationMessage {
    ConversationMessage {
        key: ProviderKey::new(key).unwrap(),
        mailboxes: folders
            .iter()
            .map(|folder| MailboxId::try_from(*folder).unwrap())
            .collect(),
        draft: false,
    }
}

/// A draft filed in `folders`.
fn draft(key: &str, folders: &[&str]) -> ConversationMessage {
    ConversationMessage {
        draft: true,
        ..filed(key, folders)
    }
}

/// An account with an Inbox, a tagged Archive, Trash, Sent and Drafts.
fn account() -> Vec<Mailbox> {
    vec![
        roled("in", "Inbox", MailboxRole::Inbox),
        roled("arc", "Archive", MailboxRole::Archive),
        roled("bin", "Trash", MailboxRole::Trash),
        roled("sent", "Sent", MailboxRole::Sent),
        roled("drafts", "Drafts", MailboxRole::Drafts),
    ]
}

/// Where the moves of the account with `mailboxes` land.
fn places(mailboxes: &[Mailbox]) -> AccountPlaces {
    account_places(&AccountId::try_from("a").unwrap(), mailboxes, Some(false))
}

/// The archive of `messages` on `mailboxes`, as `(target, keys)`.
fn archive(
    messages: &[ConversationMessage],
    mailboxes: &[Mailbox],
) -> Result<(String, Vec<String>), NoMove> {
    conversation_move_to_role(messages, &places(mailboxes), MoveRole::Archive).map(
        |ConversationMove { target, messages }| {
            (
                target.key().as_str().to_owned(),
                messages.iter().map(|key| key.as_str().to_owned()).collect(),
            )
        },
    )
}

#[test]
fn archive_takes_what_was_received_and_leaves_sent_copies_and_drafts() {
    let conversation = [
        filed("r2", &["in"]),
        draft("d1", &["drafts"]),
        filed("s1", &["sent"]),
        filed("r1", &["in"]),
        filed("s2", &["sent"]),
    ];
    assert_eq!(
        archive(&conversation, &account()),
        Ok(("arc".to_owned(), vec!["r2".to_owned(), "r1".to_owned()])),
    );
}

#[test]
fn a_draft_stays_wherever_it_is_filed() {
    // Told by the keyword, never by the folder: a draft filed in the Inbox stays too.
    let conversation = [filed("r1", &["in"]), draft("d1", &["in"])];
    assert_eq!(
        archive(&conversation, &account()),
        Ok(("arc".to_owned(), vec!["r1".to_owned()])),
    );
}

#[test]
fn a_message_also_filed_in_sent_stays() {
    // A label-style account files the owner's reply in Sent and the Inbox at once.
    let conversation = [filed("r1", &["in"]), filed("s1", &["in", "sent"])];
    assert_eq!(
        archive(&conversation, &account()),
        Ok(("arc".to_owned(), vec!["r1".to_owned()])),
    );
}

#[test]
fn a_sent_folder_found_by_name_is_kept_too() {
    let mut mailboxes = account();
    mailboxes.push(plain("old-sent", "INBOX.Sent Items"));
    let conversation = [filed("r1", &["in"]), filed("s1", &["old-sent"])];
    assert_eq!(
        archive(&conversation, &mailboxes),
        Ok(("arc".to_owned(), vec!["r1".to_owned()])),
    );
}

#[test]
fn a_message_already_in_archive_has_nowhere_to_go() {
    let conversation = [filed("r1", &["arc"]), filed("r2", &["in"])];
    assert_eq!(
        archive(&conversation, &account()),
        Ok(("arc".to_owned(), vec!["r2".to_owned()])),
    );
}

#[test]
fn nothing_moves_when_every_message_stays_put() {
    let conversation = [
        filed("r1", &["arc"]),
        filed("s1", &["sent"]),
        draft("d1", &["drafts"]),
    ];
    assert_eq!(
        archive(&conversation, &account()),
        Err(NoMove::NothingQualifies)
    );
    assert_eq!(archive(&[], &account()), Err(NoMove::NothingQualifies));
}

#[test]
fn an_account_without_archive_moves_nothing() {
    let mailboxes = [
        roled("in", "Inbox", MailboxRole::Inbox),
        roled("sent", "Sent", MailboxRole::Sent),
    ];
    assert_eq!(
        archive(&[filed("r1", &["in"])], &mailboxes),
        Err(NoMove::NoFolder)
    );
    // Folders not known yet resolve no Archive either.
    assert_eq!(archive(&[filed("r1", &["in"])], &[]), Err(NoMove::NoFolder));
}

#[test]
fn an_archive_found_by_name_only_is_the_target() {
    let mailboxes = [
        roled("in", "Inbox", MailboxRole::Inbox),
        plain("archief", "Archief"),
    ];
    assert_eq!(
        archive(&[filed("r1", &["in"])], &mailboxes),
        Ok(("archief".to_owned(), vec!["r1".to_owned()])),
    );
}

#[test]
fn an_account_with_only_all_mail_archives_there() {
    let mailboxes = [
        roled("in", "INBOX", MailboxRole::Inbox),
        roled("all", "All Mail", MailboxRole::All),
    ];
    // A message the server lists in All Mail already stays where it is.
    let conversation = [filed("r1", &["in", "all"]), filed("r2", &["in"])];
    assert_eq!(
        archive(&conversation, &mailboxes),
        Ok(("all".to_owned(), vec!["r2".to_owned()])),
    );
}

#[test]
fn of_several_archive_candidates_the_first_tagged_wins() {
    let mailboxes = [
        roled("in", "Inbox", MailboxRole::Inbox),
        plain("named", "Archive"),
        roled("first", "Kept", MailboxRole::Archive),
        roled("second", "Kept too", MailboxRole::Archive),
    ];
    // Filed in the second candidate, it is not yet where the move goes.
    let conversation = [filed("r1", &["in"]), filed("r2", &["second"])];
    assert_eq!(
        archive(&conversation, &mailboxes),
        Ok(("first".to_owned(), vec!["r1".to_owned(), "r2".to_owned()])),
    );
}

#[test]
fn delete_follows_the_same_rules_to_trash() {
    let conversation = [
        filed("r1", &["in"]),
        filed("r2", &["bin"]),
        filed("s1", &["sent"]),
    ];
    let moved =
        conversation_move_to_role(&conversation, &places(&account()), MoveRole::Trash).unwrap();
    assert_eq!(moved.target.key().as_str(), "bin");
    assert_eq!(moved.messages, [ProviderKey::new("r1").unwrap()]);
}

#[test]
fn delete_takes_a_message_in_trash_that_another_folder_still_holds() {
    let conversation = [filed("r1", &["bin", "in"]), filed("r2", &["bin"])];
    let places = places(&account());
    let moved = conversation_move_to_role(&conversation, &places, MoveRole::Trash).unwrap();
    assert_eq!(moved.messages, [ProviderKey::new("r1").unwrap()]);
    // An archive leaves the message where it is filed beside Archive, so there it has nowhere to
    // go.
    let archived = [filed("r1", &["arc", "in"])];
    assert_eq!(
        conversation_move_to_role(&archived, &places, MoveRole::Archive),
        Err(NoMove::NothingQualifies)
    );
}

#[test]
fn a_purge_leaves_only_sent_copies_and_drafts() {
    let conversation = [
        filed("r1", &["bin"]),
        filed("s1", &["sent"]),
        draft("d1", &["bin"]),
    ];
    assert_eq!(
        conversation_moves(&conversation, &places(&account()), None),
        [ProviderKey::new("r1").unwrap()],
    );
}

#[test]
fn a_draft_or_a_message_filed_in_sent_stays_put() {
    let kept = [MailboxId::try_from("sent").unwrap()];
    let folders = |keys: &[&str]| -> Vec<MailboxId> {
        keys.iter()
            .map(|key| MailboxId::try_from(*key).unwrap())
            .collect()
    };
    assert!(stays_put(true, &folders(&["in"]), &kept));
    assert!(stays_put(false, &folders(&["in", "sent"]), &kept));
    assert!(!stays_put(false, &folders(&["in"]), &kept));
    assert!(!stays_put(false, &folders(&["sent"]), &[]));
}

#[cfg(feature = "serde")]
#[test]
fn the_move_s_types_read_back_from_json() {
    let message = draft("d1", &["drafts", "in"]);
    let json = serde_json::to_string(&message).unwrap();
    assert_eq!(
        json,
        r#"{"key":"d1","mailboxes":["drafts","in"],"draft":true}"#
    );
    assert_eq!(
        serde_json::from_str::<ConversationMessage>(&json).unwrap(),
        message
    );
    assert_eq!(
        serde_json::to_string(&NoMove::NothingQualifies).unwrap(),
        r#""nothing_qualifies""#
    );
    assert_eq!(
        serde_json::from_str::<MoveRole>(r#""archive""#).unwrap(),
        MoveRole::Archive
    );
    let moved = ConversationMove {
        target: MailboxId::try_from("arc").unwrap(),
        messages: vec![ProviderKey::new("r1").unwrap()],
    };
    let json = serde_json::to_string(&moved).unwrap();
    assert_eq!(json, r#"{"target":"arc","messages":["r1"]}"#);
    assert_eq!(
        serde_json::from_str::<ConversationMove>(&json).unwrap(),
        moved
    );
}
