//! What the scheduling paths write to the diagnostic log: counts and the account's log handle,
//! never an address, a name or a server's words (`docs/logging.md`). Busy times are other
//! people's, so a leak here is somebody else's calendar in a file a user is invited to attach to
//! a support report.

use engine_api::{BusyKind, BusyUnknown, ProviderError};

use super::{Says, asked, required, rig};

/// Every line the scheduling modules logged so far.
fn lines() -> Vec<String> {
    crate::tests_log_capture::lines_from(&[
        "mailcal_app::scheduling::run",
        "mailcal_app::scheduling::hooks",
    ])
}

#[tokio::test]
async fn an_ask_logs_a_count_and_never_an_address_a_name_or_the_servers_words() {
    crate::tests_log_capture::install();
    let rig = rig().await;
    rig.fake.say(
        "zelphina@carbuncle.test",
        Says::Busy(vec![(
            "2030-07-08T08:00:00Z".to_owned(),
            "2030-07-08T09:00:00Z".to_owned(),
            BusyKind::Busy,
        )]),
    );
    rig.fake.say(
        "quorrix@carbuncle.test",
        Says::Unknown(BusyUnknown::NotFound),
    );
    let mut named = required("zelphina@carbuncle.test");
    named.name = Some("Zelphina Quorrix".to_owned());
    asked(&rig, vec![named, required("quorrix@carbuncle.test")]).await;

    let lines = lines();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("asked 3 address(es): 2 answered, 1 unknown")),
        "the count is logged; captured:\n{}",
        lines.join("\n"),
    );
    for line in &lines {
        for secret in ["zelphina", "quorrix", "carbuncle", "work", "Zelphina"] {
            assert!(!line.contains(secret), "{secret:?} reached the log: {line}");
        }
    }
}

#[tokio::test]
async fn a_failed_ask_logs_its_class_and_none_of_what_the_server_said() {
    crate::tests_log_capture::install();
    let rig = rig().await;
    *rig.fake.failure.lock().unwrap() =
        Some(|| ProviderError::retryable("Mailbox quorrix@carbuncle.test refused: full"));
    asked(&rig, vec![required("quorrix@carbuncle.test")]).await;

    let lines = lines();
    assert!(lines.iter().any(|line| line.contains("failed")));
    assert!(
        lines
            .iter()
            .all(|line| !line.contains("quorrix") && !line.contains("refused")),
        "captured:\n{}",
        lines.join("\n"),
    );
}
