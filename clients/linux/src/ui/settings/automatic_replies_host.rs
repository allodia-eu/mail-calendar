//! What Settings → Automatic replies asks of the app around it: the core's page and the intents it
//! sends, the browser sign-in its remedy starts, the clock it says times on, the editor the message
//! is written in, and how it says an outcome. The window's is [`App`]; a test draws the page over
//! one of its own.

use std::sync::Arc;

use mailcal_bindings::{
    AutomaticRepliesIntent, AutomaticRepliesPage, BrowserSignIn, Intent, MailcalApp, TimeFormat,
};

use super::super::per_account;
use crate::ui::{
    AppInput,
    account_settings::AccountsInput,
    composer::EDITOR_HTML,
    composer_host, composer_scheme,
    webview::{DocumentKind, SecureWebView},
};

pub(super) trait Host {
    fn page(&self) -> AutomaticRepliesPage;
    /// The page was shown: every reply is read again.
    fn opened(&self);
    fn send(&self, intent: AutomaticRepliesIntent);
    /// The browser sign-in under way, for whichever account.
    fn browser(&self) -> Option<BrowserSignIn>;
    fn use_24_hour(&self) -> bool;
    /// Signs `account` in again, as its page does.
    fn sign_in(&self, account: String);
    /// Where the browser sign-in waits, with its Cancel, while it waits for the selected account.
    fn waiting(&self) -> Option<adw::ActionRow>;
    /// A web view for the message's editor, with the composer's gates and request channel, empty.
    fn editor(&self) -> SecureWebView;
    /// Puts the shared editor bundle in `web`.
    fn load_editor(&self, web: &SecureWebView);
    /// Says a new outcome: a toast for a confirmation, else to assistive technology.
    fn say(&self, body: &gtk::Widget, said: &str, transient: bool) {
        per_account::say_outcome(body, said, transient);
    }
}

/// The page in the Settings window, over the core.
pub(super) struct App {
    pub(super) app: Arc<MailcalApp>,
    pub(super) sender: relm4::Sender<AppInput>,
}

impl Host for App {
    fn page(&self) -> AutomaticRepliesPage {
        self.app.automatic_replies_page()
    }

    fn opened(&self) {
        self.app.automatic_replies_page_opened();
    }

    fn send(&self, intent: AutomaticRepliesIntent) {
        self.app.dispatch(Intent::AutomaticReplies { intent });
    }

    fn browser(&self) -> Option<BrowserSignIn> {
        self.app.browser_sign_in()
    }

    fn use_24_hour(&self) -> bool {
        matches!(
            self.app.display_settings().time_format,
            TimeFormat::TwentyFourHour
        )
    }

    fn editor(&self) -> SecureWebView {
        let web = SecureWebView::new(DocumentKind::Composer, self.sender.clone());
        composer_host::install(web.widget(), None, None, Some(Arc::clone(&self.app)));
        composer_scheme::follow(web.widget());
        web
    }

    fn load_editor(&self, web: &SecureWebView) {
        web.load_editor(EDITOR_HTML, &composer_scheme::preload());
    }

    fn sign_in(&self, account: String) {
        self.sender.emit(AppInput::Accounts(AccountsInput::SignIn {
            account,
            adding: Vec::new(),
        }));
    }

    fn waiting(&self) -> Option<adw::ActionRow> {
        let page = self.page();
        let browser = self
            .browser()
            .filter(|browser| Some(&browser.account) == page.selected.as_ref())?;
        let name = page
            .accounts
            .iter()
            .find(|account| account.account_id == browser.account)
            .map_or_else(String::new, |account| account.email.clone());
        super::super::sign_in_section::waiting_row(&browser, &name, &self.sender)
    }
}
