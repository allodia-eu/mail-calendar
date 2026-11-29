//! Settings → Rules' three parts, each drawn on its own so a redraw of one never takes a control
//! from under a press on another: the account picker, what the last change came to, and the
//! selected account's state or its rules with exactly the controls each row offers.

use std::rc::Rc;

use adw::prelude::*;
use mailcal_bindings::{
    ControlState, RuleRow, RulesIntent, RulesListState, RulesOutcome, RulesPage, RulesRemedy,
};

use super::words;
use crate::{
    l10n,
    ui::{
        controls, icons,
        mailbox::plain_text_row,
        settings::{group, group_titled},
    },
};

/// What the page's controls ask for.
pub(super) struct Actions {
    pub(super) send: Rc<dyn Fn(RulesIntent)>,
    /// A deletion of the rule with this id and name, which is asked first.
    pub(super) delete: Rc<dyn Fn(String, Option<String>)>,
    /// Signs the selected account in again, as its page does.
    pub(super) sign_in: Rc<dyn Fn(String)>,
    /// Where the browser sign-in waits, with its Cancel, while it waits for the selected account.
    pub(super) waiting: Rc<dyn Fn() -> Option<adw::ActionRow>>,
}

/// Whether work runs on the page: some control on it runs.
pub(super) fn runs(page: &RulesPage) -> bool {
    let rows = page.rules.iter().flat_map(|rule| {
        [
            rule.toggle,
            rule.edit,
            rule.move_up,
            rule.move_down,
            rule.delete,
        ]
    });
    [Some(page.picker), Some(page.refresh), page.add]
        .into_iter()
        .chain(rows)
        .flatten()
        .any(|control| control.running)
}

/// The picker, when any account is used for mail: every account with what it offers, and
/// Refresh beside it.
pub(super) fn picker(part: &gtk::Box, page: &RulesPage, actions: &Actions) {
    if page.accounts.is_empty() {
        return;
    }
    let group = adw::PreferencesGroup::new();
    let labels = page.accounts.iter().map(words::account).collect::<Vec<_>>();
    let labels = labels.iter().map(String::as_str).collect::<Vec<_>>();
    let selected = page
        .accounts
        .iter()
        .position(|account| Some(&account.account_id) == page.selected.as_ref())
        .and_then(|index| u32::try_from(index).ok())
        .unwrap_or_default();
    let ids = page
        .accounts
        .iter()
        .map(|account| account.account_id.clone())
        .collect::<Vec<_>>();
    let send = actions.send.clone();
    let row = controls::combo_row(
        l10n::rules_account(),
        &labels,
        selected,
        page.picker,
        move |index| {
            if let Some(account) = ids.get(index as usize) {
                send(RulesIntent::SelectAccount {
                    account: account.clone(),
                });
            }
        },
    );
    row.set_widget_name("rules-account");
    // Refresh reads the account picked here again, so it sits on its row, drawn as the record
    // says whatever the account's state.
    let send = actions.send.clone();
    let refresh = controls::button(l10n::rules_refresh(), page.refresh, false, move || {
        send(RulesIntent::Refresh);
    });
    refresh.set_widget_name("rules-refresh");
    row.add_suffix(&refresh);
    group.add(&row);
    part.append(&group);
}

/// What the last change came to, a line each, where it lasts; drawn as an error where it did not
/// go as asked. A transient outcome is a toast instead, and takes no line.
pub(super) fn outcome(part: &gtk::Box, outcome: Option<&RulesOutcome>) {
    if let Some(outcome) = outcome.filter(|outcome| !outcome.transient) {
        let label = wrapped(&words::outcome(outcome).join("\n"));
        if words::is_failure(outcome) {
            label.add_css_class("error");
        }
        part.append(&label);
    }
}

/// The selected account's state, or its rules.
pub(super) fn list(part: &gtk::Box, page: &RulesPage, keys: &[String], actions: &Actions) {
    match page.state {
        RulesListState::NoAccounts => part.append(&note(l10n::rules_no_accounts())),
        RulesListState::Loading => {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            line.append(&adw::Spinner::new());
            line.append(&wrapped(l10n::rules_loading()));
            part.append(&line);
        }
        RulesListState::NotConnected => part.append(&note(l10n::rules_not_connected())),
        RulesListState::NotOffered => part.append(&note(l10n::rules_not_offered())),
        RulesListState::Failed { failure } => {
            let failed = group(l10n::rules_read_failed(), words::failure(failure));
            let send = actions.send.clone();
            let again = controls::button(l10n::rules_try_again(), page.refresh, false, move || {
                send(RulesIntent::Refresh);
            });
            again.set_widget_name("rules-try-again");
            again.set_halign(gtk::Align::Start);
            failed.add(&again);
            part.append(&failed);
            if page.remedy == Some(RulesRemedy::SignInAgain)
                && let Some(account) = page.selected.clone()
            {
                part.append(&sign_in_again(account, actions));
            }
        }
        RulesListState::Listed => listed(part, page, keys, actions),
    }
}

