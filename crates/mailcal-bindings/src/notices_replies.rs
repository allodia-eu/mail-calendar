//! The notice that an account's automatic reply is being sent (`docs/automatic-replies.md`,
//! `docs/notices.md` rule 9): one per account, while the core says it sends, with Turn off. It
//! can be closed although the state holds, because the reply is the person's own choice, not a
//! fault; its id names the reply, so a reply that changes is a new notice, announced as one.

use super::{Dismissal, NoticeFacts, NoticeId, Raised};
use crate::{NoticeAction, NoticeKind, NoticeScreens, NoticeSeverity};

pub(super) fn raise(facts: &NoticeFacts<'_>, raised: &mut Vec<Raised>) {
    for sending in facts.replies_sending {
        let account = sending.account_id.as_str();
        let mut notice = Raised::new(
            facts.address,
            "automatic_replies_on",
            Some(account),
            NoticeKind::AutomaticRepliesOn,
            NoticeSeverity::Informational,
            NoticeScreens::Mail,
            Some(NoticeAction::TurnOffAutomaticReplies),
        )
        .running(sending.turning_off)
        .failed(sending.turn_off_failed)
        .dismissed_by(Dismissal::AutomaticReply {
            account: account.to_owned(),
            fingerprint: sending.fingerprint.clone(),
        });
        let scope = format!("{account}:{}", sending.fingerprint);
        notice.id = NoticeId::new("automatic_replies_on", Some(&scope));
        raised.push(notice);
    }
}

#[cfg(test)]
#[path = "notices_replies_tests.rs"]
mod tests;
