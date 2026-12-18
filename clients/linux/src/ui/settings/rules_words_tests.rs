//! What Settings → Rules says for each record the core hands it, without a display.

use mailcal_bindings::{
    RuleActionKind, RuleActionSummary, RuleConditionKind, RuleConditionSummary, RuleElsewhere,
    RuleFolder, RuleKept, RuleLoss, RuleLossReason, RulePart, RuleReceiptRow, RuleSummary,
    RuleTextOperator, RulesAccount, RulesChangeKind, RulesFailure, RulesOffer, RulesOutcome,
    RulesResult,
};

use super::{account, action, condition, outcome, part, summary};
use crate::l10n;

fn text(kind: RuleConditionKind, values: &[&str]) -> RuleConditionSummary {
    RuleConditionSummary {
        kind: Some(kind),
        operator: Some(RuleTextOperator::Contains),
        header: None,
        values: values.iter().map(|value| (*value).to_owned()).collect(),
        size_unit: None,
        size_amount: None,
    }
}

fn label(name: &str) -> mailcal_bindings::RuleLabel {
    let swatch = || mailcal_bindings::Swatch {
        background: "#eeeeee".to_owned(),
        text: "#111111".to_owned(),
        border: "#cccccc".to_owned(),
    };
    mailcal_bindings::RuleLabel {
        id: format!("category:{name}"),
        name: name.to_owned(),
        known: true,
        chosen: true,
        coloured: false,
        colour: None,
        light: swatch(),
        dark: swatch(),
    }
}

fn act(kind: Option<RuleActionKind>) -> RuleActionSummary {
    RuleActionSummary {
        kind,
        takes_folder: matches!(
            kind,
            Some(RuleActionKind::MoveToFolder | RuleActionKind::CopyToFolder)
        ),
        folder: None,
        folder_path: None,
        folder_role: None,
        addresses: Vec::new(),
        labels: Vec::new(),
    }
}

#[test]
fn a_condition_is_its_kind_with_its_values_never_a_sentence() {
    let or = l10n::rules_summary_or();
    assert_eq!(
        condition(&text(
            RuleConditionKind::From,
            &["ada@test.local", "grace@test.local"]
        )),
        format!(
            "{} {} ada@test.local {or} grace@test.local",
            l10n::rules_condition_from(),
            l10n::rules_operator_contains()
        )
    );
    let header = RuleConditionSummary {
        header: Some("X-Spam".to_owned()),
        ..text(RuleConditionKind::Header, &["yes"])
    };
    assert_eq!(
        condition(&header),
        format!(
            "{} X-Spam {} yes",
            l10n::rules_condition_header(),
            l10n::rules_operator_contains()
        )
    );
    let size = RuleConditionSummary {
        operator: None,
        size_unit: Some(mailcal_bindings::RuleSizeUnit::Kb),
        size_amount: Some(512),
        ..text(RuleConditionKind::LargerThan, &["512"])
    };
    assert_eq!(
        condition(&size),
        format!(
            "{} {}",
            l10n::rules_condition_larger_than(),
            l10n::rules_size_kb(512)
        )
    );
    let megabytes = RuleConditionSummary {
        size_unit: Some(mailcal_bindings::RuleSizeUnit::Mb),
        size_amount: Some(5),
        ..size.clone()
    };
    assert_eq!(
        condition(&megabytes),
        format!(
            "{} {}",
            l10n::rules_condition_larger_than(),
            l10n::rules_size_mb(5)
        )
    );
    let bare = RuleConditionSummary {
        operator: None,
        ..text(RuleConditionKind::HasAttachment, &[])
    };
    let not_a_number = RuleConditionSummary {
        size_amount: None,
        ..size.clone()
    };
    assert_eq!(
        condition(&not_a_number),
        format!("{} 512", l10n::rules_condition_larger_than()),
        "a size the core gives no number for is said as its text"
    );
    assert_eq!(condition(&bare), l10n::rules_condition_has_attachment());
    let unknown = RuleConditionSummary { kind: None, ..bare };
    assert_eq!(condition(&unknown), l10n::rules_summary_unknown_condition());
}

