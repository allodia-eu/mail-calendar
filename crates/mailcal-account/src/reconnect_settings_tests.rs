//! The IMAP wrapper's mail rules: offered as the delegate offers them, a read retried once on a
//! fresh binding after a dead connection, a write made once.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use async_trait::async_trait;
use engine_core::{
    error::FailureClass,
    ids::{AccountId, MailboxId},
    rules::{MailRule, RuleSet, RuleVocabulary, RulesReceipt},
};
use engine_provider::{
    Capabilities, ConnectionInfo, MailRules, Provider, ProviderError, ProviderResult, WriteGuard,
};

use super::{super::Redial, ReconnectingImapProvider};

/// A delegate that offers rules when `offers`, answering each call with the next scripted
/// outcome (`None` for success) and counting the calls.
struct Sieve {
    offers: bool,
    calls: Arc<AtomicUsize>,
    script: Arc<Mutex<Vec<Option<FailureClass>>>>,
}

impl Sieve {
    fn next(&self) -> ProviderResult<()> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut script = self.script.lock().unwrap();
        match (!script.is_empty()).then(|| script.remove(0)).flatten() {
            None => Ok(()),
            Some(FailureClass::InvalidState) => Err(ProviderError::needs_confirmation("sent")),
            Some(class) => Err(ProviderError::new(class, "scripted")),
        }
    }
}

#[async_trait]
impl Provider for Sieve {
    fn connection_info(&self) -> ConnectionInfo {
        ConnectionInfo::new(Capabilities::none().with_mail())
    }

    fn mail_rules(&self) -> Option<&dyn MailRules> {
        self.offers.then_some(self)
    }
}

impl engine_api::CalendarSync for Sieve {}
impl engine_api::CalendarWrites for Sieve {}
impl engine_api::MailboxWrites for Sieve {}

#[async_trait]
impl MailRules for Sieve {
    async fn rule_vocabulary(&self, _account: &AccountId) -> ProviderResult<RuleVocabulary> {
        self.next().map(|()| RuleVocabulary::new())
    }

    fn rules_write_guard(&self) -> WriteGuard {
        WriteGuard::Absent
    }

    async fn read_rules(&self, _account: &AccountId) -> ProviderResult<RuleSet> {
        self.next().map(|()| RuleSet::new(Vec::new()))
    }

    async fn replace_rules(
        &self,
        _account: &AccountId,
        _base: &RuleSet,
        _rules: &[MailRule],
    ) -> ProviderResult<RulesReceipt> {
        self.next().map(|()| RulesReceipt::new(None, Vec::new()))
    }
}

struct Fixture {
    wrapper: ReconnectingImapProvider,
    calls: Arc<AtomicUsize>,
    redials: Arc<AtomicUsize>,
}

fn fixture(offers: bool, script: Vec<Option<FailureClass>>) -> Fixture {
    let calls = Arc::new(AtomicUsize::new(0));
    let redials = Arc::new(AtomicUsize::new(0));
    let script = Arc::new(Mutex::new(script));
    let sieve = {
        let (calls, script) = (Arc::clone(&calls), Arc::clone(&script));
        move || -> Arc<dyn Provider> {
            Arc::new(Sieve {
                offers,
                calls: Arc::clone(&calls),
                script: Arc::clone(&script),
            })
        }
    };
    let initial = sieve();
    let redial: Redial = {
        let redials = Arc::clone(&redials);
        Box::new(move || {
            redials.fetch_add(1, Ordering::SeqCst);
            let provider = sieve();
            Box::pin(async move { Ok(provider) })
        })
    };
    let mailbox = MailboxId::try_from("INBOX").unwrap();
    Fixture {
        wrapper: ReconnectingImapProvider::adopt(initial, mailbox, redial),
        calls,
        redials,
    }
}

fn account() -> AccountId {
    AccountId::try_from("alice@example.org@imap.example.org").unwrap()
}

#[test]
fn rules_are_offered_exactly_where_the_delegate_offers_them() {
    assert!(fixture(true, Vec::new()).wrapper.mail_rules().is_some());
    // A shared mailbox's binding, or a server whose ManageSieve did not answer.
    assert!(fixture(false, Vec::new()).wrapper.mail_rules().is_none());
}

#[tokio::test]
async fn a_read_is_retried_once_on_a_fresh_binding_after_a_dead_connection() {
    let fixture = fixture(true, vec![Some(FailureClass::Retryable)]);
    let rules = fixture.wrapper.mail_rules().unwrap();
    rules.read_rules(&account()).await.expect("read again");
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 2);
    assert_eq!(fixture.redials.load(Ordering::SeqCst), 1);
    // Offered still while no binding is held, from what the last one said.
    assert!(fixture.wrapper.mail_rules().is_some());
}

#[tokio::test]
async fn a_write_is_made_once_and_a_lost_connection_drops_the_binding() {
    let fixture = fixture(true, vec![Some(FailureClass::InvalidState), None]);
    let rules = fixture.wrapper.mail_rules().unwrap();
    let base = RuleSet::new(Vec::new());
    let err = rules
        .replace_rules(&account(), &base, &[])
        .await
        .expect_err("not repeated");
    assert!(err.requires_confirmation());
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.redials.load(Ordering::SeqCst), 0);
    // The next call binds afresh.
    rules.read_rules(&account()).await.unwrap();
    assert_eq!(fixture.redials.load(Ordering::SeqCst), 1);
}
