//! Settings → Automatic replies' parts above the form, each drawn on its own so a redraw of one
//! never takes a control from under a press on another: the account picker, what the last change
//! came to, and the selected account's state where its reply is not read, or why it could not be
//! read again.

use std::rc::Rc;

use adw::prelude::*;
use mailcal_bindings::{
    AutomaticRepliesFailure, AutomaticRepliesIntent, AutomaticRepliesOutcome, AutomaticRepliesPage,
    AutomaticRepliesRemedy, AutomaticRepliesState,
};

use super::words;
use crate::{
    l10n,
    ui::{
        controls,
        settings::{
            group,
            per_account::{self, note},
        },
    },
};

/// Sends one intent to the core.
pub(super) type Send = Rc<dyn Fn(AutomaticRepliesIntent)>;

/// What the page's controls ask for.
pub(super) struct Actions {
    pub(super) send: Send,
    /// Signs the selected account in again, as its page does.
    pub(super) sign_in: Rc<dyn Fn(String)>,
    /// Where the browser sign-in waits, with its Cancel, while it waits for the selected account.
    pub(super) waiting: Rc<dyn Fn() -> Option<adw::ActionRow>>,
}

/// Whether work runs on the page: some control on it runs.
pub(super) fn runs(page: &AutomaticRepliesPage) -> bool {
    let form = page.form.iter().flat_map(|form| {
        [
            Some(form.switch),
            form.start.as_ref().map(|moment| moment.control),
            form.end.as_ref().map(|moment| moment.control),
            form.subject.as_ref().map(|subject| subject.control),
            Some(form.message.control),
            form.audience.as_ref().map(|audience| audience.control),
            Some(form.save),
            form.discard,
        ]
    });
    [Some(page.picker), Some(page.refresh)]
        .into_iter()
        .chain(form)
        .flatten()
        .any(|control| control.running)
}

/// The picker, when any account is used for mail: every account with what it offers, and
/// Refresh beside it.
pub(super) fn picker(part: &gtk::Box, page: &AutomaticRepliesPage, actions: &Actions) {
    let accounts = page
        .accounts
        .iter()
        .map(|account| (account.account_id.clone(), words::account(account)))
        .collect();
    let (select, refresh) = (actions.send.clone(), actions.send.clone());
    per_account::picker(
        part,
        per_account::Picker {
            name: "automatic-replies",
            title: l10n::automatic_replies_account(),
            accounts,
            selected: page.selected.as_deref(),
            control: page.picker,
            refresh_label: l10n::automatic_replies_refresh(),
            refresh: page.refresh,
        },
        move |account| select(AutomaticRepliesIntent::SelectAccount { account }),
        move || refresh(AutomaticRepliesIntent::Refresh),
    );
}

/// What the last change came to, a line each, where it lasts. A transient outcome is a toast
/// instead, and takes no line.
pub(super) fn outcome(part: &gtk::Box, outcome: Option<&AutomaticRepliesOutcome>) {
    if let Some(outcome) = outcome.filter(|outcome| !outcome.transient) {
        per_account::outcome_line(part, &words::outcome(outcome), words::is_failure(outcome));
    }
}

/// The selected account's state where its reply is not read; nothing once it is, where the form
/// stands instead.
pub(super) fn state(part: &gtk::Box, page: &AutomaticRepliesPage, actions: &Actions) {
    match page.state {
        AutomaticRepliesState::NoAccounts => {
            part.append(&note(l10n::automatic_replies_no_accounts()));
        }
        AutomaticRepliesState::Loading => {
            part.append(&per_account::loading(l10n::automatic_replies_loading()));
        }
        AutomaticRepliesState::NotConnected => {
            part.append(&note(l10n::automatic_replies_not_connected()));
        }
        AutomaticRepliesState::NotOffered => {
            part.append(&note(l10n::automatic_replies_not_offered()));
        }
        AutomaticRepliesState::Failed { failure } => {
            failed(
                part,
                page,
                actions,
                l10n::automatic_replies_read_failed(),
                failure,
            );
        }
        // The reply as last read stays in the form; a read since that failed is said above it.
        AutomaticRepliesState::Read => {
            if let Some(failure) = page.read_failed {
                failed(
                    part,
                    page,
                    actions,
                    l10n::automatic_replies_read_again_failed(),
                    failure,
                );
            }
        }
    }
}

/// A read that failed, titled `title`, in the failure's words: Try again, and where a sign-in is
/// what can help, Sign in again.
fn failed(
    part: &gtk::Box,
    page: &AutomaticRepliesPage,
    actions: &Actions,
    title: &str,
    failure: AutomaticRepliesFailure,
) {
    let failed = group(title, words::failure(failure));
    let send = actions.send.clone();
    let again = controls::button(
        l10n::automatic_replies_try_again(),
        page.refresh,
        false,
        move || send(AutomaticRepliesIntent::Refresh),
    );
    again.set_widget_name("automatic-replies-try-again");
    again.set_halign(gtk::Align::Start);
    failed.add(&again);
    part.append(&failed);
    if page.remedy == Some(AutomaticRepliesRemedy::SignInAgain)
        && let Some(account) = page.selected.clone()
    {
        part.append(&per_account::sign_in_again(
            "automatic-replies",
            (
                l10n::automatic_replies_sign_in_again(),
                l10n::automatic_replies_sign_in_again_hint(),
            ),
            account,
            actions.sign_in.clone(),
            (actions.waiting)(),
        ));
    }
}
