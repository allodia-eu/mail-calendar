//! What decides whether the rule editor is drawn again whole or in place, and the record the form
//! tests draw.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{
    RuleActionKind, RuleActionRow, RuleConditionKind, RuleConditionRow, RuleEditor, RuleFolder,
    RuleTextOperator, RuleValue, RulesIntent,
};

use super::{
    super::{
        focus::named,
        tests::{FREE, HELD},
    },
    open, shape,
};
use crate::l10n;

pub(crate) fn all() {
    the_editor_takes_the_details_place_follows_in_place_and_gives_it_back();
    the_editor_opens_on_its_first_field_and_save_keeps_the_focus_through_its_save();
    the_editors_bar_is_the_window_title_bar_while_it_is_shown();
    an_outcome_and_a_failed_read_are_banners_under_the_bar();
    a_save_that_deletes_mail_asks_first();
    super::rows::tests::all();
}

/// A Settings window as `modal::new` draws one: its own title bar, and the stack the editor takes
/// the detail's place in.
fn settings_window() -> (gtk::Window, gtk::Stack, adw::HeaderBar) {
    let window = gtk::Window::new();
    let own = adw::HeaderBar::new();
    window.set_titlebar(Some(&own));
    let navigation = gtk::Stack::new();
    navigation.add_named(
        &gtk::Box::new(gtk::Orientation::Vertical, 0),
        Some("settings"),
    );
    window.set_child(Some(&navigation));
    window.present();
    (window, navigation, own)
}

/// Every header bar in `window`: its title bar's and its content's.
fn header_bars(window: &gtk::Window) -> Vec<adw::HeaderBar> {
    let mut found = Vec::new();
    for root in [window.titlebar(), window.child()].into_iter().flatten() {
        if let Some(bar) = root.downcast_ref::<adw::HeaderBar>() {
            found.push(bar.clone());
        }
        found.extend(super::super::tests::descendants::<adw::HeaderBar>(&root));
    }
    found
}

fn an_outcome_and_a_failed_read_are_banners_under_the_bar() {
    let (window, navigation, _) = settings_window();
    let mut record = editor();
    record.outcome = Some(mailcal_bindings::RulesOutcome {
        serial: 3,
        transient: false,
        change: mailcal_bindings::RulesChangeKind::Save,
        result: mailcal_bindings::RulesResult::Refused {
            failure: mailcal_bindings::RulesFailure::Unreachable,
        },
    });
    record.read_failure = Some(mailcal_bindings::RulesFailure::SignIn);
    let shown = open(&navigation, &window, record.clone(), Rc::new(|_| {}), || {});
    let page = navigation.child_by_name("rule-editor").expect("the editor");
    let banners = super::super::tests::descendants::<adw::Banner>(&page);
    let said = |banner: &adw::Banner| (banner.title().to_string(), banner.is_revealed());
    assert_eq!(
        banners.iter().map(said).collect::<Vec<_>>(),
        [
            (
                format!(
                    "{} {}",
                    l10n::rules_outcome_not_saved(),
                    l10n::rules_failure_unreachable()
                ),
                true
            ),
            (
                format!(
                    "{} {}",
                    l10n::rules_editor_read_failed(),
                    l10n::rules_failure_sign_in()
                ),
                true
            ),
        ]
    );
    assert!(
        banners.iter().all(|banner| !banner.uses_markup()),
        "their words are text"
    );
    let mut cleared = record;
    cleared.outcome = None;
    cleared.read_failure = None;
    shown.follow(cleared);
    assert!(banners.iter().all(|banner| !banner.is_revealed()));
    window.close();
}

