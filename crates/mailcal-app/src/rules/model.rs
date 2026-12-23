//! Between the engine's rule model and what the page and the editor show: each part of a rule as
//! a kind with its values, and back. A part maps to a kind exactly or not at all, so a rule the
//! editor opens is written back as it was read, and a rule with a part no kind holds is never
//! opened in the editor.

use std::collections::BTreeSet;

use engine_api::{
    Action, AddressField, AddressPart, Condition, HeaderField, Importance, Keyword, LabelId,
    MailRule, Mailbox, MailboxRole as Role, Match, MatchMode, MeField, RuleAddress, RuleBody,
    RuleFeature, RuleMailbox, RuleName, RuleVocabulary, SizeBound, Support, SystemKeyword, TextOp,
    TextTest,
};
use mailcal_rules::{
    labels::LabelLook,
    mail_rules::{
        RuleActionKind as ActionKind, RuleActionSummary, RuleConditionKind as Kind,
        RuleConditionSummary, RuleSizeUnit, RuleSummary, RuleTextOperator as Operator,
    },
};

use super::{
    draft::{
        ActionRow, ConditionRow, Draft, Fresh, ReadName, size_amount as parse_amount, size_bytes,
    },
    folders, labels,
};

/// The operator a row shows for `op`; `None` for one the editor has no word for.
fn operator_of(op: TextOp) -> Option<Operator> {
    match op {
        TextOp::Contains => Some(Operator::Contains),
        TextOp::Is => Some(Operator::Is),
        TextOp::Words => Some(Operator::Words),
        _ => None,
    }
}

/// The engine's comparison for a row's `operator`.
pub(super) fn text_op(operator: Operator) -> TextOp {
    match operator {
        Operator::Contains => TextOp::Contains,
        Operator::Is => TextOp::Is,
        Operator::Words => TextOp::Words,
    }
}

/// The part of an address a row compared by `op` tests: the address itself, or, by words, the
/// address with its display name, as a search over a sender reads both (Gmail's `from:`).
pub(super) fn address_part(op: TextOp) -> AddressPart {
    if op == TextOp::Words {
        AddressPart::WithName
    } else {
        AddressPart::All
    }
}

/// A condition as a row: its kind, operator, header name and values; `None` for a part no kind
/// holds exactly.
fn condition_row(condition: &Condition) -> Option<ConditionRow> {
    let textual = |kind: Kind, test: &TextTest, header: String| {
        let operator = operator_of(test.op())?;
        Some(ConditionRow {
            kind,
            operator,
            header,
            values: test.values().to_vec(),
            unit: RuleSizeUnit::Kb,
            fresh: Fresh::default(),
            header_fresh: false,
            original: Some(condition.clone()),
        })
    };
    let fixed = |kind: Kind, values: Vec<String>, unit: RuleSizeUnit| {
        Some(ConditionRow {
            kind,
            operator: Operator::Contains,
            header: String::new(),
            values,
            unit,
            fresh: Fresh::default(),
            header_fresh: false,
            original: Some(condition.clone()),
        })
    };
    match condition {
        Condition::Header { field, test } if field.is_subject() => {
            textual(Kind::Subject, test, String::new())
        }
        Condition::Header {
            field: HeaderField::Named(name),
            test,
        } => textual(Kind::Header, test, name.clone()),
        Condition::Address { field, part, test } if *part == address_part(test.op()) => {
            let kind = match field {
                AddressField::From => Kind::From,
                AddressField::To => Kind::To,
                AddressField::Cc => Kind::Cc,
                AddressField::ToOrCc => Kind::ToOrCc,
                _ => return None,
            };
            textual(kind, test, String::new())
        }
        Condition::Body(test) => textual(Kind::Body, test, String::new()),
        Condition::SentToMe(MeField::ToOrCc) => fixed(Kind::SentToMe, Vec::new(), RuleSizeUnit::Kb),
        Condition::HasAttachment => fixed(Kind::HasAttachment, Vec::new(), RuleSizeUnit::Kb),
        Condition::Size(SizeBound::Over(bytes)) => {
            let (amount, unit) = RuleSizeUnit::largest_whole(*bytes)?;
            fixed(Kind::LargerThan, vec![amount.to_string()], unit)
        }
        Condition::Size(SizeBound::Under(bytes)) => {
            let (amount, unit) = RuleSizeUnit::largest_whole(*bytes)?;
            fixed(Kind::SmallerThan, vec![amount.to_string()], unit)
        }
        Condition::Importance(Importance::High) => {
            fixed(Kind::ImportanceHigh, Vec::new(), RuleSizeUnit::Kb)
        }
        Condition::Importance(Importance::Low) => {
            fixed(Kind::ImportanceLow, Vec::new(), RuleSizeUnit::Kb)
        }
        _ => None,
    }
}

