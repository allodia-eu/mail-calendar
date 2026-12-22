//! The notice for a Zoom account whose stored sign-in Zoom refused (`docs/conferencing.md`
//! rule 17), and which notices are drawn running while their remedy is out.

use super::{NoticeFacts, NoticeId, Raised};
use crate::{NoticeAction, NoticeKind, NoticeScreens, NoticeSeverity};

/// One notice per Zoom account Zoom refused. It is no mail account's, so it names none: no row
/// or page carries it. Mail, calendar and contacts all work without it.
pub(super) fn raise(facts: &NoticeFacts<'_>, raised: &mut Vec<Raised>) {
    for (account, address) in facts.zoom_sign_ins_ended {
        let mut ended = Raised::new(
            facts.address,
            "zoom_sign_in_ended",
            None,
            NoticeKind::ZoomSignInEnded {
                address: address.clone(),
            },
            NoticeSeverity::Degraded,
            NoticeScreens::Everywhere,
            Some(NoticeAction::ConnectZoom),
        );
        ended.id = NoticeId::new("zoom_sign_in_ended", Some(account));
        raised.push(ended);
    }
}

/// Draws a notice running while the sign-in its action starts is out.
pub(super) fn mark_running(facts: &NoticeFacts<'_>, raised: &mut [Raised]) {
    for notice in raised {
        notice.running = match notice.action {
            Some(NoticeAction::SignInAgain) => {
                notice.account.is_some() && notice.account.as_deref() == facts.signing_in
            }
            Some(NoticeAction::SignInToAllodia) => {
                facts.signing_in == Some(crate::allodia::ACCOUNT_ID)
            }
            Some(NoticeAction::ConnectZoom) => facts.zoom_signing_in,
            _ => notice.running,
        };
    }
}
