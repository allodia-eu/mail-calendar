use engine_core::mail::{EmailAddress, Envelope};

use super::*;

fn people(emails: &[&str]) -> Vec<EmailAddress> {
    emails.iter().copied().map(EmailAddress::new).collect()
}

fn original() -> Envelope {
    Envelope {
        from: people(&["ada@test.local"]),
        to: people(&["me@test.local", "bob@test.local"]),
        cc: people(&["Bob@test.local", "cleo@test.local"]),
        ..Envelope::default()
    }
}

#[test]
fn a_reply_goes_to_the_sender_and_a_reply_all_keeps_everyone_where_they_were() {
    let own = EmailAddress::new("ME@test.local");
    let reply = reply_recipients(&original(), Some(&own), false);
    assert_eq!(
        (reply.to.as_str(), reply.cc.as_str()),
        ("ada@test.local", "")
    );
    let all = reply_recipients(&original(), Some(&own), true);
    assert_eq!(all.to, "ada@test.local, bob@test.local");
    assert_eq!(all.cc, "cleo@test.local");
}

#[test]
fn reply_to_replaces_the_sender_and_ones_own_message_still_has_a_recipient() {
    let own = EmailAddress::new("ada@test.local");
    let mut envelope = original();
    assert_eq!(
        reply_recipients(&envelope, Some(&own), false).to,
        "ada@test.local"
    );
    envelope.reply_to = people(&["list@test.local"]);
    assert_eq!(
        reply_recipients(&envelope, Some(&own), false).to,
        "list@test.local"
    );
}

#[test]
fn reply_all_is_the_default_only_where_it_reaches_someone_else() {
    let own = EmailAddress::new("me@test.local");
    assert_eq!(
        default_reply(&original(), Some(&own)),
        DefaultReply::ReplyAll
    );
    let mut alone = original();
    alone.to = people(&["me@test.local"]);
    alone.cc.clear();
    assert_eq!(default_reply(&alone, Some(&own)), DefaultReply::Reply);
}

#[test]
fn a_recipient_field_round_trips_its_addresses() {
    let field = join_emails(&people(&["ada@test.local", "bob@test.local"]));
    assert_eq!(field, "ada@test.local, bob@test.local");
    assert_eq!(
        parse_addresses(&format!(" {field}, ,")),
        people(&["ada@test.local", "bob@test.local"])
    );
}

#[test]
fn reply_and_forward_subjects_prefix_without_doubling() {
    assert_eq!(
        reply_subject(Some("Quarterly report")),
        "Re: Quarterly report"
    );
    assert_eq!(
        forward_subject(Some("Quarterly report")),
        "Fwd: Quarterly report"
    );
    // Already-prefixed subjects (any case) are not doubled.
    assert_eq!(reply_subject(Some("Re: Lunch")), "Re: Lunch");
    assert_eq!(reply_subject(Some("re: Lunch")), "re: Lunch");
    assert_eq!(forward_subject(Some("FWD: Deck")), "FWD: Deck");
    // A missing/blank subject yields the bare prefix.
    assert_eq!(reply_subject(None), "Re:");
    assert_eq!(reply_subject(Some("   ")), "Re:");
}
