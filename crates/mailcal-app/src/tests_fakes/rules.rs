//! A fake account's mail rules: a rule set kept in memory under a version, written through the
//! engine's own plan as an adapter writes it, with failures a test scripts.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use engine_api::{
    AccountId, Loss, MailRule, MailRules, PlanMode, ProviderError, ProviderResult, RuleFeature,
    RuleOrigin, RuleSet, RuleSetVersion, RuleVocabulary, RulesActivation, RulesReceipt, WriteGuard,
    plan_rules,
};

use super::FakeProvider;

/// A Sieve server's vocabulary: every feature the editor offers, held exactly.
pub(crate) fn sieve_vocabulary() -> RuleVocabulary {
    use engine_api::TextOp::{Contains, Is};
    RuleVocabulary::new().with_exact([
        RuleFeature::MatchAny,
        RuleFeature::Except,
        RuleFeature::SubjectText(Contains),
        RuleFeature::SubjectText(Is),
        RuleFeature::HeaderText(Contains),
        RuleFeature::HeaderText(Is),
        RuleFeature::AddressText(Contains),
        RuleFeature::AddressText(Is),
        RuleFeature::Body(Contains),
        RuleFeature::SizeOver,
        RuleFeature::SizeUnder,
        RuleFeature::FileInto,
        RuleFeature::FileIntoCopy,
        RuleFeature::FileIntoRole,
        RuleFeature::Discard,
        RuleFeature::Redirect,
        RuleFeature::RedirectCopy,
        RuleFeature::MarkRead,
        RuleFeature::Flag,
        RuleFeature::Stop,
        RuleFeature::Disabled,
        RuleFeature::DisabledMultiLine,
        RuleFeature::Name,
        RuleFeature::Order,
    ])
}

/// Gmail's vocabulary as the engine's Google adapter builds it for an account with no labels of
/// its own: a sender and a subject matched by words, a sender with its display name.
pub(crate) fn gmail_vocabulary() -> RuleVocabulary {
    use engine_api::{NativeKind, RuleLimit, Support, TextOp};
    let approximated = [
        RuleFeature::SubjectText(TextOp::Contains),
        RuleFeature::Discard,
        RuleFeature::RedirectCopy,
        RuleFeature::Forward,
        RuleFeature::MarkImportance,
        RuleFeature::Order,
    ];
    let limits = [
        RuleLimit::NoOtherSystemKeyword,
        RuleLimit::RealFoldersOnly,
        RuleLimit::OneFolderPerRule,
        RuleLimit::SomeTest,
        RuleLimit::ExactExceptions,
        RuleLimit::ImportanceHighOrLow,
        RuleLimit::NativeConditionsAllOf,
        RuleLimit::PhraseValues,
        RuleLimit::TrashJunkArchiveOnly,
        RuleLimit::WordsOnSubjectAndSender,
    ];
    let vocabulary = approximated
        .into_iter()
        .fold(RuleVocabulary::new(), |vocabulary, feature| {
            vocabulary.with(feature, Support::Approximated)
        })
        .with_exact([
            RuleFeature::MatchAny,
            RuleFeature::Except,
            RuleFeature::SubjectText(TextOp::Words),
            RuleFeature::AddressText(TextOp::Words),
            RuleFeature::AddressWithName,
            RuleFeature::HasAttachment,
            RuleFeature::SizeOver,
            RuleFeature::SizeUnder,
            RuleFeature::FileIntoId,
            RuleFeature::FileIntoCopy,
            RuleFeature::FileIntoRole,
            RuleFeature::MarkRead,
            RuleFeature::Flag,
        ])
        .with_max_redirects(1)
        .with_native(NativeKind::Gmail);
    limits
        .into_iter()
        .fold(vocabulary, RuleVocabulary::with_limit)
}

