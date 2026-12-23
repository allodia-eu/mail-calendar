//! Labels on the row menu and the command bar: offered where the account offers labels, over
//! rows of one account, acting on the rows (`docs/labels.md`, "Applying").

use mailcal_rules::{
    AccountOffers, Command, MenuRow, MessageKind, RowAction, RowMenu, RowMenuItem,
};

use super::{
    row_menu_with_rules_of,
    tests::{mail, threaded_in},
};
use crate::{command_bar_offering_of, view::MailboxListSnapshot};

fn thread(id: &str) -> MenuRow {
    MenuRow::Thread {
        account: "a".to_owned(),
        thread_id: id.to_owned(),
    }
}

fn message(key: &str) -> MenuRow {
    MenuRow::Message {
        account: "a".to_owned(),
        key: key.to_owned(),
    }
}

fn inbox() -> MailboxListSnapshot {
    threaded_in(
        "inbox",
        &[
            mail("r1", "inbox", 0, "t", MessageKind::Received),
            mail("s1", "sent", 10, "t", MessageKind::Sent),
            mail("x1", "inbox", 4, "x", MessageKind::Received),
            mail("x2", "inbox", 5, "x", MessageKind::Received),
        ],
    )
}

fn offering(labels: bool) -> AccountOffers<'static> {
    // A function item cannot borrow a runtime flag, so the two answers are two statics.
    if labels {
        AccountOffers {
            rules: &|_| false,
            labels: &|_| Some(Vec::new()),
        }
    } else {
        AccountOffers::NONE
    }
}

fn labels_item(menu: &RowMenu) -> Option<&RowMenuItem> {
    menu.sections
        .iter()
        .flatten()
        .find(|item| item.action == RowAction::Labels)
}

#[test]
fn a_single_row_offers_labels_beside_read_and_flag_where_the_account_offers_them() {
    let menu = row_menu_with_rules_of(&inbox(), &[message("x1")], false, offering(true));
    let item = labels_item(&menu).expect("Labels is offered");
    assert!(item.enabled);
    assert_eq!(item.target.as_ref().map(|t| t.key.as_str()), Some("x1"));
    let section = menu
        .sections
        .iter()
        .find(|section| section.iter().any(|i| i.action == RowAction::Labels))
        .unwrap();
    assert!(
        section
            .iter()
            .any(|i| i.action == RowAction::Flag || i.action == RowAction::Unflag)
    );
}

#[test]
fn a_conversation_row_and_a_selection_act_on_the_rows() {
    let on_thread = row_menu_with_rules_of(&inbox(), &[thread("t")], false, offering(true));
    assert_eq!(labels_item(&on_thread).unwrap().target, None);
    let several = row_menu_with_rules_of(
        &inbox(),
        &[message("x1"), message("x2")],
        false,
        offering(true),
    );
    assert_eq!(labels_item(&several).unwrap().target, None);
}

#[test]
fn labels_are_left_out_where_the_account_offers_none() {
    let menu = row_menu_with_rules_of(&inbox(), &[message("x1")], false, offering(false));
    assert!(labels_item(&menu).is_none());
}

#[test]
fn a_selection_over_two_accounts_offers_no_labels() {
    let other = MenuRow::Message {
        account: "b".to_owned(),
        key: "y1".to_owned(),
    };
    let mut elsewhere = mail("y1", "inbox", 5, "y", MessageKind::Received);
    let mut row = (*elsewhere.row).clone();
    row.account = engine_core::ids::AccountId::try_from("b").unwrap();
    elsewhere.row = std::sync::Arc::new(row);
    let snapshot = threaded_in(
        "inbox",
        &[
            mail("x1", "inbox", 4, "x", MessageKind::Received),
            elsewhere,
        ],
    );
    let menu = row_menu_with_rules_of(&snapshot, &[message("x1"), other], false, offering(true));
    assert!(labels_item(&menu).is_none());
}

#[test]
fn the_desktop_bar_keeps_labels_in_its_overflow_menu() {
    let bar = command_bar_offering_of(&inbox(), &[message("x1")], true, offering(true));
    let commands: Vec<Command> = bar.menu.iter().map(|item| item.command).collect();
    assert_eq!(
        commands,
        [
            Command::Act(RowAction::Labels),
            Command::Act(RowAction::MarkAsSpam)
        ]
    );
    assert!(bar.menu[0].enabled);
}

#[test]
fn the_bar_leaves_labels_out_where_none_are_offered_and_shows_it_disabled_with_no_selection() {
    let none = command_bar_offering_of(&inbox(), &[message("x1")], true, offering(false));
    assert_eq!(none.menu.len(), 1);
    let idle = command_bar_offering_of(&inbox(), &[], true, offering(false));
    assert_eq!(idle.menu[0].command, Command::Act(RowAction::Labels));
    assert!(!idle.menu[0].enabled);
}

#[test]
fn a_phones_selection_bar_ends_with_labels_where_offered() {
    let bar = command_bar_offering_of(&inbox(), &[message("x1")], false, offering(true));
    let last = bar.sections[0].last().unwrap();
    assert_eq!(last.command, Command::Act(RowAction::Labels));
    let without = command_bar_offering_of(&inbox(), &[message("x1")], false, offering(false));
    assert_eq!(without.sections[0].len(), 5);
}

#[test]
fn a_conversations_labels_submenu_marks_each_label_over_all_its_messages() {
    let work = mailcal_rules::labels::LabelLook {
        id: "category:Work".to_owned(),
        name: "Work".to_owned(),
        coloured: false,
        colour: None,
        light: mailcal_rules::color::neutral_swatches().0,
        dark: mailcal_rules::color::neutral_swatches().1,
    };
    let mut snapshot = inbox();
    for row in &mut snapshot.rows {
        if let mailcal_rules::SnapshotRow::Thread(thread) = row
            && thread.thread_id == "x"
        {
            thread.messages[0].labels = mailcal_rules::RowLabels::of(vec![work.clone()]);
        }
    }
    let offers = AccountOffers {
        rules: &|_| false,
        labels: &|_| {
            Some(vec![mailcal_rules::labels::LabelLook {
                id: "category:Work".to_owned(),
                name: "Work".to_owned(),
                coloured: false,
                colour: None,
                light: mailcal_rules::color::neutral_swatches().0,
                dark: mailcal_rules::color::neutral_swatches().1,
            }])
        },
    };
    let menu = row_menu_with_rules_of(&snapshot, &[thread("x")], false, offers);
    let submenu = labels_item(&menu).unwrap().submenu.as_ref().unwrap();
    let mailcal_rules::SubmenuItem::Label(label) = &submenu.sections[0][0] else {
        panic!("the first item is a label");
    };
    assert_eq!(label.look, work);
    assert_eq!(label.state, mailcal_rules::LabelState::Mixed);
    let bar = command_bar_offering_of(&snapshot, &[thread("x")], true, offers);
    assert_eq!(bar.menu[0].submenu.as_ref(), Some(submenu));
}
