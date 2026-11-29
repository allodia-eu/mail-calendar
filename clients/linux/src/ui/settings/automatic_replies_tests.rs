//! What Settings → Automatic replies draws from the core's page, and what each control asks for
//! (`docs/automatic-replies.md`).
//!
//! Asserted on the rendered widgets and called from the crate's single `gtk::init` test (see
//! [`crate::ui::mailbox::tests`]).

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{
    AutomaticRepliesAccount, AutomaticRepliesChangeKind, AutomaticRepliesFailure,
    AutomaticRepliesIntent, AutomaticRepliesOffer, AutomaticRepliesOutcome, AutomaticRepliesPage,
    AutomaticRepliesRemedy, AutomaticRepliesState, AutomaticReplyAudience,
    AutomaticReplyAudiencePicker, AutomaticReplyBody, AutomaticReplyChange, AutomaticReplyForm,
    AutomaticReplyMessage, AutomaticReplyMoment, AutomaticReplyResult, AutomaticReplyRulesEffect,
    AutomaticReplyText, AutomaticReplyWindow, ControlState,
};

use super::{
    form,
    page::{self, Actions},
};
use crate::{
    l10n,
    ui::{
        controls::tests::spins,
        mailbox::tests::{every_row_belongs_to_a_list, labels, rendered_labels},
    },
};

pub(crate) fn all() {
    the_picker_lists_every_account_and_a_pick_selects_it();
    each_state_of_the_selected_account_is_drawn();
    a_permission_only_a_sign_in_gives_offers_sign_in_again();
    a_failed_read_again_is_said_above_the_reply_as_last_read();
    the_last_outcome_is_said_on_the_page();
    form_tests::all();
    view_tests::all();
}

#[path = "automatic_replies_form_tests.rs"]
mod form_tests;
#[path = "automatic_replies_view_tests.rs"]
mod view_tests;

const FREE: ControlState = ControlState {
    enabled: true,
    running: false,
};
const HELD: ControlState = ControlState {
    enabled: false,
    running: false,
};
const RUNNING: ControlState = ControlState {
    enabled: false,
    running: true,
};
/// A form drawn on a 24-hour clock, with no refusal said before it.
const TWENTY_FOUR: form::Drawing = form::Drawing {
    use_24_hour: true,
    refusal_before: None,
};

/// What the page's controls asked for, in order.
type Asked = Rc<RefCell<Vec<String>>>;

fn asked_for(intent: &AutomaticRepliesIntent) -> String {
    format!("{intent:?}")
}

fn change(change: AutomaticReplyChange) -> String {
    asked_for(&AutomaticRepliesIntent::Change { change })
}

fn send_to(asked: &Asked) -> page::Send {
    let asked = asked.clone();
    Rc::new(move |intent| asked.borrow_mut().push(asked_for(&intent)))
}

fn actions(asked: &Asked, waiting: Option<&'static str>) -> Actions {
    let sign_in = asked.clone();
    Actions {
        send: send_to(asked),
        sign_in: Rc::new(move |account| sign_in.borrow_mut().push(format!("sign in {account}"))),
        waiting: Rc::new(move || {
            waiting.map(|title| {
                let row = adw::ActionRow::new();
                row.set_title(title);
                row
            })
        }),
    }
}

fn account(id: &str, offer: AutomaticRepliesOffer) -> AutomaticRepliesAccount {
    AutomaticRepliesAccount {
        account_id: id.to_owned(),
        email: format!("{id}@test.local"),
        offer,
    }
}

fn moment(date: Option<&str>, time: Option<&str>) -> AutomaticReplyMoment {
    AutomaticReplyMoment {
        date: date.map(str::to_owned),
        time: time.map(str::to_owned),
        control: FREE,
    }
}

