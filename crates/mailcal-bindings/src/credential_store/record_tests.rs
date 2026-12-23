//! What a launch makes of the accounts a store could not read, which a host hands on as empty
//! documents (`docs/credential-record.md`, "What the core is handed").

use std::sync::mpsc;

use super::{StoredCredential, config_from_credential_record, credential_record_from_config};
use crate::{
    LogLevel, MailcalApp, NoticeKind, is_reserved_config,
    tests::{ChannelObserver, NullLogger, RecordingCredentialStore, temp_data_dir},
};

const READABLE: &str = "[imap]\naddr = \"127.0.0.1:1\"\nserver_name = \"localhost\"\nusername = \
                        \"a@example.com\"\npassword = \"unused\"\n";

#[test]
fn every_empty_document_is_an_account_left_out_and_said_so() {
    let (tx, _rx) = mpsc::channel();
    let app = MailcalApp::new_accounts(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        vec![String::new(), READABLE.to_owned(), String::new()],
        temp_data_dir("credential-record-skipped")
            .to_string_lossy()
            .into_owned(),
        "Etc/UTC".to_owned(),
        crate::analytics::test_device(),
        Box::new(RecordingCredentialStore::default()),
    )
    .expect("the readable account opens");

    assert_eq!(app.mailbox_list().accounts.len(), 1);
    assert!(
        app.notices()
            .notices
            .iter()
            .any(|notice| notice.kind == NoticeKind::AccountsSkipped { count: 2 })
    );
}

/// A first run is a launch whose every stored entry is one of the core's own.
#[test]
fn an_empty_document_is_not_a_first_run() {
    assert!(!is_reserved_config(String::new()));
}

#[test]
fn the_exported_conversions_give_a_document_back() {
    let config = "[microsoft]\nemail = \"a@example.org\"\nrefresh_token = \"rt-1\"\n";
    let record = credential_record_from_config(config.to_owned(), None).expect("a record");
    let StoredCredential::Config { config_toml } = config_from_credential_record(record) else {
        panic!("not read back");
    };
    assert_eq!(config_toml, config);
}
