//! Which notices are in force, in what order, and what the person has done about them
//! (`docs/notices.md`).
//!
//! [`raise`] maps the facts the core already holds onto notices, one per account and fact.
//! [`NoticeBook`] is the only state: when each notice was first raised, which were dismissed, and
//! which remedies were reported as failed. It forgets a notice the moment its fact goes, so one
//! raised again later is a new notice, newer, not dismissed and not failed.

use std::collections::{HashMap, HashSet};

pub(crate) use questions::{Questions, ReplyQuestion, UnfiledQuestion};

use crate::{
    AccountProvider, ConnectivitySnapshot, FolderNotice, Notice, NoticeAction, NoticeKind,
    NoticeScreens, NoticeSeverity, NoticeText, NoticesSnapshot, notice_words,
};

#[path = "notices_questions.rs"]
mod questions;

#[path = "notice_remedies.rs"]
mod remedies;
use remedies::{insecure_remedy, outage_remedy, sign_in_remedy};

#[path = "notices_order.rs"]
mod order;
use order::{sorted, sorted_insecure, sorted_outages};

#[path = "notices_replies.rs"]
mod replies;

/// The id of the notice a failed save of the settings raises: its Try again writes them.
pub(crate) const SETTINGS_NOT_SAVED: &str = "settings_not_saved";

/// What the notices are built from: everything is read, nothing is kept.
pub(crate) struct NoticeFacts<'a> {
    /// The connectivity snapshot as a host reads it, outages and the Allodia refusal included.
    pub(crate) connectivity: &'a ConnectivitySnapshot,
    /// How many stored accounts could not be read at launch.
    pub(crate) skipped_at_launch: usize,
    /// The folder change the server refused, if one stands.
    pub(crate) folder_notice: Option<FolderNotice>,
    /// Which sign-in an account was connected with, for the remedy a dead sign-in needs.
    pub(crate) provider: &'a dyn Fn(&str) -> Option<AccountProvider>,
    /// The address a person knows an account by.
    pub(crate) address: &'a dyn Fn(&str) -> String,
    /// Whether an account's servers are changed on its page (`AccountPage::servers`), where a
    /// server reached only over plaintext is given a secure address.
    pub(crate) edits_servers: &'a dyn Fn(&str) -> bool,
    /// The questions the core is holding (rule 8).
    pub(crate) questions: &'a Questions,
    /// The accounts whose automatic reply is being sent now, less those dismissed.
    pub(crate) replies_sending: &'a [mailcal_viewmodel::automatic_replies::ReplySending],
    /// A change to the settings could not be saved.
    pub(crate) settings_not_saved: bool,
    /// The account whose browser sign-in is out, the Allodia account's being `ACCOUNT_ID`: a
    /// notice it answers is drawn running.
    pub(crate) signing_in: Option<&'a str>,
}

/// A notice's identity: its kind and the account it is about. Never parsed; only compared.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct NoticeId(String);

impl NoticeId {
    fn new(kind: &str, account: Option<&str>) -> Self {
        Self(match account {
            Some(account) => format!("{kind}:{account}"),
            None => kind.to_owned(),
        })
    }
}

/// How a dismissible notice is closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Dismissal {
    /// The book remembers it, for as long as its fact holds.
    Remembered,
    /// The folder pane holds this refusal, and dismissing clears it there, only while it is
    /// still the one the pane holds.
    FolderNotice(FolderNotice),
    /// The core remembers which of the account's replies it was, so it stays closed across
    /// launches until the reply changes.
    AutomaticReply {
        account: String,
        fingerprint: String,
    },
}

/// A notice as the facts raise it, before the book ranks it.
pub(crate) struct Raised {
    id: NoticeId,
    kind: NoticeKind,
    title: NoticeText,
    detail: Option<NoticeText>,
    severity: NoticeSeverity,
    screens: NoticeScreens,
    account: Option<String>,
    action: Option<NoticeAction>,
    second_action: Option<NoticeAction>,
    running: bool,
    dismissal: Option<Dismissal>,
    /// The core knows its remedy did not take, as it knows of a Turn off.
    failed: bool,
}