/// A form offering every field an account can hold.
fn full_form() -> AutomaticReplyForm {
    AutomaticReplyForm {
        enabled: false,
        switch: FREE,
        sending_now: false,
        window: Some(AutomaticReplyWindow::EitherEnd),
        start: Some(moment(Some("2026-12-21"), Some("09:00"))),
        end: Some(moment(None, None)),
        subject: Some(AutomaticReplyText {
            text: "Away".to_owned(),
            control: FREE,
        }),
        message: AutomaticReplyMessage {
            body: AutomaticReplyBody::Html {
                html: "<p>Back in January.</p>".to_owned(),
            },
            preview: "Back in January.".to_owned(),
            seed: 1,
            control: FREE,
        },
        audience: Some(AutomaticReplyAudiencePicker {
            selected: AutomaticReplyAudience::Everyone,
            offered: vec![
                AutomaticReplyAudience::Everyone,
                AutomaticReplyAudience::Contacts,
            ],
            control: FREE,
        }),
        refusal: None,
        save: HELD,
        discard: None,
    }
}

fn page(state: AutomaticRepliesState) -> AutomaticRepliesPage {
    AutomaticRepliesPage {
        accounts: vec![
            account("ada", AutomaticRepliesOffer::Offered),
            account("grace", AutomaticRepliesOffer::NotOffered),
        ],
        selected: Some("ada".to_owned()),
        picker: FREE,
        state,
        form: (state == AutomaticRepliesState::Read).then(full_form),
        read_failed: None,
        refresh: FREE,
        remedy: None,
        outcome: None,
    }
}

fn drawn_with(record: &AutomaticRepliesPage, waiting: Option<&'static str>) -> (gtk::Box, Asked) {
    let asked = Asked::default();
    let actions = actions(&asked, waiting);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page::picker(&body, record, &actions);
    page::outcome(&body, record.outcome.as_ref());
    page::state(&body, record, &actions);
    if let Some(record) = &record.form {
        form::draw(&parts(&body), record, &actions.send, TWENTY_FOUR);
    }
    every_row_belongs_to_a_list(body.upcast_ref());
    (body, asked)
}

/// The form's two halves, one after the other in `body`.
fn parts(body: &gtk::Box) -> form::Parts<'_> {
    form::Parts {
        head: body,
        tail: body,
    }
}

fn drawn(record: &AutomaticRepliesPage) -> (gtk::Box, Asked) {
    drawn_with(record, None)
}

fn descendants<T: IsA<gtk::Widget>>(root: &gtk::Widget) -> Vec<T> {
    let mut found = Vec::new();
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(wanted) = widget.downcast_ref::<T>() {
            found.push(wanted.clone());
        }
        found.extend(descendants::<T>(&widget));
        child = widget.next_sibling();
    }
    found
}

fn named<T: IsA<gtk::Widget>>(root: &gtk::Box, name: &str) -> Option<T> {
    super::named(root.upcast_ref(), name).and_then(|widget| widget.downcast().ok())
}

fn shows(root: &gtk::Box, text: &str) -> bool {
    rendered_labels(root.upcast_ref())
        .iter()
        .any(|shown| shown.contains(text))
}

/// The label named `name`, where it is drawn and visible.
fn line(root: &gtk::Box, name: &str) -> Option<String> {
    named::<gtk::Label>(root, name)
        .filter(WidgetExt::is_visible)
        .map(|label| label.text().to_string())
}

fn the_picker_lists_every_account_and_a_pick_selects_it() {
    let (body, asked) = drawn(&page(AutomaticRepliesState::Read));
    let picker = named::<adw::ComboRow>(&body, "automatic-replies-account").expect("the picker");
    let labels = picker
        .model()
        .and_downcast::<gtk::StringList>()
        .expect("strings");
    assert_eq!(labels.string(0).as_deref(), Some("ada@test.local"));
    assert_eq!(
        labels.string(1).map(|label| label.to_string()),
        Some(format!(
            "grace@test.local · {}",
            l10n::automatic_replies_offer_not_offered()
        ))
    );
    assert!(asked.borrow().is_empty(), "drawing asked for nothing");
    picker.set_selected(1);
    named::<gtk::Button>(&body, "automatic-replies-refresh")
        .expect("Refresh on the picker's row")
        .emit_clicked();
    assert_eq!(
        *asked.borrow(),
        [
            asked_for(&AutomaticRepliesIntent::SelectAccount {
                account: "grace".to_owned()
            }),
            asked_for(&AutomaticRepliesIntent::Refresh),
        ]
    );

    let mut held = page(AutomaticRepliesState::Read);
    held.picker = HELD;
    let (body, _) = drawn(&held);
    let picker = named::<adw::ComboRow>(&body, "automatic-replies-account").expect("picker");
    assert!(!picker.is_sensitive(), "held while the form holds a change");
}

