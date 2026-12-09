use std::collections::BTreeSet;

use mailcal_oauth::{
    GOOGLE_SCOPES, MICROSOFT_GRAPH_SCOPES,
    scopes::{GOOGLE, MICROSOFT},
};

use super::{requested_scopes, withheld};
use crate::{Capabilities, Capability};

fn set(capabilities: &[Capability]) -> Capabilities {
    capabilities.iter().copied().collect()
}

fn as_set(scopes: &[String]) -> BTreeSet<&str> {
    scopes.iter().map(String::as_str).collect()
}

#[test]
fn an_account_used_for_everything_asks_for_what_every_account_asked_for_before() {
    let all = set(&Capability::ALL);
    assert_eq!(
        as_set(&requested_scopes(&MICROSOFT, &all)),
        MICROSOFT_GRAPH_SCOPES.iter().copied().collect()
    );
    assert_eq!(
        as_set(&requested_scopes(&GOOGLE, &all)),
        GOOGLE_SCOPES.iter().copied().collect()
    );
}

#[test]
fn a_calendar_alone_asks_for_no_mail_and_no_contacts() {
    let scopes = requested_scopes(&MICROSOFT, &set(&[Capability::Calendar]));
    assert_eq!(
        as_set(&scopes),
        BTreeSet::from([
            "offline_access",
            "https://graph.microsoft.com/User.Read",
            "https://graph.microsoft.com/Calendars.ReadWrite",
        ])
    );
}

#[test]
fn every_google_sign_in_asks_for_the_address_whatever_it_is_used_for() {
    let scopes = requested_scopes(&GOOGLE, &set(&[Capability::Calendar]));
    assert_eq!(
        as_set(&scopes),
        BTreeSet::from([
            "https://www.googleapis.com/auth/calendar",
            "https://www.googleapis.com/auth/userinfo.email",
        ])
    );
    // A mail account asks too, so that a consent screen with Gmail unticked still names it.
    let with_mail = requested_scopes(&GOOGLE, &set(&[Capability::Mail]));
    assert!(
        with_mail
            .iter()
            .any(|scope| scope.ends_with("auth/userinfo.email"))
    );
}

#[test]
fn colleagues_are_asked_for_only_beside_contacts() {
    let alone = requested_scopes(
        &MICROSOFT,
        &set(&[Capability::Mail, Capability::Colleagues]),
    );
    assert!(
        !alone
            .iter()
            .any(|scope| scope.ends_with("User.ReadBasic.All"))
    );
    let beside = requested_scopes(
        &MICROSOFT,
        &set(&[Capability::Contacts, Capability::Colleagues]),
    );
    assert!(
        beside
            .iter()
            .any(|scope| scope.ends_with("User.ReadBasic.All"))
    );
}

#[test]
fn a_grant_nobody_recorded_withholds_nothing() {
    assert!(withheld(&GOOGLE, &set(&Capability::ALL), None).is_empty());
}

#[test]
fn a_chosen_use_whose_scope_was_refused_is_withheld() {
    // A person who unticked the calendar on Google's consent screen.
    let granted = vec![
        "https://mail.google.com/".to_owned(),
        "https://www.googleapis.com/auth/contacts".to_owned(),
    ];
    let chosen = set(&[Capability::Mail, Capability::Calendar, Capability::Contacts]);
    assert_eq!(
        withheld(&GOOGLE, &chosen, Some(&granted)),
        set(&[Capability::Calendar])
    );
}

#[test]
fn a_missing_scope_that_serves_one_feature_withholds_nothing() {
    // A grant from before `Mail.Send` was asked for still reads mail; sending is refused when it
    // is reached, which is where the reconnect-to-send prompt is raised.
    let granted = vec![
        "Mail.ReadWrite".to_owned(),
        "Calendars.ReadWrite".to_owned(),
    ];
    let chosen = set(&[Capability::Mail, Capability::Calendar]);
    assert!(withheld(&MICROSOFT, &chosen, Some(&granted)).is_empty());
}

#[test]
fn a_use_nobody_chose_is_never_withheld() {
    let granted = vec!["https://mail.google.com/".to_owned()];
    assert!(withheld(&GOOGLE, &set(&[Capability::Mail]), Some(&granted)).is_empty());
}

#[test]
fn shared_mailboxes_ask_for_the_shared_mail_scopes_beside_mail_and_only_at_microsoft() {
    let shared = "https://graph.microsoft.com/Mail.ReadWrite.Shared";
    let send = "https://graph.microsoft.com/Mail.Send.Shared";
    let with_mail = requested_scopes(
        &MICROSOFT,
        &set(&[Capability::Mail, Capability::SharedMailboxes]),
    );
    assert!(as_set(&with_mail).contains(shared) && as_set(&with_mail).contains(send));
    let mail_alone = requested_scopes(&MICROSOFT, &set(&[Capability::Mail]));
    assert!(!as_set(&mail_alone).contains(shared));
    let without_mail = requested_scopes(
        &MICROSOFT,
        &set(&[Capability::Calendar, Capability::SharedMailboxes]),
    );
    assert!(
        !as_set(&without_mail).contains(shared),
        "the shared mail scopes wait for mail"
    );
    assert_eq!(
        requested_scopes(
            &GOOGLE,
            &set(&[Capability::Mail, Capability::SharedMailboxes])
        ),
        requested_scopes(&GOOGLE, &set(&[Capability::Mail]))
    );
}

