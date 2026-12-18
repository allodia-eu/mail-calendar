//! Folder-pane regressions, including GTK checks run by the crate's single `gtk::init` test.

use std::collections::HashMap;

use adw::prelude::*;
use mailcal_bindings::{
    AccountFolderRow, AccountRow, FolderRole, FolderRow, MailboxListSnapshot, NoticeSeverity,
    QueuedRow, QueuedState,
};

use super::{
    FolderPaneRendering, FolderPaneSelection, SidebarTarget, render, select_snapshot_row, width,
};
use crate::{
    l10n,
    ui::{
        AppInput, folder_pane_rows::role_icon, mailbox::tests::rendered_labels,
        model::empty_mailbox, notice_rules::AccountMark,
    },
};

#[path = "folder_pane_group_tests.rs"]
mod group;
#[path = "folder_pane_tree_tests.rs"]
mod tree;
pub(crate) use group::the_unified_scope_is_an_expandable_group_with_an_inbox_child;
pub(crate) use tree::{
    a_folder_chevron_toggles_without_navigating,
    a_nested_folder_is_indented_and_a_shut_one_is_not_drawn,
};

pub(super) fn folder(key: &str, name: &str, role: Option<FolderRole>, unread: u32) -> FolderRow {
    FolderRow {
        key: key.to_owned(),
        name: name.to_owned(),
        role,
        unread,
        parent: None,
        depth: 0,
        has_children: false,
        expanded: false,
        visible: true,
        pending: false,
        in_trash: false,
        delete: mailcal_bindings::FolderDelete::Trash,
        editable: false,
        accepts_folders: false,
        accepts_messages: false,
    }
}

fn account(id: &str, email: &str, expanded: bool) -> AccountRow {
    AccountRow {
        id: id.to_owned(),
        email: email.to_owned(),
        name: String::new(),
        expanded,
    }
}

/// Two accounts, each with a tree, and neither of them the selected one; the shape the pane got
/// wrong everywhere before this contract: a folder key is unique only *within* an account, so
/// both trees hold an `inbox`.
pub(super) fn two_accounts() -> MailboxListSnapshot {
    MailboxListSnapshot {
        accounts: vec![
            account("acct-1", "eva.jansen@example.test", true),
            account("acct-2", "Research & Development", true),
        ],
        account_folders: vec![
            AccountFolderRow {
                account_id: "acct-1".to_owned(),
                manages_folders: false,
                folders: vec![
                    folder("inbox", "INBOX", Some(FolderRole::Inbox), 545),
                    folder("sent", "Sent Items", Some(FolderRole::Sent), 0),
                    folder("custom", "Sales & Marketing", None, 3),
                ],
            },
            AccountFolderRow {
                account_id: "acct-2".to_owned(),
                manages_folders: false,
                folders: vec![folder("inbox", "INBOX", Some(FolderRole::Inbox), 7)],
            },
        ],
        unified_unread: 552,
        ..empty_mailbox()
    }
}

fn pane_with_marks(
    snapshot: &MailboxListSnapshot,
    marks: &HashMap<String, AccountMark>,
) -> (gtk::ListBox, relm4::Receiver<AppInput>) {
    let list = gtk::ListBox::new();
    let (sender, receiver) = relm4::channel::<AppInput>();
    let check = crate::ui::folder_actions::name_check(None);
    render(&list, snapshot, marks, &check, &sender);
    (list, receiver)
}

fn pane(snapshot: &MailboxListSnapshot) -> (gtk::ListBox, relm4::Receiver<AppInput>) {
    pane_with_marks(snapshot, &HashMap::new())
}

fn marked(account: &str) -> HashMap<String, AccountMark> {
    HashMap::from([(
        account.to_owned(),
        AccountMark {
            severity: NoticeSeverity::Degraded,
            label: l10n::notices_account_count(2),
            detail: "first\nsecond".to_owned(),
        },
    )])
}

pub(super) fn rows(list: &gtk::ListBox) -> Vec<gtk::ListBoxRow> {
    let mut found = Vec::new();
    let mut child = list.first_child();
    while let Some(node) = child {
        if let Some(row) = node.downcast_ref::<gtk::ListBoxRow>() {
            found.push(row.clone());
        }
        child = node.next_sibling();
    }
    found
}

/// The whole pane's text, row by row; what is actually on screen, not what we asked for.
fn shown(list: &gtk::ListBox) -> Vec<String> {
    rows(list)
        .iter()
        .flat_map(|row| rendered_labels(row.upcast_ref::<gtk::Widget>()))
        .filter(|text| !text.is_empty())
        .collect()
}