fn each_state_of_the_selected_account_is_drawn() {
    let mut none = page(AutomaticRepliesState::NoAccounts);
    none.accounts.clear();
    none.selected = None;
    let (body, _) = drawn(&none);
    assert!(shows(&body, l10n::automatic_replies_no_accounts()));
    assert!(named::<adw::ComboRow>(&body, "automatic-replies-account").is_none());

    let (body, _) = drawn(&page(AutomaticRepliesState::Loading));
    assert!(shows(&body, l10n::automatic_replies_loading()) && spins(&body));
    assert!(named::<gtk::Button>(&body, "automatic-replies-save").is_none());

    for (state, said) in [
        (
            AutomaticRepliesState::NotConnected,
            l10n::automatic_replies_not_connected(),
        ),
        (
            AutomaticRepliesState::NotOffered,
            l10n::automatic_replies_not_offered(),
        ),
    ] {
        let (body, _) = drawn(&page(state));
        assert!(shows(&body, said));
        assert!(
            named::<gtk::Widget>(&body, "automatic-replies-switch").is_none(),
            "nothing is offered"
        );
    }

    let failed = AutomaticRepliesState::Failed {
        failure: AutomaticRepliesFailure::Unreachable,
    };
    let (body, asked) = drawn(&page(failed));
    assert!(shows(&body, l10n::automatic_replies_read_failed()));
    assert!(shows(&body, l10n::automatic_replies_failure_unreachable()));
    named::<gtk::Button>(&body, "automatic-replies-try-again")
        .expect("Try again")
        .emit_clicked();
    assert_eq!(
        *asked.borrow(),
        [asked_for(&AutomaticRepliesIntent::Refresh)]
    );
    assert!(
        named::<gtk::Button>(&body, "automatic-replies-sign-in-again").is_none(),
        "no remedy where the record offers none"
    );
    let mut reading = page(failed);
    reading.refresh = RUNNING;
    assert!(page::runs(&reading), "a read running is work running");
    let (body, _) = drawn(&reading);
    let again = named::<gtk::Button>(&body, "automatic-replies-try-again").expect("Try again");
    assert!(spins(&again) && !again.is_sensitive());
}

fn a_permission_only_a_sign_in_gives_offers_sign_in_again() {
    let mut refused = page(AutomaticRepliesState::Failed {
        failure: AutomaticRepliesFailure::NotPermitted,
    });
    refused.remedy = Some(AutomaticRepliesRemedy::SignInAgain);
    let (body, asked) = drawn_with(&refused, Some("Waiting for the browser"));
    assert!(shows(&body, l10n::automatic_replies_sign_in_again_hint()));
    assert!(shows(&body, "Waiting for the browser"), "where it waits");
    named::<gtk::Button>(&body, "automatic-replies-sign-in-again")
        .expect("Sign in again")
        .emit_clicked();
    assert_eq!(*asked.borrow(), ["sign in ada"]);
}

