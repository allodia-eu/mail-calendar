//! The notices about what this device has not stored: the settings, and an account a person
//! declined to have stored as it is now. Each Retry stores it, rather than dialling an account.

use super::{NoticeFacts, NoticeId, Raised};
use crate::{NoticeAction, NoticeKind, NoticeScreens, NoticeSeverity};

/// The id of the notice a failed save of the settings raises: its Try again writes them.
pub(crate) const SETTINGS_NOT_SAVED: &str = "settings_not_saved";

const SIGN_IN_NOT_SAVED: &str = "sign_in_not_saved";

/// An account a person declined to have stored as it is now: a mail account, a Zoom account or the
/// Allodia account.
pub(crate) struct UnsavedSignIn {
    /// What it is stored under.
    pub(crate) account: String,
    /// What is not saved of it, named by its address.
    pub(crate) kind: NoticeKind,
    /// Whether it is one of the accounts a person has listed, whose row and page carry it.
    pub(crate) listed: bool,
    /// Whether the store is being offered it now, which may be asking the person.
    pub(crate) offering: bool,
}

impl UnsavedSignIn {
    /// Whether the one of `account` raises the notice with the id `notice`.
    pub(crate) fn raises(account: &str, notice: &str) -> bool {
        Self::notice_id(account).0 == notice
    }

    fn notice_id(account: &str) -> NoticeId {
        NoticeId::new(SIGN_IN_NOT_SAVED, Some(account))
    }
}

/// Degraded, both: everything works, and none of it survives the app closing.
pub(super) fn raise(facts: &NoticeFacts<'_>, raised: &mut Vec<Raised>) {
    let unsaved = |slug, account, kind| {
        Raised::new(
            facts.address,
            slug,
            account,
            kind,
            NoticeSeverity::Degraded,
            NoticeScreens::Everywhere,
            Some(NoticeAction::Retry),
        )
    };
    if facts.settings_not_saved {
        let kind = NoticeKind::SettingsNotSaved;
        raised.push(unsaved(SETTINGS_NOT_SAVED, None, kind));
    }
    for sign_in in facts.sign_ins_not_saved {
        let account = sign_in.listed.then_some(sign_in.account.as_str());
        let kind = sign_in.kind.clone();
        let mut notice = unsaved(SIGN_IN_NOT_SAVED, account, kind).running(sign_in.offering);
        notice.id = UnsavedSignIn::notice_id(&sign_in.account);
        raised.push(notice);
    }
}
