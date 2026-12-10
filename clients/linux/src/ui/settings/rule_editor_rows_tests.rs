//! What the rule editor's form draws from the core's record, what each control sends, and what a
//! read of the same shape changes in place.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use mailcal_bindings::{
    RuleActionKind, RuleConditionKind, RuleConditionList, RuleEditor, RuleEditorChange, RuleLoss,
    RuleLossReason, RulePart, RuleTextOperator, RuleValueRefusal, RulesChangeKind, RulesOutcome,
    RulesResult,
};

use super::{super::tests::editor, Fields, draw};
use crate::{
    l10n,
    ui::{
        mailbox::tests::{every_row_belongs_to_a_list, rendered_labels},
        settings::rules::tests::named,
    },
};

pub(crate) fn all() {
    super::layout_tests::all();
    a_field_the_record_leaves_out_is_not_drawn();
    every_field_and_row_control_sends_its_change();
    a_read_of_the_same_shape_leaves_what_was_typed_and_says_what_is_refused();
    the_folder_picker_shows_what_the_row_files_into_and_never_no_folder_for_one();
    each_remove_is_named_by_its_number_and_an_add_the_record_leaves_out_is_not_drawn();
}

/// What the folder picker lists, in order.
fn folders(body: &gtk::Box, row: usize) -> (Vec<String>, u32) {
    let dropdown = named::<gtk::DropDown>(body, &format!("rule-a-{row}-folder")).expect("picker");
    let model = dropdown
        .model()
        .and_downcast::<gtk::StringList>()
        .expect("strings");
    let listed = (0..model.n_items())
        .filter_map(|at| model.string(at).map(|text| text.trim().to_owned()))
        .collect();
    (listed, dropdown.selected())
}

fn the_folder_picker_shows_what_the_row_files_into_and_never_no_folder_for_one() {
    let inbox = l10n::folder_inbox().to_owned();
    let (body, _, sent, _) = drawn(&editor());
    assert_eq!(
        folders(&body, 0),
        (
            vec![
                l10n::rules_choose_folder().to_owned(),
                inbox.clone(),
                "Lists".to_owned()
            ],
            0
        ),
        "none chosen: Choose a folder, first"
    );
    named::<gtk::DropDown>(&body, "rule-a-0-folder")
        .expect("picker")
        .set_selected(0);
    assert!(sent.borrow().is_empty(), "the folder it holds is no pick");

    let mut chosen = editor();
    chosen.actions[0].folder = Some("lists".to_owned());
    chosen.actions[0].needs_folder = false;
    let (body, _, sent, _) = drawn(&chosen);
    assert_eq!(
        folders(&body, 0),
        (vec![inbox.clone(), "Lists".to_owned()], 1),
        "a chosen folder leaves nothing to pick that is no folder"
    );
    named::<gtk::DropDown>(&body, "rule-a-0-folder")
        .expect("picker")
        .set_selected(0);
    assert_eq!(
        *sent.borrow(),
        [RuleEditorChange::SetFolder {
            row: 0,
            folder: "inbox".to_owned()
        }]
    );

    let mut read = editor();
    read.actions[0].needs_folder = false;
    read.actions[0].folder_name = Some("Mail / All".to_owned());
    read.actions[0].folder_path = Some("Old/Lists".to_owned());
    let (body, ..) = drawn(&read);
    assert_eq!(
        folders(&body, 0).0[0],
        "Mail / All",
        "a folder the editor does not offer, by its name"
    );
    read.actions[0].folder_role = Some(mailcal_bindings::FolderRole::Archive);
    let (body, ..) = drawn(&read);
    assert_eq!(
        folders(&body, 0).0[0],
        "Mail / All",
        "its name before its role"
    );
    read.actions[0].folder_name = None;
    read.actions[0].folder_role = None;
    let (body, ..) = drawn(&read);
    assert_eq!(
        folders(&body, 0).0[0],
        "Old/Lists",
        "the path the rule names"
    );
    read.actions[0].folder_path = None;
    read.actions[0].folder_role = Some(mailcal_bindings::FolderRole::Archive);
    let (body, ..) = drawn(&read);
    assert_eq!(
        folders(&body, 0).0[0],
        l10n::folder_archive(),
        "the role it files by"
    );
    read.actions[0].folder_role = None;
    read.actions[0].folder_gone = true;
    let (body, ..) = drawn(&read);
    assert_eq!(
        folders(&body, 0).0[0],
        l10n::rules_summary_unknown_folder(),
        "a read row whose folder is gone"
    );

    // A fresh row, not touched yet: the core withholds `needs_folder`, and nothing is gone.
    let mut fresh = editor();
    fresh.actions[0].needs_folder = false;
    let (body, ..) = drawn(&fresh);
    assert_eq!(folders(&body, 0).0[0], l10n::rules_choose_folder());
    assert!(
        !visible(&body, l10n::rules_needs_folder()),
        "not drawn as an error"
    );
}