fn a_save_that_deletes_mail_asks_first() {
    let (window, navigation, _) = settings_window();
    let mut record = editor();
    record.save = FREE;
    record.save_asks = Some(mailcal_bindings::RuleSaveQuestion::DeletesMail);
    let sent: Rc<RefCell<Vec<RulesIntent>>> = Rc::default();
    let heard = sent.clone();
    let _shown = open(
        &navigation,
        &window,
        record,
        Rc::new(move |intent| heard.borrow_mut().push(intent)),
        || {},
    );
    let bar = window.titlebar().expect("the editor's bar");
    named(&bar, "rule-save")
        .and_downcast::<gtk::Button>()
        .expect("Save")
        .emit_clicked();
    assert!(
        sent.borrow().is_empty(),
        "nothing is saved before the answer"
    );
    let question = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
        .find(|asked| {
            asked.title().as_deref() == Some(l10n::rules_delete_permanently_confirm_title())
        })
        .expect("the question");
    super::super::tests::descendants::<gtk::Button>(question.upcast_ref())
        .into_iter()
        .find(|button| button.label().as_deref() == Some(l10n::rules_delete_permanently_confirm()))
        .expect("Save rule")
        .emit_clicked();
    assert_eq!(*sent.borrow(), [RulesIntent::Save { confirmed: true }]);
    window.close();
}

fn the_editors_bar_is_the_window_title_bar_while_it_is_shown() {
    let context = gtk::glib::MainContext::default();
    for leaving in ["rule-cancel", "rule-save"] {
        let (window, navigation, own) = settings_window();
        let mut record = editor();
        record.save = FREE;
        let shown = open(&navigation, &window, record, Rc::new(|_| {}), || {});
        let bars = header_bars(&window);
        assert_eq!(bars.len(), 1, "one bar while the editor is shown");
        let bar = bars[0].upcast_ref::<gtk::Widget>();
        assert_eq!(
            window.titlebar().as_ref(),
            Some(bar),
            "and it is the title bar"
        );
        assert!(named(bar, "rule-cancel").is_some() && named(bar, "rule-save").is_some());
        assert!(!bars[0].shows_end_title_buttons() && !bars[0].shows_start_title_buttons());
        named(bar, leaving)
            .and_downcast::<gtk::Button>()
            .expect(leaving)
            .emit_clicked();
        // The core closes the editor once Cancel or the save has ended.
        shown.close();
        while context.iteration(false) {}
        assert_eq!(
            window.titlebar().as_ref(),
            Some(own.upcast_ref::<gtk::Widget>()),
            "the window's own bar is back after {leaving}"
        );
        assert_eq!(header_bars(&window).len(), 1);
        window.close();
    }
}

fn the_editor_opens_on_its_first_field_and_save_keeps_the_focus_through_its_save() {
    let (window, navigation, _) = settings_window();
    let mut record = editor();
    record.save = FREE;
    let shown = open(&navigation, &window, record.clone(), Rc::new(|_| {}), || {});
    let context = gtk::glib::MainContext::default();
    while context.iteration(false) {}
    // An entry hands its focus to the text inside it: the field is the named widget above it.
    let focused = || {
        std::iter::successors(
            gtk::prelude::GtkWindowExt::focus(&window),
            gtk::Widget::parent,
        )
        .map(|widget| widget.widget_name().to_string())
        .find(|name| name.starts_with("rule"))
        .unwrap_or_default()
    };
    assert_eq!(
        focused(),
        "rule-name",
        "the caret starts in the first field"
    );
    let bar = window.titlebar().expect("the editor's bar");
    assert!(named(&bar, "rule-save").expect("Save").grab_focus());
    let mut saving = record.clone();
    saving.save = super::super::tests::RUNNING;
    shown.follow(saving);
    assert_eq!(focused(), "rule-cancel", "Cancel holds it while Save runs");
    let mut refused = record;
    refused.outcome = Some(mailcal_bindings::RulesOutcome {
        serial: 9,
        transient: false,
        change: mailcal_bindings::RulesChangeKind::Save,
        result: mailcal_bindings::RulesResult::Refused {
            failure: mailcal_bindings::RulesFailure::Unreachable,
        },
    });
    shown.follow(refused);
    assert_eq!(focused(), "rule-save", "and Save takes it back");
    window.close();
}