/// An action as a row; `None` for a part no kind holds exactly.
fn action_row(
    action: &Action,
    folders: &[Mailbox],
    vocabulary: &RuleVocabulary,
) -> Option<ActionRow> {
    let row = |kind: ActionKind, folder: Option<String>, addresses: &[RuleAddress]| ActionRow {
        kind,
        folder,
        labels: Vec::new(),
        addresses: addresses.iter().map(|a| a.as_str().to_owned()).collect(),
        fresh: Fresh::default(),
        pristine: false,
        original: Some(action.clone()),
    };
    Some(match action {
        Action::FileInto {
            mailbox: RuleMailbox::Role(Role::Trash),
            copy: false,
        } => row(ActionKind::MoveToTrash, None, &[]),
        Action::FileInto { mailbox, copy } => {
            let folder = folders::shown(mailbox, folders, vocabulary).map(|folder| folder.key);
            let kind = if *copy {
                ActionKind::CopyToFolder
            } else {
                ActionKind::MoveToFolder
            };
            row(kind, folder, &[])
        }
        Action::Discard => row(ActionKind::Delete, None, &[]),
        Action::Redirect { to, copy: true } | Action::Forward { to } => {
            row(ActionKind::Forward, None, to)
        }
        Action::Redirect { to, copy: false } => row(ActionKind::Redirect, None, to),
        Action::AddKeywords(keywords) => {
            let kind = match keyword_set(keywords)? {
                SystemKeyword::Seen => ActionKind::MarkRead,
                SystemKeyword::Flagged => ActionKind::Flag,
                _ => return None,
            };
            row(kind, None, &[])
        }
        Action::AddLabels(labels) if !labels.is_empty() => ActionRow {
            labels: labels.iter().map(ToString::to_string).collect(),
            ..row(ActionKind::ApplyLabel, None, &[])
        },
        Action::MarkImportance(Importance::High) => row(ActionKind::MarkImportanceHigh, None, &[]),
        Action::MarkImportance(Importance::Low) => row(ActionKind::MarkImportanceLow, None, &[]),
        _ => return None,
    })
}

/// The one system keyword `keywords` holds, where it holds exactly one and nothing else.
fn keyword_set(keywords: &BTreeSet<Keyword>) -> Option<SystemKeyword> {
    match keywords.iter().collect::<Vec<_>>().as_slice() {
        [keyword] => keyword.as_system(),
        _ => None,
    }
}

/// `rule` as the editor shows it, or `None` where it cannot show every part: a rule kept as the
/// server's own text, one the server will not let change, or one with a part no kind holds.
pub(super) fn draft_of(
    rule: &MailRule,
    folders: &[Mailbox],
    vocabulary: &RuleVocabulary,
) -> Option<Draft> {
    let RuleBody::Typed(typed) = &rule.body else {
        return None;
    };
    if rule.read_only {
        return None;
    }
    let rows = |conditions: &[Condition]| {
        conditions
            .iter()
            .map(condition_row)
            .collect::<Option<Vec<_>>>()
    };
    Some(Draft {
        name: rule
            .name
            .as_ref()
            .map_or_default(|name| name.as_str().to_owned()),
        read_name: ReadName::AsRead(rule.name.clone()),
        enabled: rule.enabled,
        stop: typed.stop,
        match_any: typed.when.mode == MatchMode::Any,
        conditions: rows(&typed.when.conditions)?,
        exceptions: rows(&typed.when.except)?,
        actions: typed
            .actions
            .iter()
            .map(|action| action_row(action, folders, vocabulary))
            .collect::<Option<Vec<_>>>()?,
    })
}

