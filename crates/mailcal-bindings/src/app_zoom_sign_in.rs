//! A Zoom account's sign-in, run by the core from Connect Zoom to the account it connects
//! (`docs/conferencing.md` rule 17, `docs/waiting.md`): a browser sign-in the core holds, so a
//! fresh press of any sign-in supersedes it, and the client's browser driver opens it and hands
//! back its redirect as it does an account's. It is completed on a thread of its own rather than
//! as a change on a page, since it changes no account's page.

use super::{Launch, Way};
use crate::{
    AccountChangeRefusal, MailcalApp, MailcalError, MeetingServiceIntent, NoticeAction,
    ZoomFailure,
    account_page::browser::{Completion, Target},
    zoom::SIGN_IN,
};

impl MailcalApp {
    /// Handles a change to the accounts connected at a meeting service, which returns at once.
    pub(crate) fn dispatch_meeting_service(&self, intent: MeetingServiceIntent) {
        let Some(app) = self.rediscovery.app() else {
            log::warn!("zoom: a change was asked for while the app shuts down");
            return;
        };
        match intent {
            MeetingServiceIntent::ConnectZoom { redirect_uri } => {
                self.account_work.zoom.say(None);
                let sign_in = Launch {
                    account: SIGN_IN.to_owned(),
                    target: Target::Zoom,
                    way: Way::Zoom,
                    adding: Vec::new(),
                    switching: false,
                };
                app.launch(sign_in, redirect_uri);
                self.signal_sign_in();
            }
            MeetingServiceIntent::CancelSignIn { attempt } => {
                if self.account_work.browser.is_zoom(attempt) {
                    self.account_work.browser.end(attempt);
                    self.signal_sign_in();
                }
            }
            MeetingServiceIntent::Disconnect { account } => app.disconnect_zoom(account),
        }
    }

    /// Completes `attempt` with what its browser returned: the account is stored and connected,
    /// or the section says why not.
    pub(super) fn complete_zoom(&self, attempt: u64) {
        let browser = &self.account_work.browser;
        let Some(run) = browser.take(attempt) else {
            return;
        };
        let answer = match run.completion {
            Completion::Zoom {
                pending,
                callback_url,
            } => self.connect_signed_in_zoom(&pending, &callback_url),
            _ => Err(MailcalError::Config("not a Zoom sign-in".to_owned())),
        };
        browser.completed(attempt, None);
        if let Err(error) = answer {
            // The error's text is for this log; the section says it in the person's language.
            log::warn!("zoom: the sign-in did not complete ({error})");
            self.zoom_ended(AccountChangeRefusal::from(&error));
        }
        self.signal_sign_in();
    }

    /// Says on the section why the Zoom sign-in did not complete, and on the notices whose remedy
    /// it was.
    pub(super) fn zoom_ended(&self, refusal: AccountChangeRefusal) {
        self.account_work
            .zoom
            .say(Some(ZoomFailure::SignIn { refusal }));
        self.remedy_failed(NoticeAction::ConnectZoom, None);
    }

    /// Whether the Zoom sign-in out moved since Settings was last signalled for it.
    pub(super) fn zoom_moved(&self) -> bool {
        self.account_work
            .zoom
            .moved(self.account_work.browser.zoom_key())
    }
}