/// Every account's folders, at once, with the app's own names and the server's counts; and no
/// badge where there is nothing truthful to show.
pub(crate) fn the_pane_draws_every_account_its_folders_and_its_counts() {
    let snapshot = two_accounts();
    let (list, _receiver) = pane(&snapshot);
    let text = shown(&list);

    // Rule 1: the second account's tree is on screen even though neither is selected.
    assert_eq!(
        text.iter().filter(|entry| *entry == "Inbox").count(),
        3,
        "the unified and both accounts' inboxes must be on screen at once: {text:?}"
    );
    // Rule 12: the app's word, not the server's: `INBOX` and `Sent Items` are gone.
    assert!(
        !text
            .iter()
            .any(|entry| entry == "INBOX" || entry == "Sent Items"),
        "a role-bearing folder takes the app's name: {text:?}"
    );
    // …and a folder the user made keeps the name the user gave it.
    assert!(
        text.iter().any(|entry| entry == "Sales & Marketing"),
        "a custom folder keeps the server's name: {text:?}"
    );
    // Rules 5 and 7: the folder's own count, and the unified row's sum of the inboxes.
    assert!(text.iter().any(|entry| entry == "545"), "{text:?}");
    assert!(text.iter().any(|entry| entry == "552"), "{text:?}");
    // Rule 6: nothing at zero. Sent is the only row with a zero count, so a stray "0" could
    // only have come from it.
    assert!(
        !text.iter().any(|entry| entry == "0"),
        "a zero count draws no badge at all: {text:?}"
    );

    // Rule 4: a shut account takes its folders off screen, and leaves its neighbour's alone.
    let mut collapsed = two_accounts();
    collapsed.accounts[0].expanded = false;
    let (list, _receiver) = pane(&collapsed);
    let text = shown(&list);
    assert_eq!(
        text.iter().filter(|entry| *entry == "Inbox").count(),
        2,
        "only the unified Inbox and the open account's folders are drawn: {text:?}"
    );
    assert!(
        !text.iter().any(|entry| entry == "Sales & Marketing"),
        "a shut tree takes every one of its folders with it: {text:?}"
    );
    assert!(
        text.iter().any(|entry| entry == "eva.jansen@example.test"),
        "the account itself stays: {text:?}"
    );
}

/// An address and a folder name are the server's text: a bare ampersand must reach the screen,
/// and must not be parsed on the way there.
///
/// The rendering assertions cannot see the second half. A row built as
/// `.title(…).use_markup(false)` still reads back correctly: libadwaita re-applies the labels
/// when the flag flips: but has already logged a `Failed to set text … from markup` warning into
/// the diagnostic log a user attaches to a support request. The warning is the only observable.
pub(crate) fn a_server_named_row_is_never_parsed_as_markup() {
    let (list, records) = crate::ui::mailbox::tests::glib_records(|| pane(&two_accounts()).0);
    assert!(
        !records.iter().any(|line| line.contains("from markup")),
        "no row may parse the server's text as markup: {records:?}"
    );
    let text = shown(&list);
    assert!(
        text.iter().any(|entry| entry == "Research & Development"),
        "an address with an ampersand must render in full: {text:?}"
    );

    let mut hostile = two_accounts();
    hostile.account_folders[0].folders[2].name = "<b>Wire transfer</b>".to_owned();
    let (list, _receiver) = pane(&hostile);
    let text = shown(&list);
    assert!(
        text.iter().any(|entry| entry == "<b>Wire transfer</b>"),
        "a markup-shaped folder name is shown, never applied: {text:?}"
    );
}

/// A notice marks only the account it is about, never its folders or a healthy neighbour
/// (`docs/notices.md` rule 6): a few words on one line under the address.
pub(crate) fn only_the_account_a_notice_is_about_carries_its_mark() {
    let (list, _receiver) = pane_with_marks(&two_accounts(), &marked("acct-2"));
    let pane_rows = rows(&list);
    let subtitle = |index: usize| {
        pane_rows[index]
            .downcast_ref::<adw::ActionRow>()
            .and_then(adw::prelude::ActionRowExt::subtitle)
            .map_or_default(|text| text.to_string())
    };

    assert_eq!(
        subtitle(6),
        l10n::notices_account_count(2),
        "the affected account"
    );
    let row = pane_rows[6]
        .downcast_ref::<adw::ActionRow>()
        .expect("an account row");
    assert_eq!(row.subtitle_lines(), 1, "never wrapping");
    assert_eq!(subtitle(2), "", "a healthy account carries no mark");
    assert_eq!(
        subtitle(7),
        "",
        "the mark belongs to the account, not its inbox"
    );
}

