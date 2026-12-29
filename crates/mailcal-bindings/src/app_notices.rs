//! The notices on [`MailcalApp`]: the snapshot a host pulls after `Surface::Notices`, and what
//! dismissing one or reporting a failed remedy does (`docs/notices.md`).

use std::sync::Arc;

use crate::{
    Intent, MailcalApp, NoticeAction, NoticeIntent, NoticeKind, NoticeScreens, NoticesSnapshot,
    WaitingUpdate,
    notices::{Dismissal, NoticeFacts, raise},
};

#[uniffi::export]
impl MailcalApp {
    /// Every notice in force, ranked (pulled after a `Surface::Notices` signal).
    pub fn notices(&self) -> NoticesSnapshot {
        let connectivity = self.connectivity();
        let skipped_at_launch = self
            .account_connect_errors
            .lock()
            .expect("account-errors mutex poisoned")
            .len();
        let provider = |account: &str| self.registry.provider(account);
        let addresses = self.runtime.block_on(|| self.app.account_addresses());
        // An account gone between the two reads is named by its id rather than not at all.
        let address = |account: &str| {
            addresses
                .get(account)
                .cloned()
                .unwrap_or_else(|| account.to_owned())
        };
        let edits_servers = |account: &str| self.registry.server_form(account).is_some();
        let questions = self.questions();
        let replies_sending = self.app.automatic_replies_sending();
        let signing_in = self.account_work.browser.working_account();
        let zoom_sign_ins_ended = self.account_work.zoom.ended();
        let zoom_signing_in = self
            .account_work
            .browser
            .zoom()
            .is_some_and(|out| out.working);
        let sign_ins_not_saved = self.unsaved_sign_ins(&connectivity, &addresses);
        let update = self
            .waiting_update
            .lock()
            .expect("waiting-update mutex poisoned")
            .clone();
        let facts = NoticeFacts {
            connectivity: &connectivity,
            skipped_at_launch,
            folder_notice: self.app.folder_notice(),
            provider: &provider,
            address: &address,
            edits_servers: &edits_servers,
            questions: &questions,
            replies_sending: &replies_sending,
            signing_in: signing_in.as_deref(),
            zoom_sign_ins_ended: &zoom_sign_ins_ended,
            zoom_signing_in,
            update: update.as_ref(),
            settings_not_saved: self.app.preferences_not_saved(),
            sign_ins_not_saved: &sign_ins_not_saved,
        };
        let raised = raise(&facts);
        // A pause ending, or a lookup replacing the question, reaches every client as this
        // signal, so this is where a failed allow it made stale is let go.
        self.account_work
            .keep_server_change_failures(|account, failed| {
                engine_api::AccountId::try_from(account)
                    .ok()
                    .and_then(|id| self.app.server_change(&id))
                    .is_some_and(|waiting| crate::ServerChange::from(&waiting) == *failed)
            });
        self.notice_book
            .lock()
            .expect("notice-book mutex poisoned")
            .snapshot(raised)
    }
}

impl MailcalApp {
    /// The questions the core is holding, for the notices that ask them.
    fn questions(&self) -> crate::notices::Questions {
        use crate::notices::{Questions, ReplyQuestion, UnfiledQuestion};
        Questions {
            unfiled: self.app.unfiled_copy().map(|unfiled| UnfiledQuestion {
                account: unfiled.account.as_str().to_owned(),
                subject: unfiled.subject,
                retrying: unfiled.retrying,
            }),
            reply: self.app.reply_prompt().map(|prompt| ReplyQuestion {
                account: prompt.account.as_str().to_owned(),
                summary: prompt.summary,
                organizer: prompt.organizer,
                response: prompt.response.into(),
            }),
            time_zone: self
                .app
                .timezone_settings()
                .pending_device
                .map(|zone| zone.as_str().to_owned()),
        }
    }