fn the_editor_takes_the_details_place_follows_in_place_and_gives_it_back() {
    let window = gtk::Window::new();
    let navigation = gtk::Stack::new();
    navigation.add_named(
        &gtk::Box::new(gtk::Orientation::Vertical, 0),
        Some("settings"),
    );
    window.set_child(Some(&navigation));
    let sent: Rc<RefCell<Vec<RulesIntent>>> = Rc::default();
    let heard = sent.clone();
    let record = editor();
    let shown = open(
        &navigation,
        &window,
        record.clone(),
        Rc::new(move |intent| heard.borrow_mut().push(intent)),
        || {},
    );
    assert_eq!(
        navigation.visible_child_name().as_deref(),
        Some("rule-editor")
    );
    let page = navigation.child_by_name("rule-editor").expect("the editor");
    let find = |name: &str| named(&page, name).expect(name);
    assert!(
        !find("rule-save").is_sensitive(),
        "Save is the core's, held"
    );
    find("rule-cancel")
        .downcast::<gtk::Button>()
        .expect("a button")
        .emit_clicked();
    let name = find("rule-name");

    let mut typed = record.clone();
    typed.name = Some("Lists, typed".to_owned());
    typed.save = FREE;
    shown.follow(typed);
    assert!(
        find("rule-save").is_sensitive(),
        "Save drawn again from the core's"
    );
    assert_eq!(
        find("rule-name"),
        name,
        "a read of the same shape keeps the field"
    );

    let mut added = record;
    added.conditions[0].values.push(value(""));
    shown.follow(added);
    assert_ne!(
        find("rule-name"),
        name,
        "a row that moved draws the form again"
    );
    assert!(named(&page, "rule-c-0-value-2").is_some());
    find("rule-save")
        .downcast::<gtk::Button>()
        .expect("a button")
        .emit_clicked();
    assert_eq!(
        *sent.borrow(),
        [RulesIntent::Cancel, RulesIntent::Save { confirmed: false }]
    );

    shown.close();
    let context = gtk::glib::MainContext::default();
    while context.iteration(false) {}
    assert_eq!(navigation.visible_child_name().as_deref(), Some("settings"));
    assert!(navigation.child_by_name("rule-editor").is_none());
}

pub(super) fn value(text: &str) -> RuleValue {
    RuleValue {
        text: text.to_owned(),
        refusal: None,
    }
}

