//! What the editor offers on one account: each kind and operator its rules hold exactly, asked of
//! the engine's own plan with a rule holding that one part, so the editor offers what a save would
//! keep and nothing it would lose (`docs/mail-rules.md`).

use std::collections::BTreeSet;

use engine_api::{
    Action, AddressField, AddressPart, Condition, HeaderField, Importance, Kept, Keyword,
    LossReason, MailRule, MailboxRole, Match, MeField, PlanMode, RuleAddress, RuleFeature,
    RuleMailbox, RulePart, RuleVocabulary, SizeBound, Support, SystemKeyword, TextOp, TextTest,
    plan_rules,
};
use mailcal_viewmodel::rules::{
    RuleActionKind as ActionKind, RuleConditionKind as Kind, RuleLoss, RuleLossReason,
    RulePartView, RuleTextOperator as Operator,
};

/// What one account's rules hold, as the editor offers it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one feature of the account's rules each, offered on its own"
)]
pub(super) struct Offers {
    /// Each condition kind offered, with its operators (none for a kind without text).
    pub(super) conditions: Vec<(Kind, Vec<Operator>)>,
    /// The same, for an exception.
    pub(super) exceptions: Vec<(Kind, Vec<Operator>)>,
    pub(super) actions: Vec<ActionKind>,
    pub(super) name: bool,
    pub(super) disabled: bool,
    pub(super) stop: bool,
    pub(super) match_any: bool,
    pub(super) order: bool,
}

