//! The conversion between an account's document and its stored record, and the reading and writing
//! rules of `docs/credential-record.md`, section 1.

use serde_json::{Value, json};

use super::{
    CredentialRecordError, StoredCredential, config_from_credential_record,
    credential_record_from_config,
};

const TOKEN: &str = "rt-secret-1";

/// A document per table that holds a grant.
fn grants() -> [(&'static str, String); 6] {
    [
        (
            "microsoft",
            format!(
                "[microsoft]\nemail = \"a@example.org\"\nclient_id = \"c\"\nrefresh_token = \"{TOKEN}\"\n"
            ),
        ),
        (
            "google",
            format!(
                "capabilities = [\"mail\"]\n[google]\nemail = \"a@example.org\"\nrefresh_token = \"{TOKEN}\"\n"
            ),
        ),
        (
            "zoom",
            format!("[zoom]\nemail = \"a@example.org\"\nrefresh_token = \"{TOKEN}\"\n"),
        ),
        (
            "allodia",
            format!("[allodia]\nemail = \"a@example.org\"\nrefresh_token = \"{TOKEN}\"\n"),
        ),
        (
            "oauth",
            format!(
                "[imap]\naddr = \"imap.example.org:993\"\nserver_name = \"imap.example.org\"\nusername = \"a\"\n[oauth]\nrefresh_token = \"{TOKEN}\"\ntoken_endpoint = \"https://as.example.org/token\"\n"
            ),
        ),
        (
            "jmap.oauth",
            format!(
                "[jmap]\nemail = \"a@example.org\"\nbase_url = \"https://jmap.example.org\"\n[jmap.oauth]\nrefresh_token = \"{TOKEN}\"\ntoken_endpoint = \"https://as.example.org/token\"\n"
            ),
        ),
    ]
}

const PASSWORD: &str = "[jmap]\nemail = \"a@example.org\"\nbase_url = \"https://jmap.example.org\"\npassword = \"pw\"\n";

fn microsoft(token: &str) -> String {
    format!("[microsoft]\nemail = \"a@example.org\"\nrefresh_token = \"{token}\"\n")
}

fn record(config: &str, current: Option<&Value>) -> Value {
    let current = current.map(|current| serde_json::to_vec(current).expect("JSON"));
    let bytes = credential_record_from_config(config, current.as_deref()).expect("a record");
    serde_json::from_slice(&bytes).expect("a record is JSON")
}

fn table(config: &str) -> toml::Table {
    toml::from_str(config).expect("TOML")
}

fn read(record: &Value) -> StoredCredential {
    config_from_credential_record(&serde_json::to_vec(record).expect("JSON"))
}

#[test]
fn every_grant_comes_back_equal_and_leaves_no_token_in_the_host_data() {
    for (name, config) in grants() {
        let stored = record(&config, None);
        assert_eq!(stored["refresh_token"], TOKEN, "{name}");
        assert_eq!(
            (&stored["v"], &stored["generation"]),
            (&json!(1), &json!(1))
        );
        let host_data = stored["host_data"].as_str().expect("host data");
        assert!(!host_data.contains(TOKEN), "{name}");
        assert!(!host_data.contains("refresh_token"), "{name}");
        let StoredCredential::Config(back) = read(&stored) else {
            panic!("{name} did not come back");
        };
        assert_eq!(table(&back), table(&config), "{name}");
    }
}

#[test]
fn a_password_account_is_kept_as_it_is_without_a_refresh_token() {
    let stored = record(PASSWORD, None);
    assert_eq!(stored.get("refresh_token"), None);
    assert_eq!(read(&stored), StoredCredential::Config(PASSWORD.to_owned()));
}

#[test]
fn the_same_token_keeps_every_member_the_host_does_not_write() {
    let current = json!({
        "v": 1, "generation": 4, "refresh_token": "rt-1", "access_token": "at", "obtained_at": 10,
        "expires_at": 20, "sending": {"tries": 1, "last": 15, "later": true}, "later": [1],
        "host_data": "[microsoft]\nemail = \"old@example.org\"\n",
    });
    let next = record(&microsoft("rt-1"), Some(&current));
    let mut expected = current;
    expected["host_data"] = "[microsoft]\nemail = \"a@example.org\"\n".into();
    assert_eq!(next, expected);
}

#[test]
fn another_token_raises_the_generation_and_drops_what_described_the_old_one() {
    let current = json!({
        "v": 1, "generation": 4, "refresh_token": "rt-1", "access_token": "at", "obtained_at": 10,
        "expires_at": 20, "refusals": {"count": 2, "first": 1, "last": 2}, "notice": true, "later": 1,
        "host_data": "x = 1",
    });
    assert_eq!(
        record(&microsoft("rt-2"), Some(&current)),
        json!({
            "v": 1, "generation": 5, "refresh_token": "rt-2",
            "host_data": "[microsoft]\nemail = \"a@example.org\"\n",
        })
    );
    // A password in place of a grant is another sign-in too.
    let next = record(PASSWORD, Some(&current));
    assert_eq!(
        (&next["generation"], next.get("refresh_token")),
        (&json!(5), None)
    );
}

#[test]
fn an_unreadable_record_is_replaced_from_generation_one_and_a_newer_one_is_not() {
    let config = microsoft("rt-2");
    for current in [&b"not json"[..], b"{\"v\":1}", b""] {
        let bytes = credential_record_from_config(&config, Some(current)).expect("a record");
        let stored: Value = serde_json::from_slice(&bytes).expect("JSON");
        assert_eq!(stored["generation"], 1);
    }
    assert_eq!(
        credential_record_from_config(&config, Some(b"{\"v\":2,\"generation\":1}")),
        Err(CredentialRecordError::Newer)
    );
}

#[test]
fn a_document_that_could_not_be_given_back_is_refused_without_quoting_it() {
    let two = format!("{}[google]\nrefresh_token = \"rt-3\"\n", microsoft("rt-2"));
    for config in [
        "secret-line is not toml",
        "[microsoft]\nemail = \"a@example.org\"\n",
        "[microsoft]\nrefresh_token = \"\"\n",
        "[jmap.oauth]\nrefresh_token = 3\n",
        &two,
    ] {
        let refused = credential_record_from_config(config, None).expect_err("refused");
        assert_eq!(refused, CredentialRecordError::Document, "{config}");
        assert!(!format!("{refused} {refused:?}").contains("secret-line"));
    }
}

#[test]
fn a_record_with_a_higher_version_is_newer_whatever_else_it_holds() {
    for bytes in [
        &br#"{"v":2,"generation":1,"refresh_token":"rt","host_data":""}"#[..],
        br#"{"v":2}"#,
        br#"{"v":3,"generation":"three","sending":1,"x":1,"x":2}"#,
    ] {
        assert_eq!(
            config_from_credential_record(bytes),
            StoredCredential::Newer
        );
    }
}

#[test]
fn a_record_outside_the_format_is_unreadable() {
    let whole = |more: &str| {
        format!(r#"{{"v":1,"generation":1,"host_data":"[jmap]\nemail = \"a\"\n"{more}}}"#)
    };
    assert!(matches!(
        config_from_credential_record(whole("").as_bytes()),
        StoredCredential::Config(_)
    ));
    for more in [
        r#","access_token":"at","obtained_at":1,"expires_at":2"#,
        r#","access_token":null,"obtained_at":null"#,
    ] {
        assert!(matches!(
            config_from_credential_record(whole(more).as_bytes()),
            StoredCredential::Config(_)
        ));
    }
    for bytes in [
        "not json".to_owned(),
        "[]".to_owned(),
        String::new(),
        format!("{} trailing", whole("")),
        format!("\u{feff}{}", whole("")),
        r#"{"generation":1,"host_data":""}"#.to_owned(),
        r#"{"v":null,"generation":1,"host_data":""}"#.to_owned(),
        r#"{"v":1,"host_data":""}"#.to_owned(),
        r#"{"v":1,"generation":0,"host_data":""}"#.to_owned(),
        r#"{"v":1.0,"generation":1,"host_data":""}"#.to_owned(),
        r#"{"v":1,"generation":1e0,"host_data":""}"#.to_owned(),
        r#"{"v":1,"generation":9007199254740992,"host_data":""}"#.to_owned(),
        // No document at all, and a name that occurs twice, at any depth.
        r#"{"v":1,"generation":1}"#.to_owned(),
        whole(r#","generation":2"#),
        whole(r#","later":{"a":1,"a":2}"#),
        whole(r#","refresh_token":7"#),
        whole(r#","refresh_token":"""#),
        whole(r#","notice":"yes""#),
        whole(r#","expires_at":-1"#),
        // An access token without its times, and its times without it.
        whole(r#","access_token":"at""#),
        whole(r#","access_token":"at","obtained_at":1"#),
        whole(r#","access_token":"at","expires_at":2"#),
        whole(r#","obtained_at":1,"expires_at":2"#),
        whole(r#","access_token":null,"obtained_at":1"#),
        whole(r#","sending":{"tries":0,"last":1}"#),
        whole(r#","sending":{"tries":1}"#),
        whole(r#","refusals":[1]"#),
        // A token with no table to put it in.
        whole(r#","refresh_token":"rt""#),
    ] {
        assert_eq!(
            config_from_credential_record(bytes.as_bytes()),
            StoredCredential::Unreadable,
            "{bytes}"
        );
    }
}

#[test]
fn a_grant_without_its_token_is_unreadable() {
    let stored = json!({
        "v": 1, "generation": 1, "host_data": "[microsoft]\nemail = \"a@example.org\"\n",
    });
    assert_eq!(read(&stored), StoredCredential::Unreadable);
}

#[test]
fn unknown_members_and_null_are_read_past() {
    let mut stored = record(&microsoft("rt-1"), None);
    stored["later"] = json!({"a": [1.5, null]});
    stored["notice"] = Value::Null;
    let StoredCredential::Config(back) = read(&stored) else {
        panic!("not read");
    };
    assert_eq!(table(&back), table(&microsoft("rt-1")));
}

#[test]
fn a_record_with_every_member_opens() {
    let bytes = br#"{"v":1,"generation":3,"refresh_token":"rt-example-2","access_token":"at-example-7","obtained_at":1798000000,"expires_at":1798003600,"access_refused":false,"sending":{"tries":1,"last":1798002700},"refusals":{"count":1,"first":1798000100,"last":1798000100},"recovered_at":1798000000,"not_before":1798000000,"failing_since":1798000000,"notice":false,"host_data":"[google]\nemail = \"alice@example.org\"\n"}"#;
    let StoredCredential::Config(back) = config_from_credential_record(bytes) else {
        panic!("not read");
    };
    assert_eq!(
        table(&back),
        table("[google]\nemail = \"alice@example.org\"\nrefresh_token = \"rt-example-2\"\n")
    );
}

#[test]
fn debug_output_holds_no_document() {
    let stored = record(&microsoft("rt-1"), None);
    assert_eq!(format!("{:?}", read(&stored)), "Config(..)");
}
