//! What a send tells whoever asked for it when the message waits, or may have been delivered:
//! an agent, and the answer to an invitation. Neither is a failure, so neither is asked again.

use engine_api::{AccountId, UtcDateTime};

use super::super::{SubmitProvider, app_over};
use crate::{
    SendActionError, SendActionOutcome,
    invitations_imip::{ReplyLetter, ReplySource},
    invitations_rsvp::InvitationResponse,
    reference::MessageRef,
};

/// What each kind of server makes of the first message, as the agent adapter hears it.
fn servers() -> [(SubmitProvider, Result<SendActionOutcome, SendActionError>); 4] {
    [
        (SubmitProvider::new(), Ok(SendActionOutcome::Sent)),
        (
            SubmitProvider::offline_for(1),
            Ok(SendActionOutcome::Queued),
        ),
        (
            SubmitProvider::unanswered_for(1),
            Ok(SendActionOutcome::Unconfirmed),
        ),
        (
            SubmitProvider::failing_with("550 no"),
            Err(SendActionError::Rejected),
        ),
    ]
}

#[tokio::test(start_paused = true)]
async fn an_agents_send_says_whether_it_went_waits_or_was_never_confirmed() {
    for (provider, expected) in servers() {
        let app = app_over(provider);
        let to = ["you@test.local".to_owned()];
        let sent = app
            .act_send_plain(None, &to, &[], &[], "Hi".to_owned(), "Hello".to_owned())
            .await;
        assert_eq!(sent, expected);
    }
}

#[tokio::test(start_paused = true)]
async fn an_answer_that_waits_in_the_outbox_is_not_asked_for_again() {
    for (provider, expected) in servers() {
        let app = app_over(provider);
        let answered = app.send_reply_letter(&letter()).await;
        assert_eq!(answered.is_ok(), expected.is_ok(), "{expected:?}");
    }
}

fn letter() -> ReplyLetter {
    ReplyLetter {
        account: AccountId::try_from("acct-1").unwrap(),
        source: ReplySource::Message(MessageRef::from_parts("acct-1", "m1".to_owned()).unwrap()),
        summary: "Planning".to_owned(),
        uid: "planning@test.local".to_owned(),
        sequence: 0,
        organizer: "mailto:organizer@test.local".to_owned(),
        attendee: "me@test.local".to_owned(),
        attendee_name: None,
        response: InvitationResponse::Accept,
        comment: None,
        starts_at: UtcDateTime::new(2026, 6, 1, 9, 0, 0).unwrap(),
        recurrence_id: None,
        subject: "Accepted: Planning".to_owned(),
        thread: None,
    }
}
