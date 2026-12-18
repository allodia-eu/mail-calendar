//! The Labels submenu (`docs/labels.md`, rule 27): drawn as the core gives it, a pick sending what
//! the picker's row sends.
//!
//! Called from the crate's single `gtk::init` test (see [`crate::ui::mailbox::tests`]).

use std::{cell::Cell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{
    LabelLook, LabelState, MessageLabelsIntent, PickerLabel, RowSubmenu, SelectedRow, SubmenuItem,
    SubmenuSection, Swatch,
};

use super::{SubmenuInput, draw};
use crate::ui::{AppInput, label_picker::LabelInput};

pub(crate) fn label(id: &str, state: LabelState) -> PickerLabel {
    let swatch = || Swatch {
        background: "#eeeeee".to_owned(),
        text: "#111111".to_owned(),
        border: "#cccccc".to_owned(),
    };
    PickerLabel {
        look: LabelLook {
            id: format!("category:{id}"),
            name: id.to_owned(),
            coloured: false,
            colour: None,
            light: swatch(),
            dark: swatch(),
        },
        state,
        adds_on_press: state != LabelState::On,
    }
}

pub(crate) fn submenu() -> RowSubmenu {
    RowSubmenu {
        sections: vec![
            SubmenuSection {
                items: vec![
                    SubmenuItem::Label {
                        label: label("Work", LabelState::On),
                    },
                    SubmenuItem::Label {
                        label: label("Banking", LabelState::Mixed),
                    },
                ],
            },
            SubmenuSection {
                items: vec![SubmenuItem::NewLabel, SubmenuItem::ManageLabels],
            },
        ],
    }
}

fn children(menu: &gtk::Box) -> Vec<gtk::Widget> {
    let mut children = Vec::new();
    let mut child = menu.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        children.push(widget);
    }
    children
}

/// What the submenu sent, read behind a sentinel so a missing pick fails rather than blocks.
fn sent(
    sender: &relm4::Sender<AppInput>,
    receiver: &relm4::Receiver<AppInput>,
) -> Vec<SubmenuInput> {
    sender.emit(AppInput::KeepEditing);
    let mut picks = Vec::new();
    while let Some(input) = receiver.recv_sync() {
        match input {
            AppInput::KeepEditing => break,
            AppInput::Label(LabelInput::Submenu(pick)) => picks.push(pick),
            _ => {}
        }
    }
    picks
}

/// The submenu stands where the menu's items stood: a way back, then each section after a
/// separator. A label is checked, unchecked or mixed as the core marks it, and a press sends the
/// picker row's intent; Manage labels… names the rows' account.
pub(crate) fn a_submenu_draws_the_cores_and_a_pick_sends_its_intent() {
    let (sender, receiver) = relm4::channel::<AppInput>();
    let menu = gtk::Box::new(gtk::Orientation::Vertical, 0);
    menu.append(&gtk::Button::with_label("Delete"));
    let rows = vec![SelectedRow::Message {
        account: "outlook".to_owned(),
        key: "m1".to_owned(),
    }];
    let went_back = Rc::new(Cell::new(0));
    let counting = Rc::clone(&went_back);
    draw(
        &menu,
        &submenu(),
        &rows,
        Some(Rc::new(move || counting.set(counting.get() + 1))),
        &sender,
    );

    let drawn = children(&menu);
    assert_eq!(
        drawn.len(),
        7,
        "back, two sections of two, a separator before each"
    );
    assert!(drawn[1].is::<gtk::Separator>() && drawn[4].is::<gtk::Separator>());
    let work = drawn[2].clone().downcast::<gtk::CheckButton>().unwrap();
    let banking = drawn[3].clone().downcast::<gtk::CheckButton>().unwrap();
    assert!(work.is_active() && !work.is_inconsistent());
    assert!(
        banking.is_inconsistent(),
        "a label some rows carry is drawn mixed"
    );

    drawn[0]
        .clone()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    assert_eq!(went_back.get(), 1);

    banking.set_active(true);
    work.set_active(false);
    drawn[6]
        .clone()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    let picks = sent(&sender, &receiver);
    assert!(
        matches!(
            picks.as_slice(),
            [
                SubmenuInput::Apply(MessageLabelsIntent::Set { add: on, remove: none, .. }),
                SubmenuInput::Apply(MessageLabelsIntent::Set { add: none_added, remove: off, .. }),
                SubmenuInput::Manage { account },
            ] if on == &["category:Banking"] && none.is_empty()
                && none_added.is_empty() && off == &["category:Work"]
                && account == "outlook"
        ),
        "a mixed label goes on, an applied one comes off, Manage names the account"
    );
}
