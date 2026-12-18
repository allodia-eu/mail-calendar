use std::collections::BTreeMap;

use engine_core::mail::{Label, LabelAxis, LabelId, LabelMailboxes, LabelRename, LabelSupport};

use super::*;
use crate::labels::LocalLabel;

fn id(text: &str) -> LabelId {
    text.parse().unwrap()
}

fn keyword_account(names: &[(&str, &str)]) -> AccountLabels {
    let labels: Vec<Label> = names
        .iter()
        .map(|(key, name)| Label::new(id(&format!("keyword:{key}")), *name))
        .collect();
    AccountLabels::new(
        &labels,
        LabelSupport::keywords(),
        BTreeMap::new(),
        LabelMailboxes::default(),
    )
}

#[test]
fn a_rows_labels_follow_the_accounts_order_by_name() {
    let account = keyword_account(&[("b", "Bills"), ("a", "alpha"), ("c", "Cats")]);
    let ids = [id("keyword:c"), id("keyword:b"), id("keyword:a")];
    let names: Vec<String> = account.looks_of(&ids).into_iter().map(|l| l.name).collect();
    assert_eq!(names, ["alpha", "Bills", "Cats"]);
}

#[test]
fn a_label_the_list_does_not_know_is_shown_by_its_text() {
    let account = keyword_account(&[("a", "alpha")]);
    let looks = account.looks_of(&[id("keyword:ghost")]);
    assert_eq!(looks.len(), 1);
    assert_eq!(looks[0].id, "keyword:ghost");
    assert_eq!(looks[0].name, "ghost");
}

#[test]
fn an_unlisted_label_takes_the_name_this_device_keeps() {
    let labels = [Label::new(id("keyword:ghost"), "ghost")];
    let local = BTreeMap::from([(
        "keyword:ghost".to_owned(),
        LocalLabel {
            name: Some("Spooky".to_owned()),
            colour: None,
        },
    )]);
    let account = AccountLabels::new(
        &labels[..0],
        LabelSupport::keywords(),
        local,
        LabelMailboxes::default(),
    );
    assert_eq!(account.looks_of(&[id("keyword:ghost")])[0].name, "Spooky");
}

#[test]
fn an_unlisted_category_is_neutral_on_an_account_that_colours_by_its_list() {
    let support = LabelSupport::listed(LabelAxis::Category, LabelRename::Retag, Vec::new());
    let account = AccountLabels::new(&[], support, BTreeMap::new(), LabelMailboxes::default());
    let look = &account.looks_of(&[id("category:Red")])[0];
    assert_eq!(look.name, "Red");
    assert!(!look.coloured);
}

#[test]
fn a_row_shows_three_labels_and_counts_the_rest() {
    let account = keyword_account(&[("a", "a"), ("b", "b"), ("c", "c"), ("d", "d"), ("e", "e")]);
    let ids: Vec<LabelId> = ["a", "b", "c", "d", "e"]
        .iter()
        .map(|k| id(&format!("keyword:{k}")))
        .collect();
    let shown = RowLabels::of(account.looks_of(&ids));
    assert_eq!(shown.shown.len(), ROW_LABELS_SHOWN);
    assert_eq!(shown.more, 2);
    let few = RowLabels::of(account.looks_of(&ids[..2]));
    assert_eq!((few.shown.len(), few.more), (2, 0));
}

#[test]
fn a_header_shows_every_label() {
    let account = keyword_account(&[("a", "a"), ("b", "b"), ("c", "c"), ("d", "d")]);
    let ids: Vec<LabelId> = ["a", "b", "c", "d"]
        .iter()
        .map(|k| id(&format!("keyword:{k}")))
        .collect();
    assert_eq!(account.looks_of(&ids).len(), 4);
}

#[test]
fn a_hidden_label_is_neither_listed_nor_drawn_on_a_row() {
    let account = keyword_account(&[("a", "alpha"), ("mark", "mark")])
        .hiding(|id| id.to_string() == "keyword:mark");
    assert_eq!(account.listed().len(), 1);
    let looks = account.looks_of(&[id("keyword:mark"), id("keyword:a")]);
    assert_eq!(looks.len(), 1);
    assert_eq!(looks[0].id, "keyword:a");
}
