//! A key for each rule that stays the same across reads for as long as the rule does the same:
//! what a client keeps list identity and focus by, where a row's `id` names it for intents in one
//! listing only. Derived from what the rule does (its conditions, exceptions, mode, actions and
//! stop) and its place among rules that do the same, never from the listing, its name or its
//! switch, so a toggle or a rename keeps the key.

use core::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};

use engine_api::{Action, Condition, HeaderField, MailRule, RuleBody, RuleMailbox, TextTest};

/// Each rule's key, in order.
pub(super) fn keys(rules: &[MailRule]) -> Vec<String> {
    let contents: Vec<String> = rules.iter().map(content).collect();
    contents
        .iter()
        .enumerate()
        .map(|(index, said)| {
            let occurrence = contents[..index]
                .iter()
                .filter(|other| *other == said)
                .count();
            let mut hasher = DefaultHasher::new();
            said.hash(&mut hasher);
            format!("{:016x}-{occurrence}", hasher.finish())
        })
        .collect()
}

/// What `rule` does, as one text: equal for two rules exactly when they do the same, whatever
/// each is called and whether it runs.
fn content(rule: &MailRule) -> String {
    let mut out = String::new();
    match &rule.body {
        RuleBody::Typed(typed) => {
            let _ = write!(out, "{:?}\u{1e}{}\u{1e}", typed.when.mode, typed.stop);
            for condition in &typed.when.conditions {
                write_condition(&mut out, condition);
            }
            out.push('\u{1d}');
            for condition in &typed.when.except {
                write_condition(&mut out, condition);
            }
            out.push('\u{1d}');
            for action in &typed.actions {
                write_action(&mut out, action);
            }
        }
        RuleBody::Opaque(raw) => out.push_str(raw.text()),
        _ => out.push('?'),
    }
    out
}

fn write_test(out: &mut String, test: &TextTest) {
    let _ = write!(out, "{:?}", test.op());
    for value in test.values() {
        let _ = write!(out, "\u{1f}{value}");
    }
}

fn write_condition(out: &mut String, condition: &Condition) {
    match condition {
        Condition::Header { field, test } => {
            let name = match field {
                HeaderField::Named(name) => name.as_str(),
                _ => "Subject",
            };
            let _ = write!(out, "h{name}:");
            write_test(out, test);
        }
        Condition::Address { field, part, test } => {
            let _ = write!(out, "a{field:?}{part:?}:");
            write_test(out, test);
        }
        Condition::Body(test) => {
            out.push('b');
            write_test(out, test);
        }
        Condition::Native(native) => {
            let _ = write!(out, "n{:?}{}", native.kind, native.raw);
        }
        // The rest show every value in their `Debug`: a field, a size, an importance.
        other => {
            let _ = write!(out, "{other:?}");
        }
    }
    out.push('\u{1e}');
}

fn write_action(out: &mut String, action: &Action) {
    match action {
        Action::FileInto { mailbox, copy } => {
            let folder = match mailbox {
                RuleMailbox::Id(id) => id.as_str().to_owned(),
                RuleMailbox::Path(path) => path.as_str().to_owned(),
                other => format!("{other:?}"),
            };
            let _ = write!(out, "f{copy}:{folder}");
        }
        Action::Redirect { to, copy } => {
            let _ = write!(out, "r{copy}");
            for address in to {
                let _ = write!(out, "\u{1f}{}", address.as_str());
            }
        }
        Action::Forward { to } => {
            out.push('w');
            for address in to {
                let _ = write!(out, "\u{1f}{}", address.as_str());
            }
        }
        Action::AddKeywords(keywords) => {
            out.push('k');
            for keyword in keywords {
                let _ = write!(out, "\u{1f}{}", keyword.as_str());
            }
        }
        Action::AddLabels(labels) => {
            out.push('l');
            for label in labels {
                let _ = write!(out, "\u{1f}{label}");
            }
        }
        Action::Native(native) => {
            let _ = write!(out, "n{:?}{}", native.kind, native.raw);
        }
        // The rest show every value in their `Debug`: deleting, an importance.
        other => {
            let _ = write!(out, "{other:?}");
        }
    }
    out.push('\u{1e}');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::tests::rule;

    #[test]
    fn a_key_follows_what_a_rule_says_not_where_it_is_and_tells_equal_rules_apart() {
        let first = keys(&[rule("news"), rule("bank")]);
        let moved = keys(&[rule("bank"), rule("news")]);
        assert_eq!(first[0], moved[1]);
        assert_eq!(first[1], moved[0]);
        let twins = keys(&[rule("news"), rule("news")]);
        assert_ne!(twins[0], twins[1]);
    }

    #[test]
    fn a_toggle_or_a_rename_keeps_the_key() {
        let first = keys(&[rule("news"), rule("bank")]);
        assert_eq!(keys(&[rule("news").disabled(), rule("bank")]), first);
        let renamed = rule("news").named(engine_api::RuleName::new("Newsletters").unwrap());
        assert_eq!(keys(&[renamed, rule("bank")]), first);
        let mut unnamed = rule("news");
        unnamed.name = None;
        assert_eq!(keys(&[unnamed, rule("bank")])[0], first[0]);
    }
}
