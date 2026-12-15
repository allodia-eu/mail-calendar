//! What the Zoom section draws from the core's `ZoomSection` and what each control sends. The
//! widget checks are called from the crate's single `gtk::init` test.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{
    AccountChangeRefusal, BrowserSignIn, BrowserSignInStage, ControlState, MeetingServiceIntent,
    ZoomAccount, ZoomFailure, ZoomSection,
};

use super::{failure_said, zoom_group};
use crate::{
    l10n,
    ui::{AppInput, account_settings::AccountsInput, core_error::refusal_said},
};

const IDLE: ControlState = ControlState {
    enabled: true,
    running: false,
};

fn account(id: &str, address: &str) -> ZoomAccount {
    ZoomAccount {
        account: id.to_owned(),
        address: address.to_owned(),
        disconnect: IDLE,
    }
}

fn section() -> ZoomSection {
    ZoomSection {
        accounts: vec![
            account("zoom-1", "alice@contoso.example"),
            account("zoom-2", "bob@contoso.example"),
        ],
        connect: Some(IDLE),
        browser: None,
        failure: None,
    }
}

fn widgets(group: &adw::PreferencesGroup) -> Vec<gtk::Widget> {
    crate::ui::setup_widget_tests::descendants::<gtk::Widget>(group.upcast_ref())
}

fn drawn(
    section: &ZoomSection,
) -> (
    adw::PreferencesGroup,
    Rc<RefCell<Vec<MeetingServiceIntent>>>,
    relm4::Receiver<AppInput>,
) {
    let (sender, receiver) = relm4::channel();
    let sent = Rc::new(RefCell::new(Vec::new()));
    let held = Rc::clone(&sent);
    let group = zoom_group(
        section,
        move |intent| held.borrow_mut().push(intent),
        &sender,
    );
    (group, sent, receiver)
}

/// Called from the crate's single `gtk::init` test.
pub(crate) fn each_account_has_its_disconnect_and_connect_asks_the_window() {
    let (group, sent, receiver) = drawn(&section());
    let all = widgets(&group);
    let titles: Vec<String> = all
        .iter()
        .filter_map(|widget| widget.clone().downcast::<adw::ActionRow>().ok())
        .map(|row| row.title().to_string())
        .collect();
    assert!(titles.contains(&"bob@contoso.example".to_owned()));
    let disconnect = all
        .iter()
        .filter_map(|widget| widget.clone().downcast::<gtk::Button>().ok())
        .find(|button| {
            button.accessible_role() == gtk::AccessibleRole::Button
                && button.tooltip_text().is_none()
                && button
                    .ancestor(adw::ActionRow::static_type())
                    .is_some_and(|row| {
                        row.downcast::<adw::ActionRow>()
                            .is_ok_and(|row| row.title() == "bob@contoso.example")
                    })
        })
        .expect("Bob's row holds its Disconnect");
    disconnect.emit_clicked();
    assert_eq!(
        sent.borrow().as_slice(),
        [MeetingServiceIntent::Disconnect {
            account: "zoom-2".to_owned()
        }]
    );
    let connect = all
        .iter()
        .find_map(|widget| widget.clone().downcast::<adw::ButtonRow>().ok())
        .expect("Connect Zoom is offered");
    assert_eq!(connect.title(), l10n::settings_zoom_connect());
    connect.emit_by_name::<()>("activated", &[]);
    assert!(matches!(
        receiver.recv_sync(),
        Some(AppInput::Accounts(AccountsInput::ConnectZoom))
    ));
}

/// Called from the crate's single `gtk::init` test.
pub(crate) fn a_sign_in_in_the_browser_says_so_with_its_cancel_beneath_connect() {
    let mut waiting = section();
    waiting.connect = Some(ControlState {
        enabled: false,
        running: true,
    });
    waiting.browser = Some(BrowserSignIn {
        attempt: 7,
        account: "zoom-sign-in".to_owned(),
        stage: BrowserSignInStage::InBrowser {
            url: "https://zoom.us/oauth/authorize".to_owned(),
            redirect_uri: Some("http://127.0.0.1:4567/zoom".to_owned()),
        },
        cancel: IDLE,
    });
    let (group, sent, _receiver) = drawn(&waiting);
    let all = widgets(&group);
    assert!(
        !all.iter().any(ObjectExt::is::<adw::ButtonRow>),
        "Connect Zoom runs, so it is no button to press again"
    );
    assert!(
        all.iter()
            .filter_map(|widget| widget.clone().downcast::<adw::ActionRow>().ok())
            .any(|row| row.title() == l10n::settings_zoom_connect()),
        "Connect Zoom stays, with its spinner"
    );
    let row = all
        .iter()
        .filter_map(|widget| widget.clone().downcast::<adw::ActionRow>().ok())
        .find(|row| row.title() == l10n::settings_zoom_waiting())
        .expect("the section says the sign-in waits on the browser");
    let cancel = crate::ui::setup_widget_tests::descendants::<gtk::Button>(row.upcast_ref())
        .into_iter()
        .next()
        .expect("the line has its Cancel");
    cancel.emit_clicked();
    assert_eq!(
        sent.borrow().as_slice(),
        [MeetingServiceIntent::CancelSignIn { attempt: 7 }]
    );
}

/// Called from the crate's single `gtk::init` test.
pub(crate) fn a_build_without_zoom_draws_no_connect_and_a_failure_is_said() {
    let mut connected = section();
    connected.connect = None;
    connected.failure = Some(ZoomFailure::Disconnect {
        address: "alice@contoso.example".to_owned(),
    });
    let (group, _sent, _receiver) = drawn(&connected);
    let all = widgets(&group);
    assert!(!all.iter().any(ObjectExt::is::<adw::ButtonRow>));
    assert!(
        all.iter()
            .filter_map(|widget| widget.clone().downcast::<gtk::Label>().ok())
            .any(|label| label.text()
                == l10n::settings_zoom_disconnect_failed("alice@contoso.example"))
    );
}

#[test]
fn a_sign_in_that_did_not_complete_is_said_as_an_accounts_is() {
    let refusal = AccountChangeRefusal::NotFinished;
    assert_eq!(
        failure_said(Some(&ZoomFailure::SignIn {
            refusal: refusal.clone()
        })),
        Some(refusal_said(&refusal))
    );
    assert_eq!(failure_said(None), None);
}
