//! Settings → Labels as it is put together: every control held while work runs, a waiting label's
//! controls held, a control the account does not offer absent, and the name check answered.

use mailcal_app::labels_page::LabelsIntent as AppIntent;
use mailcal_viewmodel::{color::neutral_swatches, labels::LabelLook, labels_page as vm};

use super::{
    LabelNameCheck, LabelNameProblem, LabelsIntent, LabelsListState, LabelsResult, convert,
};
use crate::ControlState;

const FREE: ControlState = ControlState {
    enabled: true,
    running: false,
};
const HELD: ControlState = ControlState {
    enabled: false,
    running: false,
};

fn row(id: &str, waiting: bool, can_recolour: bool) -> vm::LabelRowView {
    let (light, dark) = neutral_swatches();
    vm::LabelRowView {
        look: LabelLook {
            id: id.to_owned(),
            name: id.to_owned(),
            coloured: false,
            colour: None,
            light,
            dark,
        },
        waiting,
        can_rename: true,
        can_recolour,
        can_delete: true,
    }
}

fn view(held: bool) -> vm::LabelsView {
    vm::LabelsView {
        accounts: vec![vm::LabelsAccountRow {
            account_id: "a".to_owned(),
            email: "a@x.test".to_owned(),
            offer: vm::LabelsOffer::Offered,
        }],
        selected: Some("a".to_owned()),
        state: vm::LabelsListState::Listed,
        labels: vec![row("keyword:a", false, false), row("keyword:b", true, true)],
        creating: vec!["New".to_owned()],
        can_add: !held,
        colours: Vec::new(),
        max_name_len: Some(225),
        kept: vm::LabelsKept::Device,
        delete_note: vm::LabelDeleteNote::ForgetsDeviceName,
        work: held.then_some(vm::LabelsWork::Reading),
        held,
        picker_held: held,
        outcome: None,
    }
}

#[test]
fn a_free_page_offers_every_control_the_account_offers() {
    let page = convert::page(view(false));
    assert_eq!(page.picker, FREE);
    assert_eq!(page.refresh, FREE);
    assert_eq!(page.add, Some(FREE));
    let a = &page.labels[0];
    assert_eq!(
        (a.rename, a.recolour, a.delete),
        (Some(FREE), None, Some(FREE))
    );
    assert_eq!(page.max_name_len, Some(225));
    assert_eq!(page.creating, ["New"]);
}

#[test]
fn work_that_runs_holds_every_control() {
    let page = convert::page(view(true));
    assert_eq!(page.picker, HELD);
    assert_eq!(
        page.refresh,
        ControlState {
            enabled: false,
            running: true,
        },
        "the read the held page waits on spins on Refresh"
    );
    assert_eq!(page.add, Some(HELD));
    assert_eq!(page.labels[0].rename, Some(HELD));
}

#[test]
fn a_label_a_change_waits_on_is_held_and_says_so() {
    let page = convert::page(view(false));
    let b = &page.labels[1];
    assert!(b.waiting);
    assert_eq!(
        (b.rename, b.recolour, b.delete),
        (Some(HELD), Some(HELD), Some(HELD))
    );
    assert_eq!(page.labels[0].rename, Some(FREE));
}

#[test]
fn an_account_that_offers_nothing_has_no_new_label() {
    let mut empty = view(false);
    empty.state = vm::LabelsListState::NotOffered;
    empty.can_add = false;
    empty.labels.clear();
    let page = convert::page(empty);
    assert_eq!(page.state, LabelsListState::NotOffered);
    assert_eq!(page.add, None);
}

#[test]
fn a_refusal_reaches_the_client_as_a_reason() {
    let result: LabelsResult =
        vm::LabelsResult::Refused(vm::LabelNameProblem::TooLong { max: 10 }).into();
    assert_eq!(
        result,
        LabelsResult::Refused {
            problem: LabelNameProblem::TooLong { max: 10 }
        }
    );
    assert_eq!(
        convert::name_check(Err(vm::LabelNameProblem::Taken)),
        LabelNameCheck::Refused {
            problem: LabelNameProblem::Taken
        }
    );
    assert_eq!(convert::name_check(Ok(())), LabelNameCheck::Valid);
}

#[test]
fn an_intent_is_the_cores() {
    let intent: AppIntent = LabelsIntent::Rename {
        label: "keyword:a".into(),
        name: "A".into(),
    }
    .into();
    assert_eq!(
        intent,
        AppIntent::Rename {
            label: "keyword:a".into(),
            name: "A".into()
        }
    );
}