impl Offers {
    /// What `vocabulary` holds exactly; a folder action only where `folder` names a folder a
    /// rule may file into.
    pub(super) fn of(vocabulary: &RuleVocabulary, folder: Option<&RuleMailbox>) -> Self {
        let exact = |feature| vocabulary.support(feature) == Some(Support::Exact);
        let kinds = |part: fn(usize) -> RulePart, when: fn(Condition) -> Match| {
            Kind::ALL
                .into_iter()
                .filter_map(|kind| {
                    let ops: Vec<Operator> = if kind.is_text() {
                        [Operator::Contains, Operator::Is]
                            .into_iter()
                            .filter(|op| holds(vocabulary, part(0), when(sample(kind, *op)), None))
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let offered = if kind.is_text() {
                        !ops.is_empty()
                    } else {
                        holds(
                            vocabulary,
                            part(0),
                            when(sample(kind, Operator::Contains)),
                            None,
                        )
                    };
                    offered.then_some((kind, ops))
                })
                .collect()
        };
        Self {
            conditions: kinds(RulePart::Condition, |c| Match::all(vec![c])),
            exceptions: if exact(RuleFeature::Except) {
                kinds(RulePart::Exception, |c| Match::default().except(vec![c]))
            } else {
                Vec::new()
            },
            actions: ActionKind::ALL
                .into_iter()
                .filter(|kind| {
                    sample_action(*kind, vocabulary, folder).is_some_and(|action| {
                        holds(
                            vocabulary,
                            RulePart::Action(0),
                            Match::default(),
                            Some(action),
                        )
                    })
                })
                .collect(),
            name: exact(RuleFeature::Name),
            disabled: exact(RuleFeature::Disabled),
            stop: exact(RuleFeature::Stop),
            match_any: exact(RuleFeature::MatchAny),
            order: exact(RuleFeature::Order),
        }
    }

    /// The operators offered for `kind`.
    pub(super) fn operators(list: &[(Kind, Vec<Operator>)], kind: Kind) -> Vec<Operator> {
        list.iter()
            .find(|(offered, _)| *offered == kind)
            .map(|(_, ops)| ops.clone())
            .unwrap_or_default()
    }
}

/// Whether the account keeps `part` of a rule matching `when` and doing `action` (or deleting,
/// where no action is asked about) exactly as written.
fn holds(vocabulary: &RuleVocabulary, part: RulePart, when: Match, action: Option<Action>) -> bool {
    let rule = MailRule::typed(when, vec![action.unwrap_or(Action::Discard)]);
    let plan = plan_rules(&[rule], vocabulary, PlanMode::Edit);
    plan.outcomes
        .first()
        .is_some_and(|outcome| outcome.losses.iter().all(|loss| loss.part != part))
}

/// A condition of `kind`, compared by `op`, as a probe.
fn sample(kind: Kind, op: Operator) -> Condition {
    let op = match op {
        Operator::Contains => TextOp::Contains,
        Operator::Is => TextOp::Is,
    };
    let test = || TextTest::new(op, vec!["probe".to_owned()]).expect("one value");
    let address = |field| Condition::Address {
        field,
        part: AddressPart::All,
        test: test(),
    };
    match kind {
        Kind::From => address(AddressField::From),
        Kind::To => address(AddressField::To),
        Kind::Cc => address(AddressField::Cc),
        Kind::ToOrCc => address(AddressField::ToOrCc),
        Kind::Subject => Condition::Header {
            field: HeaderField::Subject,
            test: test(),
        },
        Kind::Header => Condition::Header {
            field: HeaderField::named("X-Probe"),
            test: test(),
        },
        Kind::Body => Condition::Body(test()),
        Kind::SentToMe => Condition::SentToMe(MeField::ToOrCc),
        Kind::HasAttachment => Condition::HasAttachment,
        Kind::LargerThan => Condition::Size(SizeBound::Over(1024)),
        Kind::SmallerThan => Condition::Size(SizeBound::Under(1024)),
        Kind::ImportanceHigh => Condition::Importance(Importance::High),
        Kind::ImportanceLow => Condition::Importance(Importance::Low),
    }
}

/// An action of `kind` as a probe, as [`super::model::action_of`] would write it.
fn sample_action(
    kind: ActionKind,
    vocabulary: &RuleVocabulary,
    folder: Option<&RuleMailbox>,
) -> Option<Action> {
    let to = || vec![RuleAddress::new("probe@example.org").expect("an address")];
    let keyword = |keyword| Action::AddKeywords(BTreeSet::from([Keyword::system(keyword)]));
    Some(match kind {
        ActionKind::MoveToFolder | ActionKind::CopyToFolder => Action::FileInto {
            mailbox: folder?.clone(),
            copy: kind == ActionKind::CopyToFolder,
        },
        ActionKind::MoveToTrash => Action::FileInto {
            mailbox: RuleMailbox::Role(MailboxRole::Trash),
            copy: false,
        },
        ActionKind::MarkRead => keyword(SystemKeyword::Seen),
        ActionKind::Flag => keyword(SystemKeyword::Flagged),
        ActionKind::MarkImportanceHigh => Action::MarkImportance(Importance::High),
        ActionKind::MarkImportanceLow => Action::MarkImportance(Importance::Low),
        ActionKind::Forward
            if vocabulary.support(RuleFeature::RedirectCopy) == Some(Support::Exact) =>
        {
            Action::Redirect {
                to: to(),
                copy: true,
            }
        }
        ActionKind::Forward => Action::Forward { to: to() },
        ActionKind::Redirect => Action::Redirect {
            to: to(),
            copy: false,
        },
        ActionKind::Delete => Action::Discard,
    })
}

/// What the account would not keep of `rule`, by part, and whether it keeps the rule whole.
pub(super) fn problems(rule: &MailRule, vocabulary: &RuleVocabulary) -> (Vec<RuleLoss>, bool) {
    let plan = plan_rules(std::slice::from_ref(rule), vocabulary, PlanMode::Edit);
    plan.outcomes
        .first()
        .map_or((Vec::new(), false), |outcome| {
            (
                outcome
                    .losses
                    .iter()
                    .map(|loss| loss_view(loss.part, loss.reason))
                    .collect(),
                outcome.kept == Kept::Whole,
            )
        })
}

/// A loss as the page and the editor say it.
pub(super) fn loss_view(part: RulePart, reason: LossReason) -> RuleLoss {
    let index = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
    RuleLoss {
        part: match part {
            RulePart::Mode => RulePartView::Mode,
            RulePart::Condition(i) => RulePartView::Condition(index(i)),
            RulePart::Exception(i) => RulePartView::Exception(index(i)),
            RulePart::Action(i) => RulePartView::Action(index(i)),
            RulePart::Stop => RulePartView::Stop,
            RulePart::Enabled => RulePartView::Enabled,
            RulePart::Name => RulePartView::Name,
            RulePart::Order => RulePartView::Order,
            _ => RulePartView::Rule,
        },
        reason: match reason {
            LossReason::Approximated => RuleLossReason::Approximated,
            LossReason::MissingMailbox => RuleLossReason::MissingFolder,
            LossReason::ForwardNotAllowed => RuleLossReason::ForwardNotAllowed,
            LossReason::LimitExceeded => RuleLossReason::LimitExceeded,
            LossReason::SourceInError => RuleLossReason::InError,
            LossReason::OpaqueSource => RuleLossReason::OtherServer,
            LossReason::NotWritten => RuleLossReason::NotWritten,
            LossReason::LeftBeside => RuleLossReason::LeftBeside,
            _ => RuleLossReason::NotExpressible,
        },
    }
}

/// `rule` as the plan writes it to an account whose rules are `vocabulary`: what a write that
/// landed left there, for finding it again.
pub(super) fn planned(rule: &MailRule, vocabulary: &RuleVocabulary) -> MailRule {
    plan_rules(std::slice::from_ref(rule), vocabulary, PlanMode::Edit)
        .rules
        .into_iter()
        .next()
        .map_or_else(|| rule.clone(), |planned| planned.rule)
}