fn each_remove_is_named_by_its_number_and_an_add_the_record_leaves_out_is_not_drawn() {
    let (body, ..) = drawn(&editor());
    let named_as = |name: &str| {
        named::<gtk::Button>(&body, name)
            .and_then(|button| button.tooltip_text())
            .map(|text| text.to_string())
    };
    assert_eq!(
        named_as("rule-c-0-remove-value-1"),
        Some(l10n::rules_remove_value("2"))
    );
    assert_eq!(
        named_as("rule-c-0-remove"),
        Some(l10n::rules_remove_condition("1"))
    );
    assert_eq!(
        named_as("rule-e-0-remove"),
        Some(l10n::rules_remove_exception("1"))
    );
    assert_eq!(
        named_as("rule-a-1-remove"),
        Some(l10n::rules_remove_action("2"))
    );
    assert_eq!(
        named_as("rule-a-1-remove-address-0"),
        Some(l10n::rules_remove_address("1"))
    );

    let mut none = editor();
    none.add_condition = None;
    none.add_exception = None;
    none.add_action = None;
    let (body, ..) = drawn(&none);
    for absent in ["rule-c-add", "rule-e-add", "rule-a-add"] {
        assert!(
            named::<gtk::Widget>(&body, absent).is_none(),
            "{absent} is not offered"
        );
    }
    let add = named::<gtk::Button>(&body, "rule-c-0-add-value").expect("Add value");
    assert!(
        !add.has_css_class("flat"),
        "framed, so its edge lines up with the field above"
    );
}

pub(super) type Sent = Rc<RefCell<Vec<RuleEditorChange>>>;

pub(super) fn drawn(record: &RuleEditor) -> (gtk::Box, Fields, Sent, Rc<Cell<bool>>) {
    let sent = Sent::default();
    let heard = sent.clone();
    let change: super::Change = Rc::new(move |change| heard.borrow_mut().push(change));
    let quiet = Rc::new(Cell::new(false));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let fields = draw(&body, record, &change, &quiet);
    every_row_belongs_to_a_list(body.upcast_ref());
    (body, fields, sent, quiet)
}

pub(super) fn shown(body: &gtk::Box) -> Vec<String> {
    rendered_labels(body.upcast_ref())
}

/// Whether `text` is on a label the person can see.
fn visible(body: &gtk::Box, text: &str) -> bool {
    crate::ui::mailbox::tests::labels(body.upcast_ref())
        .iter()
        .any(|label| label.text() == text && label.is_visible())
}

/// Types `text` at the end of `entry`, as a person does: one change, never the field emptied first,
/// which `set_text` does.
fn typed(entry: &gtk::Entry, text: &str) {
    let mut at = i32::try_from(entry.text().chars().count()).unwrap_or(i32::MAX);
    entry.insert_text(text, &mut at);
}

