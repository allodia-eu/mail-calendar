//! What a send tells whoever asked for it when the message waits, or may have been delivered:
//! an agent, and the answer to an invitation. Neither is a failure, so neither is asked again.

use engine_api::{AccountId, Confirmation, Draft, EmailAddress, MessageIdHeader, UtcDateTime};

use super::super::{SubmitProvider, app_over};
use crate::{
    SendActionError, SendActionOutcome,
    invitations_imip::{ReplyLetter, ReplySource},
    invitations_rsvp::InvitationResponse,
    mail_ops::SendOutcome,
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

/// A sync that finds the copy in Sent settles the send between the lost answer and the look at the
/// queue. The message was delivered, so nothing may say it was not sent.
#[tokio::test]
async fn a_send_that_has_left_the_queue_is_judged_by_its_failure() {
    crate::tests_log_capture::install();
    for (provider, answer, expected) in [
        (
            SubmitProvider::unanswered_for(1),
            Some(Confirmation::Delivered),
            SendOutcome::Unconfirmed,
        ),
        (SubmitProvider::offline_for(1), None, SendOutcome::Queued),
        (
            SubmitProvider::failing_with("550 no"),
            None,
            SendOutcome::Failed,
        ),
    ] {
        let app = app_over(provider);
        let account = AccountId::try_from("acct-1").unwrap();
        let handle = app.account_handle(&account).await.unwrap();
        let draft = Draft::new(
            MessageIdHeader::new("judged@test.local").unwrap(),
            EmailAddress::new("me@test.local"),
            vec![EmailAddress::new("you@test.local")],
            "Hi",
            "Hello",
        );
        let err = app
            .engine
            .submit_mail(&handle.providers[0], &account, &draft)
            .await
            .expect_err("no server took it");
        let op = app.engine.outbox(&account).await.unwrap()[0].id;
        let refusal = match answer {
            Some(answer) => app.engine.confirm_pending_op(&account, op, answer).await,
            None => app.engine.cancel_pending_op(&account, op).await,
        };
        assert_eq!(refusal.unwrap(), None);

        assert_eq!(app.unsent(&account, &draft, &err).await, expected);
    }
    let lines = crate::tests_log_capture::lines_from(&["mailcal_app::mail_ops::send"]);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("may have accepted") && line.contains("not in the Outbox")),
        "{lines:?}"
    );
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