impl Raised {
    fn new(
        address: &dyn Fn(&str) -> String,
        slug: &str,
        account: Option<&str>,
        kind: NoticeKind,
        severity: NoticeSeverity,
        screens: NoticeScreens,
        action: Option<NoticeAction>,
    ) -> Self {
        let title = notice_words::title(&kind, &account.map_or_default(address));
        Self {
            id: NoticeId::new(slug, account),
            detail: notice_words::detail(&kind),
            kind,
            title,
            severity,
            screens,
            account: account.map(str::to_owned),
            action,
            second_action: None,
            running: false,
            dismissal: None,
            failed: false,
        }
    }

    /// A question's other answer (rule 8).
    fn or(mut self, second: NoticeAction) -> Self {
        self.second_action = Some(second);
        self
    }

    /// Whether an answer is being carried out.
    /// Whether the core knows its remedy did not take (rule 10).
    fn failed(mut self, failed: bool) -> Self {
        self.failed = failed;
        self
    }

    fn running(mut self, running: bool) -> Self {
        self.running = running;
        self
    }

    fn dismissed_by(mut self, dismissal: Dismissal) -> Self {
        self.dismissal = Some(dismissal);
        self
    }
}

/// Every notice the facts raise, unranked.
pub(crate) fn raise(facts: &NoticeFacts<'_>) -> Vec<Raised> {
    use NoticeScreens::{Calendar, Contacts, Everywhere, Mail};
    use NoticeSeverity::{Blocked, Degraded, Informational};

    let connectivity = facts.connectivity;
    let mut raised = Vec::new();
    if connectivity.offline {
        raised.push(Raised::new(
            facts.address,
            "offline",
            None,
            NoticeKind::Offline,
            Informational,
            Everywhere,
            None,
        ));
    }
    if let Some(address) = &connectivity.allodia_sign_in_ended {
        raised.push(Raised::new(
            facts.address,
            "allodia_sign_in_ended",
            None,
            NoticeKind::AllodiaSignInEnded {
                address: address.clone(),
            },
            // Mail, calendar and contacts all work without the account, until signing in again
            // is what keeps a capability someone paid for.
            if connectivity.allodia_lapses_soon {
                Blocked
            } else {
                Degraded
            },
            Everywhere,
            Some(NoticeAction::SignInToAllodia),
        ));
    }
    if facts.settings_not_saved {
        raised.push(Raised::new(
            facts.address,
            SETTINGS_NOT_SAVED,
            None,
            NoticeKind::SettingsNotSaved,
            // Every setting still applies; none of them survives the app closing.
            Degraded,
            Everywhere,
            Some(NoticeAction::Retry),
        ));
    }
    if facts.skipped_at_launch > 0 {
        let count = u32::try_from(facts.skipped_at_launch).unwrap_or(u32::MAX);
        raised.push(
            Raised::new(
                facts.address,
                "accounts_skipped",
                None,
                NoticeKind::AccountsSkipped { count },
                Degraded,
                Mail,
                None,
            )
            .dismissed_by(Dismissal::Remembered),
        );
    }
    for account in sorted(&connectivity.signin_expired_accounts) {
        let provider = (facts.provider)(account);
        let mut expired = Raised::new(
            facts.address,
            "signin_expired",
            Some(account),
            NoticeKind::SignInExpired,
            Blocked,
            Everywhere,
            Some(sign_in_remedy(provider.as_ref())),
        );
        expired.detail =
            notice_words::sign_in_detail(provider.as_ref(), (facts.edits_servers)(account));
        raised.push(expired);
    }
    // No sign-in clears a server reached only over plaintext: a secure address does, or the
    // server's operator, after which a retry connects.
    for (account, cause) in sorted_insecure(&connectivity.insecure_server_accounts) {
        let address_editable = (facts.edits_servers)(account);
        let kind = NoticeKind::InsecureServer {
            cause: cause.into(),
            address_editable,
        };
        let action = Some(insecure_remedy(cause.into()));
        let raise = Raised::new(
            facts.address,
            "insecure_server",
            Some(account),
            kind,
            Blocked,
            Everywhere,
            action,
        );
        raised.push(raise);
    }
    let reauth = Some(NoticeAction::SignInAgain);
    for account in sorted(&connectivity.mail_reauth_accounts) {
        let kind = NoticeKind::MailReauth;
        raised.push(Raised::new(
            facts.address,
            "mail_reauth",
            Some(account),
            kind,
            Blocked,
            Mail,
            reauth,
        ));
    }
    for account in sorted(&connectivity.calendar_reauth_accounts) {
        let kind = NoticeKind::CalendarReauth;
        let slug = "calendar_reauth";
        raised.push(Raised::new(
            facts.address,
            slug,
            Some(account),
            kind,
            Degraded,
            Calendar,
            reauth,
        ));
    }
    for outage in sorted_outages(&connectivity.calendar_outages) {
        let kind = NoticeKind::CalendarOutage {
            problem: outage.problem,
        };
        let (account, action) = (outage.account_id.as_str(), outage_remedy(outage.problem));
        raised.push(Raised::new(
            facts.address,
            "calendar_outage",
            Some(account),
            kind,
            Degraded,
            Calendar,
            action,
        ));
    }
    for outage in sorted_outages(&connectivity.contacts_outages) {
        let kind = NoticeKind::ContactsOutage {
            problem: outage.problem,
        };
        let (account, action) = (outage.account_id.as_str(), outage_remedy(outage.problem));
        raised.push(Raised::new(
            facts.address,
            "contacts_outage",
            Some(account),
            kind,
            Degraded,
            Contacts,
            action,
        ));
    }
    for account in sorted(&connectivity.unreachable_accounts) {
        let retry = Some(NoticeAction::Retry);
        let kind = NoticeKind::Unreachable;
        raised.push(Raised::new(
            facts.address,
            "unreachable",
            Some(account),
            kind,
            Degraded,
            Mail,
            retry,
        ));
    }
    if let Some(notice) = &facts.folder_notice {
        let kind = NoticeKind::FolderChangeRefused {
            folder: notice.folder.clone(),
            action: notice.action,
            problem: notice.problem,
        };
        let account = Some(notice.account.as_str());
        let mut refused = Raised::new(
            facts.address,
            "folder_change_refused",
            account,
            kind,
            Degraded,
            Mail,
            None,
        )
        .dismissed_by(Dismissal::FolderNotice(notice.clone()));
        // A later refusal on the same account replaces this one in the pane; its own id keeps a
        // dismiss aimed at this one from closing that one.
        let scope = format!("{}:{:?}:{}", notice.account, notice.action, notice.folder);
        refused.id = NoticeId::new("folder_change_refused", Some(&scope));
        raised.push(refused);
    }
    questions::raise(facts, &mut raised);
    replies::raise(facts, &mut raised);
    for notice in &mut raised {
        notice.running = match notice.action {
            Some(NoticeAction::SignInAgain) => {
                notice.account.is_some() && notice.account.as_deref() == facts.signing_in
            }
            Some(NoticeAction::SignInToAllodia) => {
                facts.signing_in == Some(crate::allodia::ACCOUNT_ID)
            }
            _ => notice.running,
        };
    }
    raised
}