#[test]
fn a_folder_action_names_its_folder_its_path_or_says_it_is_gone() {
    let listed = RuleActionSummary {
        folder: Some(RuleFolder {
            key: "f1".to_owned(),
            name: "INBOX".to_owned(),
            path: "INBOX".to_owned(),
            role: Some(mailcal_bindings::FolderRole::Inbox),
            depth: 0,
        }),
        ..act(Some(RuleActionKind::MoveToFolder))
    };
    let nested = RuleActionSummary {
        folder: Some(RuleFolder {
            key: "f2".to_owned(),
            name: "2025".to_owned(),
            path: "Archive / 2025".to_owned(),
            role: None,
            depth: 1,
        }),
        ..act(Some(RuleActionKind::MoveToFolder))
    };
    assert_eq!(
        action(&nested),
        format!("{} Archive / 2025", l10n::rules_action_move_to_folder()),
        "a summary names a folder with the folders it sits inside"
    );
    assert_eq!(
        action(&listed),
        format!(
            "{} {}",
            l10n::rules_action_move_to_folder(),
            l10n::folder_inbox()
        ),
        "a role is named in the app's own word"
    );
    let path = RuleActionSummary {
        folder_path: Some("Lists/Rust".to_owned()),
        ..act(Some(RuleActionKind::CopyToFolder))
    };
    assert_eq!(
        action(&path),
        format!("{} Lists/Rust", l10n::rules_action_copy_to_folder())
    );
    assert_eq!(
        action(&act(Some(RuleActionKind::MoveToFolder))),
        format!(
            "{} {}",
            l10n::rules_action_move_to_folder(),
            l10n::rules_summary_unknown_folder()
        )
    );
    let archive = RuleActionSummary {
        folder_role: Some(mailcal_bindings::FolderRole::Archive),
        ..act(Some(RuleActionKind::MoveToFolder))
    };
    assert_eq!(
        action(&archive),
        format!(
            "{} {}",
            l10n::rules_action_move_to_folder(),
            l10n::folder_archive()
        ),
        "a role no single folder holds is named as that role's folder"
    );
    let forward = RuleActionSummary {
        addresses: vec!["a@test.local".to_owned(), "b@test.local".to_owned()],
        ..act(Some(RuleActionKind::Forward))
    };
    assert_eq!(
        action(&forward),
        format!(
            "{} a@test.local, b@test.local",
            l10n::rules_action_forward()
        )
    );
    let applies = RuleActionSummary {
        labels: vec![label("Work"), label("Receipts")],
        ..act(Some(RuleActionKind::ApplyLabel))
    };
    assert_eq!(
        action(&applies),
        format!("{} Work, Receipts", l10n::rules_action_apply_label())
    );
    assert_eq!(
        action(&act(Some(RuleActionKind::MarkRead))),
        l10n::rules_action_mark_read()
    );
    assert_eq!(action(&act(None)), l10n::rules_summary_unknown_action());
}

#[test]
fn a_summary_says_each_list_on_a_line_and_the_mode_only_for_several_conditions() {
    let every = RuleSummary {
        match_any: false,
        conditions: Vec::new(),
        exceptions: Vec::new(),
        actions: vec![act(Some(RuleActionKind::Flag))],
        stop: false,
    };
    assert_eq!(
        summary(&every),
        [
            l10n::rules_summary_every_message().to_owned(),
            l10n::rules_summary_then(l10n::rules_action_flag()),
        ]
    );
    let from = text(RuleConditionKind::From, &["ada@test.local"]);
    let subject = text(RuleConditionKind::Subject, &["invoice"]);
    let several = RuleSummary {
        match_any: true,
        conditions: vec![from.clone(), subject.clone()],
        exceptions: vec![subject.clone()],
        stop: true,
        ..every.clone()
    };
    let lines = summary(&several);
    assert_eq!(
        lines,
        [
            l10n::rules_summary_when_any(&format!(
                "{} · {}",
                condition(&from),
                condition(&subject)
            )),
            l10n::rules_summary_except(&condition(&subject)),
            l10n::rules_summary_then_stop(l10n::rules_action_flag()),
        ],
        "stop is said on the Then line"
    );
    let one = RuleSummary {
        conditions: vec![from.clone()],
        ..every.clone()
    };
    assert_eq!(
        summary(&one)[0],
        l10n::rules_summary_when(&condition(&from))
    );
    // A part not filled in yet is left out (`docs/mail-rules.md` rule 12): no Then line without
    // an action.
    let unfinished = RuleSummary {
        conditions: vec![from.clone()],
        actions: Vec::new(),
        ..every
    };
    assert_eq!(
        summary(&unfinished),
        [l10n::rules_summary_when(&condition(&from))]
    );
}