    /// Handles an `Intent::Notices`, on the host's thread like the other intents the binding layer
    /// answers itself.
    pub(crate) fn dispatch_notice(&self, intent: NoticeIntent) {
        // Read first, so the book judges the id against what is in force now.
        let shown = self.notices();
        let mut book = self.notice_book.lock().expect("notice-book mutex poisoned");
        match intent {
            NoticeIntent::Dismiss { id } => match book.dismiss(&id) {
                Some(Dismissal::Remembered) => {
                    drop(book);
                    self.app.signal_notices();
                }
                // The pane holds it, and clearing it there signals the notices. Only while it is
                // still this refusal: a later one may have replaced it since.
                Some(Dismissal::FolderNotice(shown)) => {
                    drop(book);
                    let app = Arc::clone(&self.app);
                    self.runtime.spawn(async move {
                        app.dismiss_folder_notice_if(|held| *held == shown).await;
                    });
                }
                // The core remembers it, persisted, and signals the notices.
                Some(Dismissal::AutomaticReply {
                    account,
                    fingerprint,
                }) => {
                    drop(book);
                    self.app.dismiss_automatic_reply(&account, &fingerprint);
                }
                None => {}
            },
            NoticeIntent::ReportUpdate { waiting } => {
                drop(book);
                self.report_update(waiting);
            }
            NoticeIntent::RemedyFailed { id } => {
                if book.note_remedy_failed(&id) {
                    drop(book);
                    self.app.signal_notices();
                }
            }
            NoticeIntent::Retry { id } => {
                let Some(notice) = shown.notices.iter().find(|notice| notice.id == id) else {
                    return;
                };
                match notice.kind {
                    // These store what could not be saved, and settle their own notice: a dial
                    // that ends meanwhile says nothing about them.
                    NoticeKind::SettingsNotSaved => {
                        drop(book);
                        self.retry_preferences_save();
                    }
                    NoticeKind::SignInNotSaved { .. }
                    | NoticeKind::AccountChangesNotSaved { .. }
                    | NoticeKind::ZoomSignInNotSaved { .. }
                    | NoticeKind::AllodiaSignInNotSaved { .. } => {
                        drop(book);
                        self.retry_sign_in_save(id);
                    }
                    // The refresh of the notice's screen is what dials the account again; the dial
                    // settles the retry when it ends (`settle_notice_retries`).
                    _ => {
                        if !book.note_retry(&id) {
                            return;
                        }
                        drop(book);
                        self.dispatch(match notice.screens {
                            NoticeScreens::Calendar => Intent::RefreshCalendar,
                            NoticeScreens::Contacts => Intent::RefreshContacts,
                            NoticeScreens::Mail | NoticeScreens::Everywhere => Intent::RefreshMail,
                        });
                    }
                }
            }
        }
    }

    fn report_update(&self, waiting: Option<WaitingUpdate>) {
        let mut held = self
            .waiting_update
            .lock()
            .expect("waiting-update mutex poisoned");
        if *held == waiting {
            return;
        }
        *held = waiting;
        drop(held);
        self.app.signal_notices();
    }

    /// A re-dial has ended: every retried notice still in force did not get through, and says so.
    pub(crate) fn settle_notice_retries(&self) {
        let _ = self.notices();
        let marked = self
            .notice_book
            .lock()
            .expect("notice-book mutex poisoned")
            .settle_retries();
        if !marked.is_empty() {
            log::info!("notices: {} retry(ies) did not get through", marked.len());
            self.app.signal_notices();
        }
    }

    /// The Retry of the notice `id`, which dials nothing, has ended: if it still stands, that did
    /// not work, and it says so.
    pub(crate) fn settle_retry_of(&self, id: &str) {
        let _ = self.notices();
        let marked = self
            .notice_book
            .lock()
            .expect("notice-book mutex poisoned")
            .note_remedy_failed(id);
        if marked {
            self.app.signal_notices();
        }
    }

    /// Marks the remedy of every notice whose `action` is the sign-in that did not complete, for
    /// `account` or the Allodia account's (`None`), as failed.
    pub(crate) fn remedy_failed(&self, action: NoticeAction, account: Option<&str>) {
        let shown = self.notices();
        let mut book = self.notice_book.lock().expect("notice-book mutex poisoned");
        let mut marked = false;
        for notice in shown.notices.iter().filter(|notice| {
            notice.action == Some(action)
                && (account.is_none() || notice.account.as_deref() == account)
        }) {
            marked |= book.note_remedy_failed(&notice.id);
        }
        drop(book);
        if marked {
            self.app.signal_notices();
        }
    }
}

#[cfg(test)]
#[path = "app_notices_tests.rs"]
mod tests;
