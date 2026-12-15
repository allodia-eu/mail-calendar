//! Settings → Labels' three parts, each drawn on its own so a redraw of one never takes a control
//! from under a press on another: the account picker, what the last change came to, and the
//! selected account's state or its labels with exactly the controls each row offers.

use std::rc::Rc;

use adw::prelude::*;
use mailcal_bindings::{
    ControlState, LabelRow, LabelsIntent, LabelsKept, LabelsListState, LabelsOutcome, LabelsPage,
    LabelsWork,
};

use crate::{
    l10n,
    ui::{
        controls, icons, label_chip, label_words,
        mailbox::plain_text_row,
        settings::{
            group,
            per_account::{self, note},
        },
    },
};

/// What the page's controls ask for. Each of the four that open a question is told the id of the
/// label it is about, and the dialog reads the rest from the core.
pub(super) struct Actions {
    pub(super) send: Rc<dyn Fn(LabelsIntent)>,
    /// New label.
    pub(super) create: Rc<dyn Fn()>,
    pub(super) rename: Rc<dyn Fn(String)>,
    pub(super) recolour: Rc<dyn Fn(String)>,
    pub(super) delete: Rc<dyn Fn(String)>,
}

/// Whether work runs on the page: some control on it runs, or a change or a read is under way.
pub(super) fn runs(page: &LabelsPage) -> bool {
    let rows = page
        .labels
        .iter()
        .flat_map(|label| [label.rename, label.recolour, label.delete])
        .flatten();
    [Some(page.picker), page.add]
        .into_iter()
        .flatten()
        .chain(rows)
        .any(|control| control.running)
}

/// The refresh the picker's row carries: held while a change is written, and running while the
/// account is read.
fn refresh_control(page: &LabelsPage) -> ControlState {
    ControlState {
        enabled: page.picker.enabled,
        running: page.work == Some(LabelsWork::Reading),
    }
}

/// The picker, when any account is used for mail: every account with what it offers, and
/// Refresh beside it.
pub(super) fn picker(part: &gtk::Box, page: &LabelsPage, actions: &Actions) {
    let accounts = page
        .accounts
        .iter()
        .map(|account| {
            (
                account.account_id.clone(),
                per_account::account_label(&account.email, label_words::offer(account.offer)),
            )
        })
        .collect();
    let (select, refresh) = (actions.send.clone(), actions.send.clone());
    per_account::picker(
        part,
        per_account::Picker {
            name: "labels",
            title: l10n::labels_account(),
            accounts,
            selected: page.selected.as_deref(),
            control: page.picker,
            refresh_label: l10n::labels_refresh(),
            refresh: refresh_control(page),
        },
        move |account| select(LabelsIntent::SelectAccount { account }),
        move || refresh(LabelsIntent::Refresh),
    );
}

/// What the last change came to, a line, where it lasts; drawn as an error where it did not go as
/// asked. A transient outcome is a toast instead, and takes no line.
pub(super) fn outcome(part: &gtk::Box, outcome: Option<&LabelsOutcome>) {
    if let Some(outcome) = outcome.filter(|outcome| !outcome.transient) {
        per_account::outcome_line(
            part,
            &[label_words::outcome(outcome)],
            label_words::is_failure(outcome),
        );
    }
}

/// The selected account's state, or its labels.
pub(super) fn list(part: &gtk::Box, page: &LabelsPage, actions: &Actions) {
    match page.state {
        LabelsListState::NoAccounts => part.append(&note(l10n::labels_no_accounts())),
        LabelsListState::Loading => part.append(&per_account::loading(l10n::labels_loading())),
        LabelsListState::NotConnected => part.append(&note(l10n::labels_not_connected())),
        LabelsListState::NotOffered => part.append(&note(l10n::labels_not_offered())),
        LabelsListState::Failed => {
            let failed = group(l10n::labels_read_failed(), "");
            let send = actions.send.clone();
            let again = controls::button(
                l10n::labels_try_again(),
                ControlState {
                    enabled: page.picker.enabled,
                    running: false,
                },
                false,
                move || send(LabelsIntent::Refresh),
            );
            again.set_widget_name("labels-try-again");
            again.set_halign(gtk::Align::Start);
            failed.add(&again);
            part.append(&failed);
        }
        LabelsListState::Listed => listed(part, page, actions),
    }
}