fn a_field_the_record_leaves_out_is_not_drawn() {
    let mut bare = editor();
    bare.name = None;
    bare.enabled = None;
    bare.stop = None;
    bare.match_any = None;
    bare.exceptions = None;
    let (body, ..) = drawn(&bare);
    for absent in [
        "rule-name",
        "rule-enabled",
        "rule-stop",
        "rule-mode",
        "rule-e-add",
        "rule-e-0-kind",
    ] {
        assert!(
            named::<gtk::Widget>(&body, absent).is_none(),
            "{absent} is not offered"
        );
    }
    assert!(
        !shown(&body)
            .iter()
            .any(|text| text == l10n::rules_exceptions_heading())
    );

    let (body, ..) = drawn(&editor());
    for present in [
        "rule-name",
        "rule-enabled",
        "rule-stop",
        "rule-mode",
        "rule-e-add",
    ] {
        assert!(
            named::<gtk::Widget>(&body, present).is_some(),
            "{present} is offered"
        );
    }
    assert!(
        named::<gtk::Widget>(&body, "rule-c-0-remove-value-0").is_some(),
        "a value may be removed while there are two"
    );
    assert!(
        named::<gtk::Widget>(&body, "rule-e-0-remove-value-0").is_none(),
        "the last value stays"
    );
    assert!(
        named::<gtk::Widget>(&body, "rule-a-0-folder").is_some(),
        "a folder action picks one"
    );
    assert!(named::<gtk::Widget>(&body, "rule-a-1-folder").is_none());
    assert!(named::<gtk::Widget>(&body, "rule-a-0-add-address").is_none());
    assert!(named::<gtk::Widget>(&body, "rule-a-1-add-address").is_some());
}

fn every_field_and_row_control_sends_its_change() {
    use RuleConditionList::{Conditions, Exceptions};
    use RuleEditorChange as C;
    let (body, _fields, sent, _) = drawn(&editor());
    assert!(sent.borrow().is_empty(), "drawing sent nothing");
    let entry = |name: &str| named::<gtk::Entry>(&body, name).expect(name);
    let button = |name: &str| named::<gtk::Button>(&body, name).expect(name);
    let dropdown = |name: &str| named::<gtk::DropDown>(&body, name).expect(name);

    typed(&entry("rule-name"), "!");
    named::<adw::SwitchRow>(&body, "rule-enabled")
        .expect("on")
        .set_active(false);
    named::<adw::SwitchRow>(&body, "rule-stop")
        .expect("stop")
        .set_active(true);
    dropdown("rule-mode").set_selected(1);
    dropdown("rule-c-0-kind").set_selected(1);
    dropdown("rule-c-0-operator").set_selected(1);
    typed(&entry("rule-c-0-value-1"), "!");
    button("rule-c-0-remove-value-0").emit_clicked();
    button("rule-c-0-add-value").emit_clicked();
    button("rule-c-0-remove").emit_clicked();
    button("rule-c-add").emit_clicked();
    typed(&entry("rule-e-0-header"), "!");
    button("rule-e-add").emit_clicked();
    dropdown("rule-a-1-kind").set_selected(2);
    dropdown("rule-a-0-folder").set_selected(2);
    typed(&entry("rule-a-1-address-0"), "!");
    button("rule-a-1-remove-address-1").emit_clicked();
    button("rule-a-1-add-address").emit_clicked();
    button("rule-a-0-remove").emit_clicked();
    button("rule-a-add").emit_clicked();

    assert_eq!(
        *sent.borrow(),
        [
            C::SetName {
                name: "Lists!".to_owned()
            },
            C::SetEnabled { enabled: false },
            C::SetStop { stop: true },
            C::SetMatchAny { match_any: true },
            C::SetConditionKind {
                list: Conditions,
                row: 0,
                kind: RuleConditionKind::Subject
            },
            C::SetOperator {
                list: Conditions,
                row: 0,
                operator: RuleTextOperator::Is
            },
            C::SetValue {
                list: Conditions,
                row: 0,
                value: 1,
                text: "grace@test.local!".to_owned()
            },
            C::RemoveValue {
                list: Conditions,
                row: 0,
                value: 0
            },
            C::AddValue {
                list: Conditions,
                row: 0
            },
            C::RemoveCondition {
                list: Conditions,
                row: 0
            },
            C::AddCondition { list: Conditions },
            C::SetHeader {
                list: Exceptions,
                row: 0,
                name: "X-Spam!".to_owned()
            },
            C::AddCondition { list: Exceptions },
            C::SetActionKind {
                row: 1,
                kind: RuleActionKind::MarkRead
            },
            C::SetFolder {
                row: 0,
                folder: "lists".to_owned()
            },
            C::SetAddress {
                row: 1,
                address: 0,
                text: "one@test.local!".to_owned()
            },
            C::RemoveAddress { row: 1, address: 1 },
            C::AddAddress { row: 1 },
            C::RemoveAction { row: 0 },
            C::AddAction,
        ]
    );

    let mut size = editor();
    size.conditions[0].kind = RuleConditionKind::LargerThan;
    size.conditions[0].size_unit = Some(mailcal_bindings::RuleSizeUnit::Kb);
    let (body, _fields, sent, _) = drawn(&size);
    let units = named::<gtk::DropDown>(&body, "rule-c-0-unit").expect("a unit picker");
    assert_eq!(units.selected(), 0, "KB is drawn");
    assert_eq!(units.model().expect("units").n_items(), 2, "KB and MB");
    assert!(sent.borrow().is_empty());
    units.set_selected(1);
    assert_eq!(
        *sent.borrow(),
        [RuleEditorChange::SetSizeUnit {
            list: RuleConditionList::Conditions,
            row: 0,
            unit: mailcal_bindings::RuleSizeUnit::Mb
        }]
    );
    assert!(
        named::<gtk::DropDown>(&drawn(&editor()).0, "rule-c-0-unit").is_none(),
        "only a size has a unit"
    );

    let mut held = editor();
    held.fields = super::super::super::tests::HELD;
    let (body, ..) = drawn(&held);
    assert!(
        !named::<gtk::Entry>(&body, "rule-name")
            .expect("name")
            .is_sensitive(),
        "every field is held while a save runs"
    );
}

