//! A count that moves is drawn on the row that is there; a tree that changes shape is drawn
//! again (`docs/folder-pane.md`, rule 37).

use std::collections::HashMap;

use adw::prelude::*;

use super::{
    refresh,
    tests::{rows, two_accounts},
};
use crate::ui::{AppInput, folder_actions::name_check, mailbox::tests::rendered_labels};

/// Keeps a pane up to date the way the shell does, and answers the rows it holds.
struct Pane {
    list: gtk::ListBox,
    drawn: Option<super::FolderPaneRendering>,
    sender: relm4::Sender<AppInput>,
    _receiver: relm4::Receiver<AppInput>,
}

impl Pane {
    fn new() -> Self {
        let (sender, receiver) = relm4::channel::<AppInput>();
        Self {
            list: gtk::ListBox::new(),
            drawn: None,
            sender,
            _receiver: receiver,
        }
    }

    fn show(&mut self, snapshot: &mailcal_bindings::MailboxListSnapshot) {
        refresh(
            &self.list,
            &mut self.drawn,
            snapshot,
            &HashMap::new(),
            &name_check(None),
            &self.sender,
        );
    }

    fn rows(&self) -> Vec<gtk::ListBoxRow> {
        rows(&self.list)
    }
}

fn badge_text(row: &gtk::ListBoxRow) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![row.clone().upcast::<gtk::Widget>()];
    while let Some(widget) = stack.pop() {
        if widget.widget_name() == "pane-unread-badge" && widget.is_visible() {
            found.extend(rendered_labels(&widget));
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            stack.push(node.clone());
            child = node.next_sibling();
        }
    }
    found
}

/// Prints what a count change costs on an account of 62 folders, drawn again and updated.
fn count_change_cost() {
    let mut snapshot = two_accounts();
    snapshot.account_folders[0].folders = (0..62)
        .map(|index| {
            super::tests::folder(&format!("f{index}"), &format!("Folder {index}"), None, 5)
        })
        .collect();
    let mut pane = Pane::new();
    pane.show(&snapshot);
    let mut millis = Vec::new();
    for round in 1..=21_u32 {
        for folder in &mut snapshot.account_folders[0].folders {
            folder.unread = round;
        }
        let started = std::time::Instant::now();
        pane.show(&snapshot);
        millis.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    millis.sort_by(f64::total_cmp);
    eprintln!(
        "BENCH folder pane count change, 62 folders: median {:.2} ms",
        millis[10]
    );
}

pub(crate) fn a_count_change_updates_the_badges_and_keeps_the_rows() {
    if std::env::var_os("MAILCAL_BENCH").is_some() {
        count_change_cost();
    }
    let mut pane = Pane::new();
    pane.show(&two_accounts());
    let before = pane.rows();
    // Group, All Inboxes, acct-1 + 3 folders, acct-2 + 1 folder.
    assert_eq!(before.len(), 8);
    assert_eq!(
        badge_text(&before[4]),
        Vec::<String>::new(),
        "Sent has none"
    );

    let mut counted = two_accounts();
    counted.account_folders[0].folders[0].unread = 546;
    counted.account_folders[0].folders[1].unread = 4;
    counted.account_folders[1].folders[0].unread = 0;
    counted.unified_unread = 546;
    pane.show(&counted);

    let after = pane.rows();
    assert_eq!(
        before, after,
        "a count change drew the pane's rows again instead of their badges"
    );
    assert_eq!(badge_text(&after[1]), ["546"], "the unified Inbox");
    assert_eq!(badge_text(&after[3]), ["546"], "the first account's Inbox");
    assert_eq!(
        badge_text(&after[4]),
        ["4"],
        "a badge arriving where there was none"
    );
    assert_eq!(badge_text(&after[5]), ["3"], "a count that did not move");
    assert_eq!(
        badge_text(&after[7]),
        Vec::<String>::new(),
        "no badge at zero"
    );

    // The same snapshot again is nothing to do, and a changed tree draws new rows.
    pane.show(&counted);
    assert_eq!(pane.rows(), after);
    let mut collapsed = two_accounts();
    collapsed.accounts[0].expanded = false;
    pane.show(&collapsed);
    assert_eq!(
        pane.rows().len(),
        5,
        "a shut tree takes its folders off screen"
    );
    assert_ne!(pane.rows()[..2], after[..2], "and the pane is drawn again");
}