#[test]
fn the_picker_says_what_an_account_offers_only_where_it_is_not_rules() {
    let with = |offer| RulesAccount {
        account_id: "a1".to_owned(),
        email: "ada@test.local".to_owned(),
        offer,
    };
    assert_eq!(account(&with(RulesOffer::Offered)), "ada@test.local");
    for (offer, said) in [
        (RulesOffer::NotOffered, l10n::rules_offer_not_offered()),
        (RulesOffer::NotConnected, l10n::rules_offer_not_connected()),
        (RulesOffer::NotKnownYet, l10n::rules_offer_not_known_yet()),
    ] {
        assert_eq!(account(&with(offer)), format!("ada@test.local · {said}"));
    }
}

#[test]
fn a_rule_is_asked_about_by_its_name_where_it_has_one() {
    assert_eq!(
        super::delete_title(Some("News")),
        l10n::rules_delete_title_named("News")
    );
    assert_eq!(super::delete_title(None), l10n::rules_delete_title());
}

#[test]
fn a_rule_without_a_name_is_titled_by_what_it_does() {
    let from = text(RuleConditionKind::From, &["bob"]);
    let flag = act(Some(RuleActionKind::Flag));
    let summary = RuleSummary {
        match_any: false,
        conditions: vec![from.clone(), text(RuleConditionKind::Subject, &["x"])],
        exceptions: Vec::new(),
        actions: vec![flag.clone(), act(Some(RuleActionKind::MarkRead))],
        stop: false,
    };
    assert_eq!(
        super::title(None, Some(&summary)),
        l10n::rules_title_unnamed(&condition(&from), &action(&flag)),
        "its first condition and its first action"
    );
    let every = RuleSummary {
        conditions: Vec::new(),
        ..summary.clone()
    };
    assert_eq!(
        super::title(Some(""), Some(&every)),
        l10n::rules_title_unnamed(l10n::rules_summary_every_message(), &action(&flag))
    );
    assert_eq!(super::title(Some("News"), Some(&summary)), "News");
    assert_eq!(super::title(None, None), l10n::rules_unnamed());
    assert_eq!(
        super::operator(RuleTextOperator::Words),
        l10n::rules_operator_words()
    );
}

#[test]
fn a_part_is_counted_from_one() {
    assert_eq!(
        part(RulePart::Condition { index: 0 }),
        l10n::rules_part_condition("1")
    );
    assert_eq!(
        part(RulePart::Action { index: 2 }),
        l10n::rules_part_action("3")
    );
    assert_eq!(part(RulePart::Order), l10n::rules_part_order());
}

#[test]
fn each_outcome_is_said_with_what_the_account_did_not_keep() {
    let said = |result| {
        outcome(&RulesOutcome {
            serial: 1,
            transient: false,
            change: RulesChangeKind::Save,
            result,
        })
    };
    assert_eq!(
        said(RulesResult::Saved {
            not_kept: Vec::new()
        }),
        [l10n::rules_outcome_saved()]
    );
    let losses = said(RulesResult::Saved {
        not_kept: vec![RuleReceiptRow {
            position: 2,
            name: None,
            kept: RuleKept::Reduced,
            losses: vec![RuleLoss {
                part: RulePart::Action { index: 0 },
                reason: RuleLossReason::ForwardNotAllowed,
            }],
        }],
    });
    assert_eq!(
        losses,
        [
            l10n::rules_outcome_saved_with_losses().to_owned(),
            l10n::rules_receipt_line(&l10n::rules_receipt_rule("3"), l10n::rules_kept_reduced()),
            l10n::rules_loss_line(
                &l10n::rules_part_action("1"),
                l10n::rules_loss_forward_not_allowed()
            ),
        ]
    );
    assert_eq!(
        said(RulesResult::ChangedElsewhere {
            edited: RuleElsewhere::Removed
        }),
        [
            l10n::rules_outcome_changed_elsewhere(),
            l10n::rules_outcome_edited_gone()
        ]
    );
    assert_eq!(
        said(RulesResult::ChangedElsewhere {
            edited: RuleElsewhere::Changed
        }),
        [
            l10n::rules_outcome_changed_elsewhere(),
            l10n::rules_elsewhere_changed()
        ]
    );
    assert_eq!(
        said(RulesResult::ChangedElsewhere {
            edited: RuleElsewhere::Untouched
        }),
        [l10n::rules_outcome_changed_elsewhere()]
    );
    assert_eq!(
        said(RulesResult::AccountGone),
        [l10n::rules_outcome_account_gone()]
    );
    assert_eq!(
        said(RulesResult::MayHaveSaved),
        [l10n::rules_outcome_may_have_saved()]
    );
    assert_eq!(
        said(RulesResult::Refused {
            failure: RulesFailure::StorageFull
        }),
        [
            l10n::rules_outcome_not_saved(),
            l10n::rules_failure_storage_full()
        ]
    );
}