fn a_failed_read_again_is_said_above_the_reply_as_last_read() {
    let mut stale = page(AutomaticRepliesState::Read);
    stale.read_failed = Some(AutomaticRepliesFailure::Unreachable);
    let (body, asked) = drawn(&stale);
    assert!(shows(&body, l10n::automatic_replies_read_again_failed()));
    assert!(shows(&body, l10n::automatic_replies_failure_unreachable()));
    assert!(
        named::<adw::SwitchRow>(&body, "automatic-replies-switch").is_some(),
        "the form stays, as last read"
    );
    assert!(!shows(&body, l10n::automatic_replies_read_failed()));
    named::<gtk::Button>(&body, "automatic-replies-try-again")
        .expect("Try again")
        .emit_clicked();
    assert_eq!(
        *asked.borrow(),
        [asked_for(&AutomaticRepliesIntent::Refresh)]
    );

    stale.read_failed = Some(AutomaticRepliesFailure::NotPermitted);
    stale.remedy = Some(AutomaticRepliesRemedy::SignInAgain);
    let (body, asked) = drawn(&stale);
    named::<gtk::Button>(&body, "automatic-replies-sign-in-again")
        .expect("Sign in again, as beside a first read that failed")
        .emit_clicked();
    assert_eq!(*asked.borrow(), ["sign in ada"]);

    let (body, _) = drawn(&page(AutomaticRepliesState::Read));
    assert!(
        !shows(&body, l10n::automatic_replies_read_again_failed()),
        "nothing said once a read succeeds"
    );
}

fn outcome(
    change: AutomaticRepliesChangeKind,
    result: AutomaticReplyResult,
) -> AutomaticRepliesPage {
    let transient = matches!(result, AutomaticReplyResult::Saved { rules: None });
    let mut record = page(AutomaticRepliesState::Read);
    record.outcome = Some(AutomaticRepliesOutcome {
        serial: 1,
        account_id: "ada".to_owned(),
        change,
        result,
        transient,
    });
    record
}

/// The line the page says the outcome on, and whether it is drawn as an error.
fn said(record: &AutomaticRepliesPage, text: &str) -> Option<bool> {
    let (body, _) = drawn(record);
    labels(body.upcast_ref())
        .into_iter()
        .find(|label| label.text().contains(text))
        .map(|label| label.has_css_class("error"))
}

fn the_last_outcome_is_said_on_the_page() {
    use AutomaticRepliesChangeKind::{Save, TurnOff};
    let saved = outcome(Save, AutomaticReplyResult::Saved { rules: None });
    assert_eq!(
        said(&saved, l10n::automatic_replies_outcome_saved()),
        None,
        "a confirmation is a toast, never a line on the page"
    );
    // The toast, in the window's overlay; an outcome that stays is said to assistive technology
    // beside its line instead.
    for transient in [true, false] {
        let (overlay, body) = (
            adw::ToastOverlay::new(),
            gtk::Box::new(gtk::Orientation::Vertical, 0),
        );
        overlay.set_child(Some(&body));
        let words = l10n::automatic_replies_outcome_saved();
        crate::ui::settings::per_account::say_outcome(body.upcast_ref(), words, transient);
        let toasted = rendered_labels(overlay.upcast_ref())
            .iter()
            .any(|label| label == words);
        assert_eq!(toasted, transient, "a toast only for a confirmation");
    }

    let rules = outcome(
        TurnOff,
        AutomaticReplyResult::Saved {
            rules: Some(AutomaticReplyRulesEffect::StillOff),
        },
    );
    assert_eq!(
        said(&rules, l10n::automatic_replies_outcome_turned_off()),
        Some(false)
    );
    assert_eq!(
        said(&rules, l10n::automatic_replies_rules_still_off()),
        Some(false),
        "said, not drawn as a failure: the reply was written"
    );
    let switched = outcome(
        Save,
        AutomaticReplyResult::Saved {
            rules: Some(AutomaticReplyRulesEffect::SwitchedOff),
        },
    );
    assert!(said(&switched, l10n::automatic_replies_rules_switched_off()).is_some());

    for (result, text) in [
        (
            AutomaticReplyResult::ChangedElsewhere,
            l10n::automatic_replies_outcome_changed_elsewhere(),
        ),
        (
            AutomaticReplyResult::MayHaveSaved,
            l10n::automatic_replies_outcome_may_have_saved(),
        ),
        (
            AutomaticReplyResult::AccountGone,
            l10n::automatic_replies_outcome_account_gone(),
        ),
        (
            AutomaticReplyResult::Refused {
                failure: AutomaticRepliesFailure::StorageFull,
            },
            l10n::automatic_replies_failure_storage_full(),
        ),
    ] {
        assert_eq!(
            said(&outcome(Save, result), text),
            Some(true),
            "{text:?} stays on the page as a failure"
        );
    }
}