/// What the book knows of a notice in force.
struct InForce {
    dismissal: Option<Dismissal>,
    action: Option<NoticeAction>,
    /// An action is being carried out: Close is held with the actions (rule 7).
    running: bool,
}

/// The notices' state across snapshots: age, dismissal and failed remedies.
#[derive(Default)]
pub(crate) struct NoticeBook {
    /// When each notice in force was first raised, as a sequence number: the age rule 3 ranks by.
    first_raised: HashMap<NoticeId, u64>,
    next: u64,
    /// The notices in force at the last snapshot.
    in_force: HashMap<NoticeId, InForce>,
    dismissed: HashSet<NoticeId>,
    /// The remedy each notice was offering when it was reported as failed. A notice whose action
    /// has changed since offers something nobody has tried, so its entry is dropped.
    remedy_failed: HashMap<NoticeId, NoticeAction>,
    /// The notices whose Retry started a dial that has not ended yet.
    retrying: HashSet<NoticeId>,
}

impl NoticeBook {
    /// Ranks what the facts raise, and forgets everything about a notice no longer raised.
    pub(crate) fn snapshot(&mut self, raised: Vec<Raised>) -> NoticesSnapshot {
        let live: HashSet<NoticeId> = raised.iter().map(|notice| notice.id.clone()).collect();
        self.first_raised.retain(|id, _| live.contains(id));
        self.dismissed.retain(|id| live.contains(id));
        self.remedy_failed.retain(|id, _| live.contains(id));
        self.retrying.retain(|id| live.contains(id));
        self.in_force.clear();
        let mut ranked = Vec::with_capacity(raised.len());
        for notice in raised {
            let age = *self
                .first_raised
                .entry(notice.id.clone())
                .or_insert_with(|| {
                    self.next += 1;
                    self.next
                });
            self.in_force.insert(
                notice.id.clone(),
                InForce {
                    dismissal: notice.dismissal.clone(),
                    action: notice.action,
                    running: notice.running,
                },
            );
            if self.remedy_failed.get(&notice.id).copied() != notice.action {
                self.remedy_failed.remove(&notice.id);
            }
            if self.dismissed.contains(&notice.id) {
                continue;
            }
            let remedy_failed = notice.failed || self.remedy_failed.contains_key(&notice.id);
            let key = (notice.severity, notice.account.is_some(), age);
            ranked.push((key, notice, remedy_failed));
        }
        ranked.sort_by_key(|(key, ..)| *key);
        let notices = ranked
            .into_iter()
            .map(|(_, notice, remedy_failed)| Notice {
                id: notice.id.0,
                detail: notice.detail,
                mark: notice_words::mark(&notice.kind),
                kind: notice.kind,
                title: notice.title,
                severity: notice.severity,
                screens: notice.screens,
                account: notice.account,
                action: notice.action,
                action_label: notice.action.map(notice_words::action_label),
                action_on_page: remedies::offered_on_page(notice.action),
                second_action: notice.second_action,
                second_action_label: notice.second_action.map(notice_words::action_label),
                running: notice.running,
                dismissible: notice.dismissal.is_some(),
                remedy_failed,
            })
            .collect();
        NoticesSnapshot { notices }
    }

