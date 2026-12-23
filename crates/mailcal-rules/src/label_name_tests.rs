use engine_core::mail::{LabelAxis, LabelRename, LabelSupport};

use super::*;
use crate::color::neutral_swatches;

fn look(id: &str, name: &str) -> LabelLook {
    let (light, dark) = neutral_swatches();
    LabelLook {
        id: id.to_owned(),
        name: name.to_owned(),
        coloured: false,
        colour: None,
        light,
        dark,
    }
}

fn outlook() -> LabelSupport {
    LabelSupport::listed(LabelAxis::Category, LabelRename::Retag, Vec::new())
}

fn gmail() -> LabelSupport {
    LabelSupport::listed(LabelAxis::Mailbox, LabelRename::InPlace, Vec::new())
        .with_nesting('/')
        .with_max_name_len(10)
}

fn check(
    support: &LabelSupport,
    labels: &[LabelLook],
    name: &str,
    renaming: Option<&str>,
) -> Result<(), LabelNameProblem> {
    let reserved = vec!["Writing assistant".to_owned()];
    check_label_name(
        &LabelNameQuery {
            support,
            labels,
            reserved: &reserved,
            reserved_keyword: "writing-assistant",
            tidy: None,
        },
        name,
        renaming,
    )
}

#[test]
fn a_blank_or_padded_name_is_refused() {
    assert_eq!(
        check(&outlook(), &[], "  ", None),
        Err(LabelNameProblem::Blank)
    );
    assert_eq!(
        check(&outlook(), &[], "", None),
        Err(LabelNameProblem::Blank)
    );
    assert_eq!(
        check(&outlook(), &[], " Work", None),
        Err(LabelNameProblem::Padded)
    );
    assert_eq!(
        check(&outlook(), &[], "Work ", None),
        Err(LabelNameProblem::Padded)
    );
}

#[test]
fn a_name_over_the_accounts_limit_is_refused_by_characters() {
    assert_eq!(check(&gmail(), &[], "abcdefghij", None), Ok(()));
    assert_eq!(
        check(&gmail(), &[], "abcdefghijk", None),
        Err(LabelNameProblem::TooLong { max: 10 })
    );
    assert_eq!(check(&gmail(), &[], "éééééééééé", None), Ok(()));
}

#[test]
fn a_name_another_label_has_is_taken_ignoring_case() {
    let labels = [look("category:Work", "Work")];
    assert_eq!(
        check(&outlook(), &labels, "work", None),
        Err(LabelNameProblem::Taken)
    );
    assert_eq!(check(&outlook(), &labels, "Home", None), Ok(()));
}

#[test]
fn a_label_may_keep_its_own_name_and_may_change_its_case_where_the_account_allows() {
    let labels = [look("mailbox:a", "Work"), look("mailbox:b", "Home")];
    assert_eq!(check(&gmail(), &labels, "Work", Some("mailbox:a")), Ok(()));
    assert_eq!(check(&gmail(), &labels, "WORK", Some("mailbox:a")), Ok(()));
    assert_eq!(
        check(&gmail(), &labels, "home", Some("mailbox:a")),
        Err(LabelNameProblem::Taken)
    );
}

#[test]
fn a_rename_that_only_changes_case_is_refused_where_a_label_is_its_name() {
    let labels = [look("category:Work", "Work")];
    assert_eq!(
        check(&outlook(), &labels, "WORK", Some("category:Work")),
        Err(LabelNameProblem::CaseOnly)
    );
    assert_eq!(
        check(&outlook(), &labels, "Work", Some("category:Work")),
        Ok(())
    );
}

#[test]
fn a_name_the_app_reserves_is_refused_ignoring_case() {
    assert_eq!(
        check(&outlook(), &[], "writing ASSISTANT", None),
        Err(LabelNameProblem::Reserved)
    );
    assert_eq!(
        check(
            &gmail().with_max_name_len(225),
            &[],
            "Writing assistant",
            None
        ),
        Err(LabelNameProblem::Reserved)
    );
}

#[test]
fn a_nested_gmail_name_needs_no_label_above_it() {
    assert_eq!(check(&gmail(), &[], "a/b", None), Ok(()));
}

#[test]
fn on_a_keyword_account_a_name_minting_a_keyword_that_is_taken_is_taken() {
    let labels = [look("keyword:foo_bar", "Foo Bar")];
    let keywords = LabelSupport::keywords();
    assert_eq!(
        check(&keywords, &labels, "foo_bar", None),
        Err(LabelNameProblem::Taken)
    );
    assert_eq!(
        check(&keywords, &labels, "FOO BAR", None),
        Err(LabelNameProblem::Taken)
    );
    assert_eq!(check(&keywords, &labels, "Other", None), Ok(()));
}

#[test]
fn on_a_keyword_account_the_apps_own_keyword_and_the_protocols_are_refused() {
    let keywords = LabelSupport::keywords();
    assert_eq!(
        check(&keywords, &[], "writing-assistant", None),
        Err(LabelNameProblem::Reserved)
    );
    assert_eq!(
        check(&keywords, &[], "$seen", None),
        Err(LabelNameProblem::Unusable)
    );
}

#[test]
fn renaming_on_a_keyword_account_is_a_change_of_what_this_device_shows() {
    let labels = [look("keyword:foo", "foo")];
    assert_eq!(
        check(
            &LabelSupport::keywords(),
            &labels,
            "Foo!",
            Some("keyword:foo")
        ),
        Ok(())
    );
}
