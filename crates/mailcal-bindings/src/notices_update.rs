//! The notice for a newer version of the app (`docs/updates.md`). The host reports how far it has
//! come; what is said and offered about it is decided here.

use super::{Dismissal, NoticeFacts, NoticeId, Raised};
use crate::{NoticeAction, NoticeKind, NoticeScreens, NoticeSeverity, WaitingUpdate};

/// Nothing is broken, so it ranks below whatever is, and it can be closed: the update installs
/// whether or not anyone read this.
pub(super) fn raise(facts: &NoticeFacts<'_>, raised: &mut Vec<Raised>) {
    let Some(update) = facts.update else {
        return;
    };
    // The id holds the version and how far it has come, so that closing "available" does not hide
    // "ready", and never whether a restart is possible, which changes with each message begun.
    let (action, scope) = match update {
        WaitingUpdate::Available { version } => (
            Some(NoticeAction::ViewUpdate),
            format!("available:{version}"),
        ),
        WaitingUpdate::InstallsOnQuit {
            version,
            can_restart,
        } => (
            can_restart.then_some(NoticeAction::RestartToUpdate),
            format!("on_quit:{version}"),
        ),
        WaitingUpdate::InstallsOnNextStart => (None, "on_next_start".to_owned()),
        WaitingUpdate::Installed => (None, "installed".to_owned()),
    };
    let mut notice = Raised::new(
        facts.address,
        "update_waiting",
        None,
        NoticeKind::UpdateWaiting {
            update: update.clone(),
        },
        NoticeSeverity::Informational,
        NoticeScreens::Everywhere,
        action,
    )
    .dismissed_by(Dismissal::Remembered);
    notice.id = NoticeId::new("update_waiting", Some(&scope));
    raised.push(notice);
}

#[cfg(test)]
#[path = "notices_update_tests.rs"]
mod tests;