fn a_read_of_the_same_shape_leaves_what_was_typed_and_says_what_is_refused() {
    let record = editor();
    let (body, fields, sent, quiet) = drawn(&record);
    let value = named::<gtk::Entry>(&body, "rule-c-0-value-0").expect("value");
    assert!(
        visible(&body, l10n::rules_needs_folder()),
        "the folder action has none"
    );
    assert!(!visible(&body, l10n::rules_no_action()));
    assert!(!visible(&body, l10n::rules_problems_heading()));

    let mut read = record.clone();
    read.conditions[0].values[0].refusal = Some(RuleValueRefusal::NotAnAddress);
    read.name_refusal = Some(RuleValueRefusal::LineBreak);
    read.actions[0].needs_folder = false;
    read.no_action = true;
    read.problems = vec![
        RuleLoss {
            part: RulePart::Stop,
            reason: RuleLossReason::NotExpressible,
        },
        RuleLoss {
            part: RulePart::Action { index: 1 },
            reason: RuleLossReason::ForwardNotAllowed,
        },
    ];
    read.outcome = Some(RulesOutcome {
        serial: 2,
        transient: false,
        change: RulesChangeKind::Save,
        result: RulesResult::ChangedElsewhere {
            edited: mailcal_bindings::RuleElsewhere::Removed,
        },
    });
    value.set_position(3);
    fields.update(&read, &quiet);
    assert_eq!(value.text(), "ada@test.local", "the field is left as typed");
    assert_eq!(value.position(), 3, "and the caret where it was");
    assert!(visible(&body, l10n::rules_refusal_not_an_address()));
    assert!(!visible(&body, l10n::rules_needs_folder()));
    assert!(visible(&body, l10n::rules_no_action()));
    assert!(visible(&body, l10n::rules_problems_heading()));
    assert!(visible(
        &body,
        &l10n::rules_loss_line(l10n::rules_part_stop(), l10n::rules_loss_not_expressible())
    ));
    assert!(
        visible(&body, l10n::rules_loss_forward_not_allowed()),
        "said beside its row"
    );
    assert!(
        !shown(&body)
            .iter()
            .any(|text| text.contains(l10n::rules_outcome_edited_gone())),
        "an outcome is the editor's banner, not a line in the form"
    );
    let name = named::<gtk::Entry>(&body, "rule-name").expect("name");
    let row = name
        .ancestor(adw::ActionRow::static_type())
        .and_downcast::<adw::ActionRow>()
        .expect("its row");
    assert_eq!(
        row.subtitle().as_deref(),
        Some(l10n::rules_refusal_line_break())
    );

    read.conditions[0].values[0].text = "ada@other.test".to_owned();
    fields.update(&read, &quiet);
    assert_eq!(
        value.text(),
        "ada@other.test",
        "a field that differs is brought to the record"
    );
    assert!(
        sent.borrow().is_empty(),
        "and what the editor put there is not sent back"
    );
}