#[test]
fn a_role_with_no_icon_of_its_own_takes_the_plain_folder() {
    assert_eq!(role_icon(None), role_icon(Some(&FolderRole::Other)));
    assert_eq!(role_icon(None), role_icon(Some(&FolderRole::Important)));
    assert_ne!(role_icon(Some(&FolderRole::Inbox)), role_icon(None));
    assert_ne!(
        role_icon(Some(&FolderRole::Junk)),
        role_icon(Some(&FolderRole::Trash))
    );
}

#[test]
fn the_pane_is_rebuilt_when_a_tree_opens_or_a_count_moves() {
    let snapshot = two_accounts();
    let key = FolderPaneRendering::new(&snapshot, &HashMap::new());
    assert_eq!(
        key,
        FolderPaneRendering::new(&two_accounts(), &HashMap::new())
    );

    // Expansion and the counts change nothing about a row's *text*, so a key without them
    // leaves a shut tree drawn open and a stale badge on screen.
    let mut collapsed = two_accounts();
    collapsed.accounts[0].expanded = false;
    assert_ne!(key, FolderPaneRendering::new(&collapsed, &HashMap::new()));

    let mut counted = two_accounts();
    counted.account_folders[0].folders[0].unread = 546;
    assert_ne!(key, FolderPaneRendering::new(&counted, &HashMap::new()));

    let mut unified = two_accounts();
    unified.unified_unread = 0;
    assert_ne!(key, FolderPaneRendering::new(&unified, &HashMap::new()));

    let mut collapsed_unified = two_accounts();
    collapsed_unified.unified_expanded = false;
    assert_ne!(
        key,
        FolderPaneRendering::new(&collapsed_unified, &HashMap::new())
    );

    // Selection moves among the existing rows. Rebuilding the whole tree here puts that work
    // ahead of the message list on every folder switch.
    let mut selected = two_accounts();
    selected.selected_account = Some("acct-1".to_owned());
    selected.selected = Some("inbox".to_owned());
    assert_eq!(key, FolderPaneRendering::new(&selected, &HashMap::new()));

    assert_ne!(
        key,
        FolderPaneRendering::new(&two_accounts(), &marked("acct-1")),
        "a notices signal must redraw the account's mark without rebuilding the mail list"
    );

    // A queued send appears in no account's tree, so without the count in the key the Outbox row
    // never arrives on screen at all: the message queues, the core publishes it, and the pane
    // decides nothing changed.
    let mut queued = two_accounts();
    queued.outbox = vec![QueuedRow {
        account: "acct-1".to_owned(),
        op: 1,
        to: "ada@example.test".to_owned(),
        subject: "Lunch".to_owned(),
        state: QueuedState::Waiting,
        attempts: 1,
        detail: None,
        editable: true,
    }];
    assert_ne!(
        key,
        FolderPaneRendering::new(&queued, &HashMap::new()),
        "the Outbox row has to be drawn, and taken away again once the queue empties"
    );
}

#[test]
fn the_pane_width_stays_between_its_floor_and_what_the_window_can_spare() {
    // Room to spare: the stored width is honoured.
    assert_eq!(width::clamp(320, 1280), 320);
    assert_eq!(width::clamp(width::MIN - 40, 1280), width::MIN);
    assert_eq!(width::clamp(width::MAX + 200, 2560), width::MAX);
    // The mail beside it keeps its minimum, whatever was stored.
    assert_eq!(width::clamp(560, 900), 900 - width::MIN_CONTENT);
    // A window too narrow for both floors keeps the pane at its own rather than taking the
    // folder tree away; and never asks for a clamp whose bounds have crossed.
    assert_eq!(width::clamp(400, 600), width::MIN);
    assert_eq!(width::clamp(400, 0), width::MIN);
}