#[test]
fn a_grant_without_the_shared_mail_scope_withholds_shared_mailboxes_alone() {
    let chosen = set(&[Capability::Mail, Capability::SharedMailboxes]);
    let granted: Vec<String> = ["Mail.ReadWrite", "Mail.Send", "User.Read"]
        .map(str::to_owned)
        .to_vec();
    assert_eq!(
        withheld(&MICROSOFT, &chosen, Some(&granted)),
        set(&[Capability::SharedMailboxes])
    );
}

#[test]
fn video_meetings_ask_for_their_scope_only_when_chosen() {
    const ONLINE_MEETINGS: &str = "https://graph.microsoft.com/OnlineMeetings.ReadWrite";
    const MEET_SPACES: &str = "https://www.googleapis.com/auth/meetings.space.created";
    let legacy: Capabilities = Capability::LEGACY.into_iter().collect();
    assert!(!requested_scopes(&MICROSOFT, &legacy).contains(&ONLINE_MEETINGS.to_owned()));
    let with = set(&[Capability::Calendar, Capability::Meetings]);
    assert!(requested_scopes(&MICROSOFT, &with).contains(&ONLINE_MEETINGS.to_owned()));
    assert!(!requested_scopes(&GOOGLE, &legacy).contains(&MEET_SPACES.to_owned()));
    assert!(requested_scopes(&GOOGLE, &with).contains(&MEET_SPACES.to_owned()));
    let calendar = vec!["https://www.googleapis.com/auth/calendar".to_owned()];
    assert_eq!(
        withheld(&GOOGLE, &with, Some(&calendar)),
        set(&[Capability::Meetings])
    );
    let granted = vec!["https://graph.microsoft.com/Calendars.ReadWrite".to_owned()];
    assert_eq!(
        withheld(&MICROSOFT, &with, Some(&granted)),
        set(&[Capability::Meetings])
    );
}

#[test]
fn shared_stores_ask_for_the_shared_calendar_scope_beside_calendar_and_only_at_microsoft() {
    let shared = "https://graph.microsoft.com/Calendars.ReadWrite.Shared";
    let with_calendar = requested_scopes(
        &MICROSOFT,
        &set(&[Capability::Calendar, Capability::SharedMailboxes]),
    );
    assert!(as_set(&with_calendar).contains(shared));
    // Beside calendar alone, no shared mail is asked for.
    assert!(!as_set(&with_calendar).contains("https://graph.microsoft.com/Mail.ReadWrite.Shared"));
    let without_calendar = requested_scopes(
        &MICROSOFT,
        &set(&[Capability::Mail, Capability::SharedMailboxes]),
    );
    assert!(!as_set(&without_calendar).contains(shared));
    assert_eq!(
        requested_scopes(
            &GOOGLE,
            &set(&[Capability::Calendar, Capability::SharedMailboxes])
        ),
        requested_scopes(&GOOGLE, &set(&[Capability::Calendar]))
    );
}

#[test]
fn a_grant_holding_either_shared_scope_keeps_shared_stores() {
    let chosen = set(&[
        Capability::Mail,
        Capability::Calendar,
        Capability::SharedMailboxes,
    ]);
    // A grant from before shared calendars: its shared mailboxes stay.
    let before: Vec<String> = [
        "Mail.ReadWrite",
        "Calendars.ReadWrite",
        "Mail.ReadWrite.Shared",
    ]
    .map(str::to_owned)
    .to_vec();
    assert!(withheld(&MICROSOFT, &chosen, Some(&before)).is_empty());
    let calendars: Vec<String> = [
        "Mail.ReadWrite",
        "Calendars.ReadWrite",
        "Calendars.ReadWrite.Shared",
    ]
    .map(str::to_owned)
    .to_vec();
    assert!(withheld(&MICROSOFT, &chosen, Some(&calendars)).is_empty());
    let neither: Vec<String> = ["Mail.ReadWrite", "Calendars.ReadWrite"]
        .map(str::to_owned)
        .to_vec();
    assert_eq!(
        withheld(&MICROSOFT, &chosen, Some(&neither)),
        set(&[Capability::SharedMailboxes])
    );
}

#[test]
fn shared_stores_ask_for_the_shared_contacts_scope_beside_contacts_and_only_at_microsoft() {
    let shared = "https://graph.microsoft.com/Contacts.ReadWrite.Shared";
    let with_contacts = requested_scopes(
        &MICROSOFT,
        &set(&[
            Capability::Mail,
            Capability::Contacts,
            Capability::SharedMailboxes,
        ]),
    );
    assert!(as_set(&with_contacts).contains(shared));
    let without_contacts = requested_scopes(
        &MICROSOFT,
        &set(&[Capability::Mail, Capability::SharedMailboxes]),
    );
    assert!(!as_set(&without_contacts).contains(shared));
    // Contacts on but the shared use off: the account's own contacts alone.
    let not_chosen = requested_scopes(&MICROSOFT, &set(&[Capability::Mail, Capability::Contacts]));
    assert!(!as_set(&not_chosen).contains(shared));
    assert_eq!(
        requested_scopes(
            &GOOGLE,
            &set(&[Capability::Contacts, Capability::SharedMailboxes])
        ),
        requested_scopes(&GOOGLE, &set(&[Capability::Contacts]))
    );
}

#[test]
fn a_grant_from_before_shared_contacts_keeps_its_shared_stores() {
    let chosen = set(&[
        Capability::Mail,
        Capability::Contacts,
        Capability::SharedMailboxes,
    ]);
    let before: Vec<String> = [
        "Mail.ReadWrite",
        "Contacts.ReadWrite",
        "Mail.ReadWrite.Shared",
    ]
    .map(str::to_owned)
    .to_vec();
    assert!(withheld(&MICROSOFT, &chosen, Some(&before)).is_empty());
}
