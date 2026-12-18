//! The question a switch to the provider raises, read from the core's record.

use mailcal_bindings::{AccountCapability, BrowserSignIn, BrowserSignInStage, ControlState};

use super::question;

fn out(stage: BrowserSignInStage) -> BrowserSignIn {
    BrowserSignIn {
        attempt: 3,
        account: "alice@example.org@imap.example.org".to_owned(),
        stage,
        cancel: ControlState {
            enabled: true,
            running: false,
        },
    }
}

#[test]
fn the_question_is_asked_only_while_the_core_asks_it() {
    let asking = out(BrowserSignInStage::Asking {
        unreached: vec![AccountCapability::Calendar],
    });
    assert_eq!(
        question(Some(&asking)),
        Some((
            "alice@example.org@imap.example.org",
            3,
            [AccountCapability::Calendar].as_slice()
        ))
    );
    assert_eq!(question(Some(&out(BrowserSignInStage::Starting))), None);
    assert_eq!(question(None), None);
}

#[test]
fn a_provider_returning_to_a_path_of_its_own_is_listened_for_at_the_loopback_root() {
    assert_eq!(
        super::loopback_root("http://127.0.0.1:4567/zoom").as_deref(),
        Some("http://127.0.0.1:4567/")
    );
    assert_eq!(
        super::loopback_root("http://127.0.0.1:4567/").as_deref(),
        Some("http://127.0.0.1:4567/")
    );
    assert_eq!(super::loopback_root("not a url"), None);
}
