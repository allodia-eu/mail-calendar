//! How the rule editor lays out what the core offers: the preview over the fields, each section
//! under a heading line with its glyph, the mode as that heading's choice, the kinds under More
//! options, stop under its expander, an empty exception list as its Add alone, a delete's warning,
//! and the remove glyph.

use adw::prelude::*;
use mailcal_bindings::{
    RuleActionKind, RuleActionSummary, RuleConditionKind, RuleEditorChange, RuleSummary,
};

use super::{
    super::{super::tests::descendants, tests::editor},
    tests::{drawn, shown},
};
use crate::{
    l10n,
    ui::{icons, settings::rules::tests::named},
};

pub(super) fn all() {
    the_preview_says_the_rule_as_its_row_does();
    each_section_has_a_heading_with_its_glyph_and_the_mode_is_the_when_headings_choice();
    expert_kinds_and_stop_wait_under_more_options();
    an_empty_exception_list_is_its_add_alone();
    a_delete_warns_and_a_part_is_removed_with_the_minus();
}

fn the_preview_says_the_rule_as_its_row_does() {
    let mut record = editor();
    record.preview = RuleSummary {
        match_any: false,
        conditions: Vec::new(),
        exceptions: Vec::new(),
        actions: vec![RuleActionSummary {
            kind: Some(RuleActionKind::Flag),
            takes_folder: false,
            folder: None,
            folder_path: None,
            folder_role: None,
            addresses: Vec::new(),
            labels: Vec::new(),
        }],
        stop: false,
    };
    let (body, fields, _, quiet) = drawn(&record);
    let preview = named::<gtk::Label>(&body, "rule-preview").expect("the preview");
    let said = super::words::summary(&record.preview).join("\n");
    assert_eq!(preview.text(), said);
    record.preview.stop = true;
    fields.update(&record, &quiet);
    assert_eq!(
        preview.text(),
        super::words::summary(&record.preview).join("\n"),
        "said again as the draft moves, in place"
    );
}

fn each_section_has_a_heading_with_its_glyph_and_the_mode_is_the_when_headings_choice() {
    let (body, _, sent, _) = drawn(&editor());
    let glyphs = descendants::<gtk::Image>(body.upcast_ref())
        .iter()
        .filter_map(|image| image.icon_name().map(|name| name.to_string()))
        .collect::<Vec<_>>();
    for glyph in [icons::RULE_WHEN, icons::RULE_EXCEPT, icons::RULE_THEN] {
        assert!(
            glyphs.iter().any(|name| name == glyph),
            "{glyph} heads its section"
        );
    }
    let mode = named::<gtk::DropDown>(&body, "rule-mode").expect("the mode");
    let line = mode.parent().expect("its line");
    assert!(
        crate::ui::mailbox::tests::rendered_labels(&line)
            .contains(&l10n::rules_conditions_heading().to_owned()),
        "on the When heading's line"
    );
    mode.set_selected(1);
    assert_eq!(
        *sent.borrow(),
        [RuleEditorChange::SetMatchAny { match_any: true }]
    );

    let mut one = editor();
    one.match_any = None;
    let (body, ..) = drawn(&one);
    assert!(
        named::<gtk::Widget>(&body, "rule-mode").is_none(),
        "None asks nothing"
    );
}

fn expert_kinds_and_stop_wait_under_more_options() {
    let mut record = editor();
    record.expert_condition_kinds = vec![RuleConditionKind::Header];
    record.expert_action_kinds = vec![RuleActionKind::Forward];
    record.stop_expert = true;
    let (body, _, sent, _) = drawn(&record);
    let kinds = named::<gtk::DropDown>(&body, "rule-c-0-kind").expect("kinds");
    let listed = kinds.model().expect("a model");
    let words = (0..listed.n_items())
        .filter_map(|at| listed.item(at).and_downcast::<gtk::StringObject>())
        .map(|item| item.string().to_string())
        .collect::<Vec<_>>();
    assert_eq!(
        words,
        [
            l10n::rules_condition_from(),
            l10n::rules_condition_subject(),
            l10n::rules_condition_larger_than(),
            l10n::rules_condition_header(),
        ],
        "the expert kind last, in a section of its own"
    );
    assert!(kinds.header_factory().is_some(), "headed More options");
    kinds.set_selected(3);
    assert_eq!(
        *sent.borrow(),
        [RuleEditorChange::SetConditionKind {
            list: mailcal_bindings::RuleConditionList::Conditions,
            row: 0,
            kind: RuleConditionKind::Header
        }]
    );
    let exception = named::<gtk::DropDown>(&body, "rule-e-0-kind").expect("kinds");
    assert_eq!(
        exception.selected(),
        1,
        "a row already of an expert kind keeps it, under More options"
    );

    let stop = named::<adw::SwitchRow>(&body, "rule-stop").expect("stop");
    let more = stop
        .ancestor(adw::ExpanderRow::static_type())
        .and_downcast::<adw::ExpanderRow>()
        .expect("under More options");
    assert!(!more.is_expanded(), "collapsed");
    let mut on = record;
    on.stop_expert = false;
    let (body, ..) = drawn(&on);
    let stop = named::<adw::SwitchRow>(&body, "rule-stop").expect("stop");
    assert!(
        stop.ancestor(adw::ExpanderRow::static_type()).is_none(),
        "up front"
    );
}

fn an_empty_exception_list_is_its_add_alone() {
    let mut record = editor();
    record.exceptions = Some(Vec::new());
    let (body, ..) = drawn(&record);
    assert!(named::<gtk::Button>(&body, "rule-e-add").is_some());
    assert!(
        !shown(&body)
            .iter()
            .any(|text| text == l10n::rules_exceptions_heading()),
        "no heading over an empty section"
    );
}

fn a_delete_warns_and_a_part_is_removed_with_the_minus() {
    let mut record = editor();
    record.actions[1].destructive = true;
    let (body, ..) = drawn(&record);
    let warning = named::<gtk::Label>(&body, "rule-a-1-warning").expect("the warning");
    assert_eq!(warning.text(), l10n::rules_action_delete_warning());
    assert!(warning.has_css_class("warning"));
    assert!(named::<gtk::Label>(&body, "rule-a-0-warning").is_none());
    let remove = named::<gtk::Button>(&body, "rule-c-0-remove").expect("remove");
    assert_eq!(remove.icon_name().as_deref(), Some(icons::REMOVE_PART));
}