/// `rule` part by part, as a list row summarises it; `None` for a rule kept as the server's own
/// text. A part no kind holds is summarised with no kind.
pub(super) fn summary_of(
    rule: &MailRule,
    folders: &[Mailbox],
    vocabulary: &RuleVocabulary,
    looks: &[LabelLook],
) -> Option<RuleSummary> {
    let RuleBody::Typed(typed) = &rule.body else {
        return None;
    };
    let conditions = |conditions: &[Condition]| {
        conditions
            .iter()
            .map(|condition| match condition_row(condition) {
                Some(row) => RuleConditionSummary {
                    size_unit: row.kind.is_size().then_some(row.unit),
                    size_amount: size_amount(&row),
                    kind: Some(row.kind),
                    operator: row.kind.is_text().then_some(row.operator),
                    header: (row.kind == Kind::Header).then_some(row.header),
                    values: row.values,
                },
                None => RuleConditionSummary {
                    kind: None,
                    operator: None,
                    header: None,
                    values: Vec::new(),
                    size_unit: None,
                    size_amount: None,
                },
            })
            .collect()
    };
    Some(RuleSummary {
        match_any: typed.when.mode == MatchMode::Any,
        conditions: conditions(&typed.when.conditions),
        exceptions: conditions(&typed.when.except),
        actions: typed
            .actions
            .iter()
            .map(|action| match action_row(action, folders, vocabulary) {
                Some(row) => {
                    let named = match action {
                        Action::FileInto { mailbox, .. } if row.kind.names_folder() => {
                            Some(mailbox)
                        }
                        _ => None,
                    };
                    let folder =
                        named.and_then(|mailbox| folders::shown(mailbox, folders, vocabulary));
                    let (folder_path, folder_role) = named
                        .filter(|_| folder.is_none())
                        .map_or((None, None), folders::unlisted);
                    RuleActionSummary {
                        kind: Some(row.kind),
                        takes_folder: row.kind.names_folder(),
                        folder,
                        folder_path,
                        folder_role,
                        addresses: row.addresses,
                        labels: row
                            .labels
                            .iter()
                            .map(|id| labels::shown(id, looks))
                            .collect(),
                    }
                }
                None => RuleActionSummary {
                    kind: None,
                    takes_folder: false,
                    folder: None,
                    folder_path: None,
                    folder_role: None,
                    addresses: Vec::new(),
                    labels: Vec::new(),
                },
            })
            .collect(),
        stop: typed.stop,
    })
}

/// A row's condition: what it was read as while untouched, otherwise built from what was typed;
/// `None` while a field is refused.
pub(super) fn condition_of(row: &ConditionRow) -> Option<Condition> {
    if let Some(original) = &row.original {
        return Some(original.clone());
    }
    let test = || {
        let values = row.values.iter().map(|v| v.trim().to_owned()).collect();
        TextTest::new(text_op(row.operator), values).ok()
    };
    let address = |field| {
        let test = test()?;
        Some(Condition::Address {
            field,
            part: address_part(test.op()),
            test,
        })
    };
    let size = || size_bytes(row.values.first()?, row.unit);
    match row.kind {
        Kind::From => address(AddressField::From),
        Kind::To => address(AddressField::To),
        Kind::Cc => address(AddressField::Cc),
        Kind::ToOrCc => address(AddressField::ToOrCc),
        Kind::Subject => Some(Condition::Header {
            field: HeaderField::Subject,
            test: test()?,
        }),
        Kind::Header => Some(Condition::Header {
            field: HeaderField::named(row.header.trim()),
            test: test()?,
        }),
        Kind::Body => Some(Condition::Body(test()?)),
        Kind::SentToMe => Some(Condition::SentToMe(MeField::ToOrCc)),
        Kind::HasAttachment => Some(Condition::HasAttachment),
        Kind::LargerThan => Some(Condition::Size(SizeBound::Over(size()?))),
        Kind::SmallerThan => Some(Condition::Size(SizeBound::Under(size()?))),
        Kind::ImportanceHigh => Some(Condition::Importance(Importance::High)),
        Kind::ImportanceLow => Some(Condition::Importance(Importance::Low)),
    }
}

