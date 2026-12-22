//! The rule vocabularies the real Gmail and Graph providers answer, built without a connection.
//! Compiled only under the `test-support` feature, for tests in crates that may not construct
//! providers themselves.

use engine_api::{AccountId, MailRules, MailboxId, RetryConfig, RuleVocabulary, UserAgent};
use provider_google::{GmailProvider, GoogleClient};
use provider_graph::{GraphClient, GraphProvider};

fn tls() -> engine_tls::TlsClientConfig {
    engine_tls::client_config_with_exceptions(&crate::setup_trust_policy(), &[])
        .expect("a trust policy")
}

fn account() -> AccountId {
    AccountId::try_from("mail").expect("an account id")
}

fn agent() -> UserAgent {
    UserAgent::new("test", "0").expect("a user agent")
}

/// Gmail's vocabulary.
///
/// # Panics
/// When the offline client cannot be built.
pub async fn gmail() -> RuleVocabulary {
    let client = GoogleClient::with_base(
        "token",
        "http://127.0.0.1:9",
        &tls(),
        &RetryConfig::default(),
        &agent(),
    )
    .expect("a client");
    GmailProvider::new(client)
        .rule_vocabulary(&account())
        .await
        .expect("a vocabulary")
}

/// Microsoft's vocabulary.
///
/// # Panics
/// When the offline client cannot be built.
pub async fn graph() -> RuleVocabulary {
    let client = GraphClient::with_base(
        "token",
        "http://127.0.0.1:9",
        &tls(),
        &RetryConfig::default(),
        &agent(),
    )
    .expect("a client");
    let inbox = MailboxId::try_from("inbox").expect("a mailbox id");
    GraphProvider::new(client, inbox)
        .rule_vocabulary(&account())
        .await
        .expect("a vocabulary")
}