/// An editor offering every field, with one condition, one exception and two actions.
pub(super) fn editor() -> RuleEditor {
    let from = RuleConditionRow {
        kind: RuleConditionKind::From,
        operator: Some(RuleTextOperator::Contains),
        operators: vec![RuleTextOperator::Contains, RuleTextOperator::Is],
        header: None,
        values: vec![value("ada@test.local"), value("grace@test.local")],
        size_unit: None,
        size_amount: None,
        can_add_value: true,
        can_remove_value: true,
    };
    let header = RuleConditionRow {
        kind: RuleConditionKind::Header,
        header: Some(value("X-Spam")),
        values: vec![value("yes")],
        can_remove_value: false,
        ..from.clone()
    };
    RuleEditor {
        account_id: "ada".to_owned(),
        is_new: false,
        name: Some("Lists".to_owned()),
        name_refusal: None,
        enabled: Some(true),
        stop: Some(false),
        stop_expert: false,
        match_any: Some(false),
        conditions: vec![from],
        exceptions: Some(vec![header]),
        actions: vec![
            RuleActionRow {
                kind: RuleActionKind::MoveToFolder,
                takes_folder: true,
                folder: None,
                needs_folder: true,
                folder_name: None,
                folder_path: None,
                folder_role: None,
                folder_gone: false,
                destructive: false,
                addresses: Vec::new(),
                can_add_address: false,
                can_remove_address: false,
                takes_labels: false,
                labels: Vec::new(),
                needs_label: false,
                can_add_label: false,
                can_remove_label: false,
                kinds: vec![
                    RuleActionKind::MoveToFolder,
                    RuleActionKind::Forward,
                    RuleActionKind::MarkRead,
                ],
            },
            RuleActionRow {
                kind: RuleActionKind::Forward,
                takes_folder: false,
                folder: None,
                needs_folder: false,
                folder_name: None,
                folder_path: None,
                folder_role: None,
                folder_gone: false,
                destructive: false,
                addresses: vec![value("one@test.local"), value("two@test.local")],
                can_add_address: true,
                can_remove_address: true,
                takes_labels: false,
                labels: Vec::new(),
                needs_label: false,
                can_add_label: false,
                can_remove_label: false,
                kinds: vec![
                    RuleActionKind::MoveToFolder,
                    RuleActionKind::Forward,
                    RuleActionKind::MarkRead,
                ],
            },
        ],
        condition_kinds: vec![
            RuleConditionKind::From,
            RuleConditionKind::Subject,
            RuleConditionKind::Header,
            RuleConditionKind::LargerThan,
        ],
        exception_kinds: vec![RuleConditionKind::From, RuleConditionKind::Header],
        action_kinds: vec![
            RuleActionKind::MoveToFolder,
            RuleActionKind::Forward,
            RuleActionKind::MarkRead,
        ],
        labels: Vec::new(),
        folders: vec![
            RuleFolder {
                key: "inbox".to_owned(),
                name: "INBOX".to_owned(),
                path: "INBOX".to_owned(),
                role: Some(mailcal_bindings::FolderRole::Inbox),
                depth: 0,
            },
            RuleFolder {
                key: "lists".to_owned(),
                name: "Lists".to_owned(),
                path: "Inbox / Lists".to_owned(),
                role: None,
                depth: 1,
            },
        ],
        expert_condition_kinds: Vec::new(),
        expert_action_kinds: Vec::new(),
        preview: mailcal_bindings::RuleSummary {
            match_any: false,
            conditions: Vec::new(),
            exceptions: Vec::new(),
            actions: Vec::new(),
            stop: false,
        },
        save_asks: None,
        problems: Vec::new(),
        no_action: false,
        add_condition: Some(FREE),
        add_exception: Some(FREE),
        add_action: Some(FREE),
        fields: FREE,
        save: HELD,
        cancel: FREE,
        outcome: None,
        read_failure: None,
    }
}

#[test]
fn typing_refusing_and_the_controls_keep_the_shape_and_a_row_or_a_kind_moves_it() {
    let drawn = editor();
    let mut typed = drawn.clone();
    typed.name = Some("Lists and more".to_owned());
    typed.conditions[0].values[1].text = "grace".to_owned();
    typed.conditions[0].values[1].refusal = Some(mailcal_bindings::RuleValueRefusal::Empty);
    typed.actions[0].needs_folder = false;
    typed.save = FREE;
    typed.no_action = true;
    assert_eq!(shape(&drawn), shape(&typed), "drawn in place");
    // A size typed in KB moves its number with every key: drawn in place too.
    let mut size = drawn.clone();
    size.conditions[0].size_unit = Some(mailcal_bindings::RuleSizeUnit::Kb);
    size.conditions[0].values = vec![value("51")];
    size.conditions[0].size_amount = Some(51);
    let mut larger = size.clone();
    larger.conditions[0].values = vec![value("512")];
    larger.conditions[0].size_amount = Some(512);
    assert_eq!(
        shape(&size),
        shape(&larger),
        "a size typed is drawn in place"
    );

    let mut added = drawn.clone();
    added.conditions[0].values.push(value(""));
    assert_ne!(shape(&drawn), shape(&added), "a value added is drawn whole");
    let mut kind = drawn.clone();
    kind.actions[1].kind = RuleActionKind::MarkRead;
    assert_ne!(shape(&drawn), shape(&kind), "a kind changed is drawn whole");
    let mut saving = drawn.clone();
    saving.fields = HELD;
    assert_ne!(
        shape(&drawn),
        shape(&saving),
        "the fields held are drawn whole"
    );
    let mut unnamed = drawn;
    unnamed.name = None;
    assert_ne!(
        shape(&editor()),
        shape(&unnamed),
        "a field gone is drawn whole"
    );
}