/// A row's action, as [`condition_of`] builds a condition. A forward that keeps the message is
/// a redirect with a copy where the account holds one exactly, else the account's own forward.
pub(super) fn action_of(
    row: &ActionRow,
    folders: &[Mailbox],
    vocabulary: &RuleVocabulary,
) -> Option<Action> {
    if let Some(original) = &row.original {
        return Some(original.clone());
    }
    let to = || {
        row.addresses
            .iter()
            .map(|address| RuleAddress::new(address.trim()).ok())
            .collect::<Option<Vec<_>>>()
    };
    let folder = || folders::named_by(row.folder.as_deref()?, folders, vocabulary);
    let keyword = |keyword| Action::AddKeywords(BTreeSet::from([Keyword::system(keyword)]));
    Some(match row.kind {
        ActionKind::MoveToFolder => Action::FileInto {
            mailbox: folder()?,
            copy: false,
        },
        ActionKind::CopyToFolder => Action::FileInto {
            mailbox: folder()?,
            copy: true,
        },
        ActionKind::MoveToTrash => Action::FileInto {
            mailbox: RuleMailbox::Role(Role::Trash),
            copy: false,
        },
        ActionKind::MarkRead => keyword(SystemKeyword::Seen),
        ActionKind::Flag => keyword(SystemKeyword::Flagged),
        ActionKind::ApplyLabel => Action::AddLabels(
            row.labels
                .iter()
                .map(|id| id.parse::<LabelId>().ok())
                .collect::<Option<BTreeSet<_>>>()
                .filter(|labels| !labels.is_empty())?,
        ),
        ActionKind::MarkImportanceHigh => Action::MarkImportance(Importance::High),
        ActionKind::MarkImportanceLow => Action::MarkImportance(Importance::Low),
        ActionKind::Forward
            if vocabulary.support(RuleFeature::RedirectCopy) == Some(Support::Exact) =>
        {
            Action::Redirect {
                to: to()?,
                copy: true,
            }
        }
        ActionKind::Forward => Action::Forward { to: to()? },
        ActionKind::Redirect => Action::Redirect {
            to: to()?,
            copy: false,
        },
        ActionKind::Delete => Action::Discard,
    })
}

/// The rule `draft` writes, or `None` while a field is refused. The name is written where the
/// account keeps names, without the spaces around it, and an empty one is no name.
pub(super) fn rule_of(
    draft: &Draft,
    folders: &[Mailbox],
    vocabulary: &RuleVocabulary,
) -> Option<MailRule> {
    let conditions = |rows: &[ConditionRow]| rows.iter().map(condition_of).collect::<Option<_>>();
    let when = if draft.match_any {
        Match::any(conditions(&draft.conditions)?)
    } else {
        Match::all(conditions(&draft.conditions)?)
    }
    .except(conditions(&draft.exceptions)?);
    let actions = draft
        .actions
        .iter()
        .map(|row| action_of(row, folders, vocabulary))
        .collect::<Option<Vec<_>>>()?;
    let mut rule = MailRule::typed(when, actions);
    let name = if let ReadName::AsRead(read) = &draft.read_name {
        read.clone()
    } else {
        let name = draft.name.trim();
        (!name.is_empty() && vocabulary.support(RuleFeature::Name).is_some())
            .then(|| RuleName::new(name))
            .transpose()
            .ok()?
    };
    if let Some(name) = name {
        rule = rule.named(name);
    }
    if !draft.enabled {
        rule = rule.disabled();
    }
    if draft.stop {
        rule = rule.stopping();
    }
    Some(rule)
}

/// Whether two rules say the same: what finds the rule being edited again after the rules
/// changed elsewhere. Where each was read from is no part of what it says.
pub(super) fn same_rule(a: &MailRule, b: &MailRule) -> bool {
    a.name == b.name && a.enabled == b.enabled && a.body == b.body
}

/// A size row's number in its unit, where its value reads as one.
pub(super) fn size_amount(row: &ConditionRow) -> Option<u64> {
    row.kind
        .is_size()
        .then(|| parse_amount(row.values.first()?, row.unit))
        .flatten()
}
