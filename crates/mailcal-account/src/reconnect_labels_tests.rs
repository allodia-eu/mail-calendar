//! The IMAP wrapper's labels: offered as the delegate offers them, the list read again on a
//! fresh binding after a dead connection, a change made once.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use async_trait::async_trait;
use engine_api::{
    AccountId, Capabilities, FailureClass, Label, LabelChange, LabelReceipt, LabelSupport,
    MailLabels, MailboxId, Provider, ProviderError, ProviderResult,
};
use engine_provider::ConnectionInfo;

use super::{super::Redial, ReconnectingImapProvider};

/// A delegate that offers labels when `offers`; each call fails with the next scripted class
/// while the script lasts, and is counted.
struct Tagged {
    offers: bool,
    calls: Arc<AtomicUsize>,
    failures: Arc<AtomicUsize>,
}

impl Tagged {
    fn next(&self) -> ProviderResult<()> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self
            .failures
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                left.checked_sub(1)
            })
            .is_ok()
        {
            return Err(ProviderError::new(FailureClass::Retryable, "scripted"));
        }
        Ok(())
    }
}

#[async_trait]
impl Provider for Tagged {
    fn connection_info(&self) -> ConnectionInfo {
        ConnectionInfo::new(Capabilities::none().with_mail())
    }

    fn mail_labels(&self) -> Option<&dyn MailLabels> {
        self.offers.then_some(self)
    }
}

impl engine_api::CalendarSync for Tagged {}
impl engine_api::CalendarWrites for Tagged {}
impl engine_api::MailboxWrites for Tagged {}

#[async_trait]
impl MailLabels for Tagged {
    fn label_support(&self, _account: &AccountId) -> LabelSupport {
        LabelSupport::keywords()
    }

    async fn list_labels(&self, _account: &AccountId) -> ProviderResult<Vec<Label>> {
        self.next().map(|()| Vec::new())
    }

    async fn change_label(
        &self,
        _account: &AccountId,
        _change: &LabelChange,
    ) -> ProviderResult<LabelReceipt> {
        self.next().map(|()| LabelReceipt::new(None))
    }
}

struct Fixture {
    wrapper: ReconnectingImapProvider,
    calls: Arc<AtomicUsize>,
    redials: Arc<AtomicUsize>,
}

fn fixture(offers: bool, failures: usize) -> Fixture {
    let calls = Arc::new(AtomicUsize::new(0));
    let redials = Arc::new(AtomicUsize::new(0));
    let failures = Arc::new(AtomicUsize::new(failures));
    let make = {
        let (calls, failures) = (Arc::clone(&calls), Arc::clone(&failures));
        move || -> Arc<dyn Provider> {
            Arc::new(Tagged {
                offers,
                calls: Arc::clone(&calls),
                failures: Arc::clone(&failures),
            })
        }
    };
    let initial = make();
    let redial: Redial = {
        let redials = Arc::clone(&redials);
        Box::new(move || {
            redials.fetch_add(1, Ordering::SeqCst);
            let provider = make();
            Box::pin(async move { Ok(provider) })
        })
    };
    Fixture {
        wrapper: ReconnectingImapProvider::adopt(
            initial,
            MailboxId::try_from("INBOX").unwrap(),
            redial,
        ),
        calls,
        redials,
    }
}

fn account() -> AccountId {
    AccountId::try_from("alice@example.org@imap.example.org").unwrap()
}

#[test]
fn labels_are_offered_exactly_where_the_delegate_offers_them() {
    assert!(fixture(true, 0).wrapper.mail_labels().is_some());
    assert!(fixture(false, 0).wrapper.mail_labels().is_none());
}

#[test]
fn the_support_is_the_delegates() {
    let support = fixture(true, 0)
        .wrapper
        .mail_labels()
        .unwrap()
        .label_support(&account());
    assert_eq!(support, LabelSupport::keywords());
}

#[tokio::test]
async fn the_list_is_read_once_more_on_a_fresh_binding_after_a_dead_connection() {
    let fixture = fixture(true, 1);
    let labels = fixture.wrapper.mail_labels().unwrap();
    labels.list_labels(&account()).await.expect("read again");
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 2);
    assert_eq!(fixture.redials.load(Ordering::SeqCst), 1);
    assert!(
        fixture.wrapper.mail_labels().is_some(),
        "offered while unbound"
    );
}

#[tokio::test]
async fn a_change_is_made_once() {
    let fixture = fixture(true, 1);
    let labels = fixture.wrapper.mail_labels().unwrap();
    let change = LabelChange::Delete {
        target: engine_api::LabelId::Keyword("work".parse().unwrap()),
    };
    labels
        .change_label(&account(), &change)
        .await
        .expect_err("not repeated");
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.redials.load(Ordering::SeqCst), 0);
}