/// What the fake server holds and what a test has scripted.
#[derive(Debug)]
pub(crate) struct Held {
    pub(crate) rules: Vec<MailRule>,
    pub(crate) version: u64,
    pub(crate) vocabulary: RuleVocabulary,
    pub(crate) activation: RulesActivation,
    /// Every set written, in order.
    pub(crate) writes: Vec<Vec<MailRule>>,
    /// How many times the rules were read.
    pub(crate) reads: usize,
    /// Failures the next reads answer, in order.
    pub(crate) read_failures: VecDeque<ProviderError>,
    /// Failures the next writes answer, in order, each before anything is stored, unless
    /// `stored_anyway`.
    pub(crate) write_failures: VecDeque<ProviderError>,
    /// Whether a scripted write failure stores the rules first: a write whose answer was lost.
    pub(crate) stored_anyway: bool,
    /// Losses the server adds to the next write's receipt, by the handed-in rule's index.
    pub(crate) extra_losses: Vec<(usize, Loss)>,
    /// What the server stores in place of the handed-in rule at an index, on the next write: a
    /// rule it keeps reduced or approximated.
    pub(crate) stored_as: Vec<(usize, MailRule)>,
    /// The handed-in rules the next write does not keep, left out as a Sieve script leaves them.
    pub(crate) not_kept: Vec<usize>,
    /// Holds each question of what the account offers until the test adds a permit.
    pub(crate) asking: Option<Arc<tokio::sync::Semaphore>>,
    /// Holds the next question only, until the test adds a permit.
    pub(crate) slow_next: Option<Arc<tokio::sync::Semaphore>>,
    /// How many times the account was asked what it offers.
    pub(crate) asks: usize,
}

/// A fake account's mail rules.
#[derive(Debug)]
pub(crate) struct FakeRules {
    pub(crate) held: Mutex<Held>,
}

impl FakeRules {
    /// An account holding `rules`, written in `vocabulary`.
    pub(crate) fn new(rules: Vec<MailRule>, vocabulary: RuleVocabulary) -> Arc<Self> {
        Arc::new(Self {
            held: Mutex::new(Held {
                rules,
                version: 1,
                vocabulary,
                activation: RulesActivation::Running,
                writes: Vec::new(),
                reads: 0,
                read_failures: VecDeque::new(),
                write_failures: VecDeque::new(),
                stored_anyway: false,
                extra_losses: Vec::new(),
                stored_as: Vec::new(),
                not_kept: Vec::new(),
                asking: None,
                slow_next: None,
                asks: 0,
            }),
        })
    }

    pub(crate) fn held(&self) -> std::sync::MutexGuard<'_, Held> {
        self.held.lock().unwrap()
    }

    /// Someone else changes the rules: the version moves.
    pub(crate) fn changed_elsewhere(&self, rules: Vec<MailRule>) {
        let mut held = self.held();
        held.rules = rules;
        held.version += 1;
    }
}

impl FakeProvider {
    /// The account offers `rules`.
    pub(crate) fn with_rules(mut self, rules: Arc<FakeRules>) -> Self {
        self.rules = Some(rules);
        self
    }
}

fn version(held: &Held) -> RuleSetVersion {
    RuleSetVersion::new(held.version.to_string())
}

#[async_trait::async_trait]
impl MailRules for FakeRules {
    async fn rule_vocabulary(&self, _account: &AccountId) -> ProviderResult<RuleVocabulary> {
        let gate = {
            let mut held = self.held();
            held.asks += 1;
            held.slow_next.take().or_else(|| held.asking.clone())
        };
        if let Some(gate) = gate {
            drop(gate.acquire().await);
        }
        Ok(self.held().vocabulary.clone())
    }

    fn rules_write_guard(&self) -> WriteGuard {
        WriteGuard::Enforced
    }

