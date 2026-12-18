use super::*;
use crate::label_picker::LabelState;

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

fn carrying(looks: &[LabelLook]) -> RowLabels {
    RowLabels::of(looks.to_vec())
}

fn labels(submenu: &RowSubmenu) -> Vec<(&str, LabelState)> {
    submenu
        .sections
        .iter()
        .flatten()
        .filter_map(|item| match item {
            SubmenuItem::Label(label) => Some((label.look.name.as_str(), label.state)),
            _ => None,
        })
        .collect()
}

#[test]
fn each_label_is_marked_over_every_message_and_new_and_manage_close_the_menu() {
    let (receipts, work) = (look("category:R", "Receipts"), look("category:W", "Work"));
    let (one, two) = (
        carrying(&[receipts.clone(), work.clone()]),
        carrying(std::slice::from_ref(&receipts)),
    );
    let submenu = labels_submenu("a", &[receipts, work], &[&one, &two]);
    assert_eq!(
        labels(&submenu),
        [("Receipts", LabelState::On), ("Work", LabelState::Mixed)]
    );
    assert_eq!(
        submenu.sections.last().unwrap(),
        &[SubmenuItem::NewLabel, SubmenuItem::ManageLabels]
    );
}

#[test]
fn a_label_the_list_lacks_is_listed_after_it_once() {
    let listed = [look("category:W", "Work")];
    let old = look("category:Old", "Old");
    let (one, two) = (carrying(std::slice::from_ref(&old)), carrying(&[old]));
    let submenu = labels_submenu("a", &listed, &[&one, &two]);
    assert_eq!(
        labels(&submenu),
        [("Work", LabelState::Off), ("Old", LabelState::On)]
    );
}

#[test]
fn an_account_with_no_labels_offers_new_and_manage_alone() {
    let none = carrying(&[]);
    let submenu = labels_submenu("a", &[], &[&none]);
    assert_eq!(
        submenu.sections,
        [vec![SubmenuItem::NewLabel, SubmenuItem::ManageLabels]]
    );
}

#[test]
fn a_row_keeps_every_label_it_carries_for_the_submenu() {
    let looks: Vec<LabelLook> = (0..5)
        .map(|i| look(&format!("k:{i}"), &i.to_string()))
        .collect();
    let row = RowLabels::of(looks.clone());
    assert_eq!((row.shown.len(), row.more), (3, 2));
    assert_eq!(row.all, looks);
}