/// Signing the account in again, where its grant lacks the permission its rules need: the
/// account page's own sign-in, and the line saying where it waits.
fn sign_in_again(account: String, actions: &Actions) -> adw::PreferencesGroup {
    let remedy = group_titled(l10n::rules_sign_in_again());
    remedy.set_description(Some(
        gtk::glib::markup_escape_text(l10n::rules_sign_in_again_hint()).as_str(),
    ));
    let sign_in = actions.sign_in.clone();
    // The sign-in replaces one still out, so a press is never refused; where it waits is the
    // row beneath, which the core's record draws.
    let free = ControlState {
        enabled: true,
        running: false,
    };
    let button = controls::button(l10n::rules_sign_in_again(), free, false, move || {
        sign_in(account.clone());
    });
    button.add_css_class("suggested-action");
    button.set_widget_name("rules-sign-in-again");
    remedy.set_header_suffix(Some(&button));
    if let Some(waiting) = (actions.waiting)() {
        remedy.add(&waiting);
    }
    remedy
}

/// The selected account's rules, in the server's order, with New rule.
fn listed(part: &gtk::Box, page: &RulesPage, keys: &[String], actions: &Actions) {
    if page.inactive {
        part.append(&note(l10n::rules_inactive()));
    }
    let list = adw::PreferencesGroup::new();
    if page.rules.is_empty() {
        list.add(&text_row(l10n::rules_empty()));
    }
    for (rule, key) in page.rules.iter().zip(keys) {
        list.add(&rule_row(key, rule, actions));
    }
    part.append(&list);
    if let Some(add) = page.add {
        let send = actions.send.clone();
        let new = controls::button(l10n::rules_new(), add, false, move || {
            send(RulesIntent::New);
        });
        new.add_css_class("suggested-action");
        new.set_halign(gtk::Align::Start);
        new.set_widget_name("rules-new");
        part.append(&new);
    }
}

/// What names each rule's controls for the focus to find them again.
/// The core's `key`, the same across reads for as long as the rule says the same; `id` names it
/// within one listing only.
pub(super) fn keys(rules: &[RuleRow]) -> Vec<String> {
    rules.iter().map(|rule| rule.key.clone()).collect()
}

/// One rule: its name, what it does and what the server says of it, and exactly the controls it
/// offers. The row itself is not activatable: Delete sits beside it.
fn rule_row(key: &str, rule: &RuleRow, actions: &Actions) -> adw::ActionRow {
    let title = words::title(rule.name.as_deref(), rule.summary.as_ref());
    let row = text_row(&title);
    let mut lines = rule
        .summary
        .as_ref()
        .map(words::summary)
        .unwrap_or_default();
    if rule.made_elsewhere {
        lines.push(l10n::rules_made_elsewhere().to_owned());
    }
    if rule.in_error {
        lines.push(l10n::rules_in_error().to_owned());
        // The line under the title says it; the mark is for the eye alone.
        let mark = gtk::Image::builder()
            .icon_name(icons::WARNING)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        mark.add_css_class("warning");
        row.add_prefix(&mark);
    }
    if rule.read_only {
        lines.push(l10n::rules_read_only().to_owned());
    }
    row.set_subtitle(&lines.join("\n"));
    // Where the rule offers no switch, a mark beside the controls says it is off; it takes no
    // line of its own, so the row's height never moves with it.
    if !rule.enabled && rule.toggle.is_none() {
        let off = gtk::Label::new(Some(l10n::rules_off()));
        off.add_css_class("dim-label");
        row.add_suffix(&off);
    }
    let name = |control: &str| format!("rule-{key}-{control}");
    let intent = |make: fn(String) -> RulesIntent| {
        let (send, id) = (actions.send.clone(), rule.id.clone());
        move || send(make(id.clone()))
    };
    if let Some(toggle) = rule.toggle {
        // The switch shows the position being written while its write runs, as the record does.
        let pressed = intent(|rule| RulesIntent::Toggle { rule });
        let switch = controls::switch(&title, rule.enabled, toggle, move |_| pressed());
        if let Some(control) = switch.last_child() {
            control.set_widget_name(&name("toggle"));
        }
        row.add_suffix(&switch);
    }
    if let Some(edit) = rule.edit {
        let pressed = intent(|rule| RulesIntent::Edit { rule });
        let button = controls::button(l10n::rules_edit(), edit, false, pressed);
        button.set_widget_name(&name("edit"));
        row.add_suffix(&button);
    }
    let up = intent(|rule| RulesIntent::MoveUp { rule });
    let down = intent(|rule| RulesIntent::MoveDown { rule });
    if let Some(control) = rule.move_up {
        let button = controls::icon_button(icons::MOVE_UP, l10n::rules_move_up(), control, up);
        button.set_widget_name(&name("up"));
        row.add_suffix(&button);
    }
    if let Some(control) = rule.move_down {
        let button =
            controls::icon_button(icons::MOVE_DOWN, l10n::rules_move_down(), control, down);
        button.set_widget_name(&name("down"));
        row.add_suffix(&button);
    }
    if let Some(delete) = rule.delete {
        let (ask, id) = (actions.delete.clone(), rule.id.clone());
        let named = rule.name.clone().filter(|name| !name.is_empty());
        let button =
            controls::icon_button(icons::REMOVE, l10n::rules_delete(), delete, move || {
                ask(id.clone(), named.clone());
            });
        button.set_widget_name(&name("delete"));
        row.add_suffix(&button);
    }
    row
}

fn note(text: &str) -> gtk::Label {
    let label = wrapped(text);
    label.add_css_class("dim-label");
    label
}

fn wrapped(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_wrap(true);
    label.set_xalign(0.0);
    label
}

/// A row whose title is text somebody else may have written, a rule's name or an address, so it
/// is never parsed as markup.
fn text_row(title: &str) -> adw::ActionRow {
    let row = plain_text_row();
    row.set_title(title);
    row
}