    /// Closes `id` if it is in force, dismissible, not running and not already closed, answering
    /// how. A notice the book remembers is hidden from the next snapshot on; one whose fact lives
    /// elsewhere is left for the caller to clear there.
    pub(crate) fn dismiss(&mut self, id: &str) -> Option<Dismissal> {
        let id = NoticeId(id.to_owned());
        let in_force = self.in_force.get(&id).filter(|notice| !notice.running)?;
        let dismissal = in_force.dismissal.clone()?;
        if dismissal == Dismissal::Remembered && !self.dismissed.insert(id) {
            return None;
        }
        Some(dismissal)
    }

    /// Records that `id`'s Retry has started a dial, if it is in force and offers Retry, answering
    /// whether it did.
    pub(crate) fn note_retry(&mut self, id: &str) -> bool {
        let id = NoticeId(id.to_owned());
        if self.in_force.get(&id).and_then(|notice| notice.action) != Some(NoticeAction::Retry) {
            return false;
        }
        self.retrying.insert(id);
        true
    }

    /// A dial has ended: every retried notice still in force did not get through, so its remedy
    /// failed. Answers the notices it marked. Call it after a snapshot, so a notice the dial
    /// cleared has already gone.
    pub(crate) fn settle_retries(&mut self) -> Vec<String> {
        let mut marked = Vec::new();
        for id in std::mem::take(&mut self.retrying) {
            if self.in_force.contains_key(&id) {
                self.remedy_failed.insert(id.clone(), NoticeAction::Retry);
                marked.push(id.0);
            }
        }
        marked
    }

    /// Marks `id`'s remedy as failed if it is in force and has one, answering whether it did.
    pub(crate) fn note_remedy_failed(&mut self, id: &str) -> bool {
        let id = NoticeId(id.to_owned());
        let Some(action) = self.in_force.get(&id).and_then(|notice| notice.action) else {
            return false;
        };
        self.remedy_failed.insert(id, action) != Some(action)
    }
}

#[cfg(test)]
#[path = "notices_tests.rs"]
mod tests;