/// The pane shows where the core says we are, and every row says which account it belongs to.
///
/// The second half is the one that looks fine until it is used: every provider calls its inbox
/// `inbox`, so a row that dispatched the key alone would resolve it against whichever account
/// happened to be selected and quietly open the wrong mailbox.
pub(crate) fn the_pane_marks_where_the_core_says_we_are() {
    let mut snapshot = two_accounts();
    snapshot.selected_account = Some("acct-2".to_owned());
    snapshot.selected = Some("inbox".to_owned());
    let (list, receiver) = pane(&snapshot);

    // [All Accounts, Inbox, acct-1, its three folders, acct-2, its inbox]; the last row is the one
    // the core has selected, and it is *not* the identically named row four above it.
    let pane_rows = rows(&list);
    assert_eq!(pane_rows.len(), 8, "every tree is drawn");
    assert_eq!(
        list.selected_row().as_ref(),
        pane_rows.last(),
        "the selected folder's own row carries the mark"
    );

    let row = pane_rows[7]
        .downcast_ref::<adw::ActionRow>()
        .expect("a pane row is an ActionRow");
    row.activatable_widget()
        .and_downcast::<gtk::Button>()
        .expect("a folder row has a native primary action")
        .emit_clicked();
    match receiver.recv_sync().expect("activating a row dispatches") {
        AppInput::ActivateSidebar(target) => assert_eq!(
            target,
            super::SidebarTarget::Folder {
                account: "acct-2".to_owned(),
                key: "inbox".to_owned(),
            },
            "a folder row names its own account, never the selected one"
        ),
        other => panic!("activating a folder row must navigate to it: {other:?}"),
    }

    // The chevron opens a tree; it does not navigate. A different message entirely, which is
    // what keeps a click on it from moving the selection off the folder being read.
    let chevron = buttons(pane_rows[6].upcast_ref::<gtk::Widget>())
        .into_iter()
        .find(|button| {
            button
                .icon_name()
                .is_some_and(|name| name.starts_with("pan-"))
        })
        .expect("an account row carries its disclosure control");
    chevron.emit_clicked();
    match receiver.recv_sync().expect("the chevron dispatches") {
        AppInput::SetAccountExpanded { account, expanded } => {
            assert_eq!(account, "acct-2");
            assert!(!expanded, "an open tree's chevron shuts it");
        }
        other => panic!("the chevron may only change expansion: {other:?}"),
    }

    // Nothing selected in the core is the unified view, and the pane says so.
    let (list, _receiver) = pane(&two_accounts());
    assert_eq!(
        list.selected_row().as_ref(),
        rows(&list).get(1),
        "the unified Inbox is marked while no account is selected"
    );
}

/// Moving between folders changes only the selected existing row. In particular, the duplicate
/// Inbox under the other account must not be selected and no row widget may be replaced.
pub(crate) fn moving_the_selection_reuses_the_pane() {
    let snapshot = two_accounts();
    let (list, _receiver) = pane(&snapshot);
    let before = rows(&list);

    let mut selected = snapshot;
    selected.selected_account = Some("acct-2".to_owned());
    selected.selected = Some("inbox".to_owned());
    select_snapshot_row(&list, &selected);

    let after = rows(&list);
    assert_eq!(before, after, "selection must not replace pane rows");
    assert_eq!(
        list.selected_row().as_ref(),
        after.last(),
        "the folder is resolved within its own account"
    );
}

/// GTK moves the mark on press, before the core publishes the matching snapshot. An unrelated
/// shell render in that interval must not put the mark back on the previous folder.
pub(crate) fn an_optimistic_click_is_not_undone_by_the_previous_snapshot() {
    let snapshot = two_accounts();
    let (list, _receiver) = pane(&snapshot);
    let mut selection = FolderPaneSelection::default();
    selection.sync(&list, &snapshot);

    let clicked = rows(&list)[7].clone();
    list.select_row(Some(&clicked));
    selection.sync(&list, &snapshot);

    assert_eq!(
        list.selected_row().as_ref(),
        Some(&clicked),
        "the user's immediate selection stands until the snapshot changes"
    );
}

pub(crate) fn folder_rows_expose_their_navigation_as_a_semantic_action() {
    let (sender, receiver) = relm4::channel::<AppInput>();
    let row = crate::ui::folder_pane_rows::pane_row(
        crate::ui::icons::FOLDER,
        "Archive",
        &crate::ui::folder_pane_rows::disclosure_slot(),
        &sender,
        &SidebarTarget::Folder {
            account: "account".to_owned(),
            key: "archive".to_owned(),
        },
    );
    let action = row
        .activatable_widget()
        .and_downcast::<gtk::Button>()
        .expect("a folder row has a native primary action");
    // The action is the row's own icon, so no arrow is drawn beside a folder: the only chevron in
    // the pane opens or shuts a tree.
    assert!(
        action.child().and_downcast::<gtk::Image>().is_some(),
        "the folder's icon carries the action"
    );
    assert!(
        !action.can_target() && !action.is_focusable(),
        "a click and the keyboard reach the row, never a control of the icon's own"
    );
    assert!(
        buttons(row.upcast_ref::<gtk::Widget>())
            .iter()
            .all(|button| button.icon_name().as_deref() != Some(crate::ui::icons::NEXT)),
        "no arrow beside a row that opens nothing"
    );
    action.emit_clicked();
    assert!(matches!(
        receiver.recv_sync(),
        Some(AppInput::ActivateSidebar(SidebarTarget::Folder { account, key }))
            if account == "account" && key == "archive"
    ));
}

/// Every `GtkButton` under `root`, in tree order.
fn buttons(root: &gtk::Widget) -> Vec<gtk::Button> {
    let mut found = Vec::new();
    if let Some(button) = root.downcast_ref::<gtk::Button>() {
        found.push(button.clone());
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        found.extend(buttons(&node));
        child = node.next_sibling();
    }
    found
}
