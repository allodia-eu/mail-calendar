use engine_core::mail::{LabelAxis, LabelRename, LabelSupport};

use super::*;
use crate::{
    label_name::{LabelNameProblem, LabelNameQuery},
    labels::LabelLook,
};

fn look(id: &str, name: &str) -> LabelLook {
    let (light, dark) = crate::color::neutral_swatches();
    LabelLook {
        id: id.to_owned(),
        name: name.to_owned(),
        coloured: false,
        colour: None,
        light,
        dark,
    }
}

fn ids(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

fn listed() -> Vec<LabelLook> {
    vec![look("keyword:a", "Alpha"), look("keyword:b", "Beta")]
}

#[test]
fn a_label_is_on_when_every_message_has_it_mixed_when_some_do_and_off_otherwise() {
    let carried = [ids(&["keyword:a", "keyword:b"]), ids(&["keyword:a"])];
    let picker = label_picker("acct", &listed(), &[], &carried, None);
    let states: Vec<LabelState> = picker.labels.iter().map(|l| l.state).collect();
    assert_eq!(states, [LabelState::On, LabelState::Mixed]);
    let none = label_picker("acct", &listed(), &[], &[ids(&[])], None);
    assert!(none.labels.iter().all(|l| l.state == LabelState::Off));
}

#[test]
fn pressing_adds_unless_every_message_has_the_label() {
    let carried = [ids(&["keyword:a", "keyword:b"]), ids(&["keyword:a"])];
    let picker = label_picker("acct", &listed(), &[], &carried, None);
    assert!(!picker.labels[0].adds_on_press(), "on: removes");
    assert!(picker.labels[1].adds_on_press(), "mixed: adds to the rest");
    let off = label_picker("acct", &listed(), &[], &[ids(&[])], None);
    assert!(off.labels[0].adds_on_press());
}

#[test]
fn a_label_in_use_that_the_list_lacks_is_offered_too() {
    let carried = [ids(&["keyword:ghost"])];
    let extra = [look("keyword:ghost", "ghost")];
    let picker = label_picker("acct", &listed(), &extra, &carried, None);
    let names: Vec<&str> = picker.labels.iter().map(|l| l.look.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "Beta", "ghost"]);
    assert_eq!(picker.labels[2].state, LabelState::On);
}

fn check(name: &str, max: Option<usize>) -> NewLabel {
    let mut support = LabelSupport::listed(LabelAxis::Keyword, LabelRename::OnDevice, Vec::new());
    support.max_name_len = max;
    let looks = listed();
    let reserved = vec!["Writing assistant".to_owned()];
    check_new_label(
        &LabelNameQuery {
            support: &support,
            labels: &looks,
            reserved: &reserved,
            reserved_keyword: "writing-assistant",
            tidy: None,
        },
        name,
    )
}

#[test]
fn a_new_label_name_gets_the_pages_refusals() {
    assert_eq!(check("Gamma", None), NewLabel::Create("Gamma".to_owned()));
    for (name, problem) in [
        ("   ", LabelNameProblem::Blank),
        (" Gamma", LabelNameProblem::Padded),
        ("Writing assistant", LabelNameProblem::Reserved),
    ] {
        assert_eq!(check(name, None), NewLabel::Refused(problem), "{name:?}");
    }
    assert_eq!(
        check("abcdef", Some(5)),
        NewLabel::Refused(LabelNameProblem::TooLong { max: 5 })
    );
}

#[test]
fn a_name_an_existing_label_has_applies_that_label() {
    assert_eq!(
        check("BETA", None),
        NewLabel::Existing("keyword:b".to_owned())
    );
}