    async fn read_rules(&self, _account: &AccountId) -> ProviderResult<RuleSet> {
        let mut held = self.held();
        held.reads += 1;
        if let Some(err) = held.read_failures.pop_front() {
            return Err(err);
        }
        // Each rule read says where in this version of the script it is, as a Sieve reader's does.
        let script = held.version;
        let rules = held
            .rules
            .iter()
            .enumerate()
            .map(|(index, rule)| {
                rule.clone()
                    .with_origin(RuleOrigin::ScriptSegment { script, index })
            })
            .collect();
        Ok(RuleSet::new(rules)
            .with_version(version(&held))
            .with_activation(held.activation))
    }

    async fn replace_rules(
        &self,
        _account: &AccountId,
        base: &RuleSet,
        rules: &[MailRule],
    ) -> ProviderResult<RulesReceipt> {
        let mut held = self.held();
        if base.version.as_ref() != Some(&version(&held)) {
            return Err(ProviderError::conflict("the rules moved"));
        }
        let failure = held.write_failures.pop_front();
        if let Some(err) = failure.as_ref().filter(|_| !held.stored_anyway) {
            return Err(err.reworded(err.detail()));
        }
        let plan = plan_rules(rules, &held.vocabulary, PlanMode::Edit);
        let (stored_as, not_kept) = (
            std::mem::take(&mut held.stored_as),
            std::mem::take(&mut held.not_kept),
        );
        held.rules = plan
            .rules
            .iter()
            .filter(|planned| !not_kept.contains(&planned.source))
            .map(|planned| {
                stored_as
                    .iter()
                    .find(|(index, _)| *index == planned.source)
                    .map_or_else(|| planned.rule.clone(), |(_, stored)| stored.clone())
            })
            .collect();
        held.version += 1;
        held.writes.push(rules.to_vec());
        if let Some(err) = failure {
            return Err(err);
        }
        let mut outcomes = plan.outcomes;
        for outcome in &mut outcomes {
            if not_kept.contains(&outcome.source) {
                outcome.not_written(engine_api::RulePart::Rule);
            }
        }
        for (index, loss) in std::mem::take(&mut held.extra_losses) {
            if let Some(outcome) = outcomes.iter_mut().find(|o| o.source == index) {
                outcome.losses.push(loss);
                outcome.kept = engine_api::Kept::Reduced;
            }
        }
        Ok(RulesReceipt::new(Some(version(&held)), outcomes).with_activation(held.activation))
    }
}

/// The rule vocabularies the engine's own Gmail and Graph providers answer, which no connection
/// is needed for.
pub(crate) mod engine {
    use engine_api::{AccountId, MailRules, MailboxId, RetryConfig, RuleVocabulary, UserAgent};
    use provider_google::{GmailProvider, GoogleClient};
    use provider_graph::{GraphClient, GraphProvider};

    fn tls() -> engine_tls::TlsClientConfig {
        engine_tls::client_config_with_exceptions(&mailcal_account::setup_trust_policy(), &[])
            .expect("a trust policy")
    }

    fn account() -> AccountId {
        AccountId::try_from("mail").expect("an account id")
    }

    /// Gmail's.
    pub(crate) async fn gmail() -> RuleVocabulary {
        let client = GoogleClient::with_base(
            "token",
            "http://127.0.0.1:9",
            &tls(),
            &RetryConfig::default(),
            &UserAgent::new("test", "0").expect("a user agent"),
        )
        .expect("a client");
        GmailProvider::new(client)
            .rule_vocabulary(&account())
            .await
            .expect("a vocabulary")
    }

    /// Microsoft's.
    pub(crate) async fn graph() -> RuleVocabulary {
        let client = GraphClient::with_base(
            "token",
            "http://127.0.0.1:9",
            &tls(),
            &RetryConfig::default(),
            &UserAgent::new("test", "0").expect("a user agent"),
        )
        .expect("a client");
        let inbox = MailboxId::try_from("inbox").expect("a mailbox id");
        GraphProvider::new(client, inbox)
            .rule_vocabulary(&account())
            .await
            .expect("a vocabulary")
    }
}