/// The selected account's labels, sorted by name, then New label.
fn listed(part: &gtk::Box, page: &LabelsPage, actions: &Actions) {
    if page.kept == LabelsKept::Device {
        part.append(&note(l10n::labels_kept_on_device()));
    }
    let list = adw::PreferencesGroup::new();
    if page.labels.is_empty() && page.creating.is_empty() {
        list.add(&text_row(l10n::labels_empty()));
    }
    for label in &page.labels {
        list.add(&label_row(label, actions));
    }
    for name in &page.creating {
        list.add(&creating_row(name));
    }
    part.append(&list);
    if let Some(add) = page.add {
        let create = actions.create.clone();
        let new = controls::button(l10n::labels_new(), add, false, move || create());
        new.add_css_class("suggested-action");
        new.set_halign(gtk::Align::Start);
        new.set_widget_name("labels-new");
        part.append(&new);
    }
}

/// A label asked for and not made yet: its name, waiting for the account.
fn creating_row(name: &str) -> adw::ActionRow {
    let row = text_row(name);
    row.set_subtitle(l10n::labels_waiting());
    row.add_suffix(&adw::Spinner::new());
    row
}

/// One label: its look, and exactly the controls the core offers it. While a change to it waits
/// for the account the row says so and the core holds its controls.
fn label_row(label: &LabelRow, actions: &Actions) -> adw::ActionRow {
    let row = text_row("");
    row.add_prefix(&label_chip::plain(&label.look));
    if label.waiting {
        row.set_subtitle(l10n::labels_waiting());
        row.add_suffix(&adw::Spinner::new());
    }
    let id = label.look.id.clone();
    let name = |control: &str| format!("labels-{id}-{control}");
    let buttons = [
        (
            label.recolour,
            icons::LABEL_COLOUR,
            l10n::labels_colour(),
            "colour",
            &actions.recolour,
        ),
        (
            label.rename,
            icons::LABEL_RENAME,
            l10n::labels_rename(),
            "rename",
            &actions.rename,
        ),
        (
            label.delete,
            icons::REMOVE,
            l10n::labels_delete(),
            "delete",
            &actions.delete,
        ),
    ];
    for (control, icon, words, key, ask) in buttons {
        let Some(control) = control else {
            continue;
        };
        let (ask, target) = (ask.clone(), id.clone());
        let button = controls::icon_button(icon, words, control, move || ask(target.clone()));
        button.set_widget_name(&name(key));
        row.add_suffix(&button);
    }
    row
}

/// A row whose title is text somebody else may have written, so it is never parsed as markup.
fn text_row(title: &str) -> adw::ActionRow {
    let row = plain_text_row();
    row.set_title(title);
    row
}

/// The name of the labels control that holds the focus, so a redraw can put it back.
pub(super) fn focused_control(window: &gtk::Window) -> Option<String> {
    let name = GtkWindowExt::focus(window)?.widget_name().to_string();
    name.starts_with("labels-").then_some(name)
}

/// Puts the focus on the control under `root` named `name`, when it is still drawn.
pub(super) fn focus_named(root: &gtk::Box, name: &str) {
    fn find(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
        if widget.widget_name() == name {
            return Some(widget.clone());
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            if let Some(found) = find(&next, name) {
                return Some(found);
            }
            child = next.next_sibling();
        }
        None
    }
    if let Some(found) = find(root.upcast_ref(), name) {
        found.grab_focus();
    }
}
