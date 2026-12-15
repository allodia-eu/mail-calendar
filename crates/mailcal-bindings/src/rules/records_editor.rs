//! The rule editor as the core holds it while it is open (`docs/mail-rules.md`). A client draws
//! this, sends each edit as a `RuleEditorChange` the moment it is made, and draws the record
//! again on `Surface::Rules`; it keeps no copy of the rule and decides nothing about it.

use super::records::{
    RuleActionKind, RuleConditionKind, RuleFolder, RuleLabel, RuleLoss, RuleSizeUnit, RuleSummary,
    RuleTextOperator, RulesOutcome,
};
use crate::ControlState;

/// What Save asks the person before the rule is written. The client asks, then sends
/// `RulesIntent::Save { confirmed: true }`; an unconfirmed save is refused while it is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleSaveQuestion {
    /// The rule deletes the mail it matches for good, an action this editor added: asked with
    /// `rules_delete_permanently_confirm_title`, `rules_action_delete_warning` and the button
    /// `rules_delete_permanently_confirm`.
    DeletesMail,
}

/// Why a value is refused. The client words it beside the field; Save is held while any is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleValueRefusal {
    Empty,
    /// A line break, which no rule can carry.
    LineBreak,
    NotAnAddress,
    /// Not a whole number above zero.
    NotANumber,
    NotAHeaderName,
}

/// A field as typed, and why it is refused.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleValue {
    /// The field's text: a client puts it in the field only when it differs, so the caret stays.
    pub text: String,
    /// Why it is refused, drawn beside the field. `None` on a field not typed in yet, until Save
    /// is pressed, so a row just added is not drawn as an error; Save is held either way.
    pub refusal: Option<RuleValueRefusal>,
}

/// One condition or exception row.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleConditionRow {
    /// Its kind, chosen from the editor's `condition_kinds` (or `exception_kinds`).
    pub kind: RuleConditionKind,
    /// How its text is compared, for a kind that compares text.
    pub operator: Option<RuleTextOperator>,
    /// The operators the account offers for the kind: a picker where there are two.
    pub operators: Vec<RuleTextOperator>,
    /// The header field's name, for [`RuleConditionKind::Header`].
    pub header: Option<RuleValue>,
    /// Its values, any one of which matches; none for a kind without values.
    pub values: Vec<RuleValue>,
    /// For a size kind, the unit its one value is in: the field takes digits, with a unit picker
    /// beside it offering both units.
    pub size_unit: Option<RuleSizeUnit>,
    /// For a size kind whose value reads as a whole number, that number in `size_unit`.
    pub size_amount: Option<u64>,
    /// Whether "add a value" is offered: a kind that compares text.
    pub can_add_value: bool,
    /// Whether a value may be removed: there is more than one.
    pub can_remove_value: bool,
}

/// One action row.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleActionRow {
    /// Its kind, chosen from the editor's `action_kinds`.
    pub kind: RuleActionKind,
    /// The kind files into a folder: the row draws a folder picker.
    pub takes_folder: bool,
    /// The chosen folder's key, for a folder kind: always one of the editor's `folders`; `None`
    /// when none is chosen, or the rule names a folder the editor does not offer.
    pub folder: Option<String>,
    /// A row read from the server and not changed whose folder the account has but the editor
    /// does not offer (a JMAP all-mail mailbox): the folder's name with the folders it sits
    /// inside, which the client shows in place of the picker's choice; a client names
    /// `folder_role` instead where it is set. Such a row stays savable.
    pub folder_name: Option<String>,
    /// The row needs a folder and has none: the picker says so. `false` on a row just added and
    /// not touched yet (no kind chosen, no folder set) until a held Save is pressed, so a fresh
    /// row is not drawn as an error; Save is held either way.
    pub needs_folder: bool,
    /// A row read from the server and not changed, whose folder the account does not have: the
    /// path the rule names it by, shown as it is, where it names one. Such a row stays savable.
    pub folder_path: Option<String>,
    /// On a row read from the server and not changed whose `folder` is `None`: the role of the
    /// folder named, where a client can name it, beside `folder_name`, or alone for a role no
    /// single folder of the account holds. The client names the role as it names that role's
    /// folder, in place of `folder_name`.
    pub folder_role: Option<crate::FolderRole>,
    /// The row was read from the server and names a folder the account no longer has, or one
    /// that resolves to no folder. Such a row stays savable.
    ///
    /// What the picker draws, in this order: `folder` → that folder's `path`; `folder_name` → it;
    /// `folder_role` → the role's own name; `folder_path` → it as it is; `folder_gone` → "a folder
    /// this account no longer has"; otherwise "Choose a folder", drawn as an error only where
    /// `needs_folder`.
    pub folder_gone: bool,
    /// The kind applies labels: the row draws a label picker for each of `labels`.
    pub takes_labels: bool,
    /// The labels, for a kind that applies them, each chosen from the editor's `labels` or, on a
    /// row read from the server and not changed, a label the account does not list (`known`
    /// false, drawn by its name). One with `chosen` false is a picker waiting for a label.
    pub labels: Vec<RuleLabel>,
    /// The row has a picker with no label chosen: the picker says so. `false` on a row just added
    /// and not touched yet until a held Save is pressed; Save is held either way.
    pub needs_label: bool,
    /// Whether "add a label" is offered: the account lists more than the row holds, and its rules
    /// apply more than one label to a message (not Gmail's).
    pub can_add_label: bool,
    /// Whether a label may be removed: there is more than one.
    pub can_remove_label: bool,
    /// The addresses, for a kind that sends mail on.
    pub addresses: Vec<RuleValue>,
    /// Whether "add an address" is offered: a kind that sends mail on.
    pub can_add_address: bool,
    /// Whether an address may be removed: there is more than one.
    pub can_remove_address: bool,
    /// The kind deletes the mail it matches for good: the row carries
    /// `rules_action_delete_warning` beside it.
    pub destructive: bool,
    /// The kinds this row may take, of the editor's `action_kinds`: its own kind always, and
    /// Apply label only where no other row holds it (a rule applies its labels in one row). A
    /// client offers these and filters no further, other than leaving out a kind it cannot draw.
    #[uniffi(default = [])]
    pub kinds: Vec<RuleActionKind>,
}

/// The editor, open on one rule of the selected account (pulled after `Surface::Rules`; `None`
/// while none is open). Read from memory.
///
/// A field that is `None` is one the account cannot keep, so the client draws nothing for it:
/// a name, the switch, stop, any-or-all, the exceptions.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleEditor {
    pub account_id: String,
    /// It makes a new rule: opened on New, or the rule it edited was removed elsewhere and Save
    /// adds it.
    pub is_new: bool,
    /// The name as typed; empty is no name.
    pub name: Option<String>,
    pub name_refusal: Option<RuleValueRefusal>,
    /// Whether the rule runs. `None` where the account stores no rule switched off, and on a new
    /// rule, which starts on: the switch is for a rule that exists.
    pub enabled: Option<bool>,
    /// Whether no later rule runs on mail it matched.
    pub stop: Option<bool>,
    /// The stop switch goes under "More options": it is offered and off. On, it is drawn up
    /// front.
    pub stop_expert: bool,
    /// Whether any one condition suffices, rather than all of them. `None` where the account
    /// combines them one way only, and where there are fewer than two conditions, where the
    /// choice is not worth asking.
    pub match_any: Option<bool>,
    /// None: every message.
    pub conditions: Vec<RuleConditionRow>,
    pub exceptions: Option<Vec<RuleConditionRow>>,
    pub actions: Vec<RuleActionRow>,
    /// What a condition row's kind picker offers, in this order.
    pub condition_kinds: Vec<RuleConditionKind>,
    /// What an exception row's kind picker offers.
    pub exception_kinds: Vec<RuleConditionKind>,
    /// What an action row's kind picker offers; "add an action" adds the first.
    pub action_kinds: Vec<RuleActionKind>,
    /// Of `condition_kinds` and `exception_kinds`, those a kind picker offers under "More
    /// options" (`rules_more_options`) rather than up front. A row already of such a kind is
    /// drawn where it is.
    pub expert_condition_kinds: Vec<RuleConditionKind>,
    /// Of `action_kinds`, those offered under "More options", as `expert_condition_kinds`.
    pub expert_action_kinds: Vec<RuleActionKind>,
    /// The rule as the draft stands, in the structure a page row's summary has, so a client
    /// words it with the same `rules_summary_*` keys, as a sentence above the fields. What is not
    /// filled in yet is left out of it, never drawn as an error.
    pub preview: RuleSummary,
    /// What Save asks first, where it asks anything. While it is set, a client asks the person
    /// before it sends `Save { confirmed: true }`.
    pub save_asks: Option<RuleSaveQuestion>,
    /// What an action row's label picker offers, in name order, each with its look: the labels of
    /// the account a rule may apply. None where the account's rules apply no label, and then
    /// `action_kinds` has no `ApplyLabel`.
    pub labels: Vec<RuleLabel>,
    /// What a folder picker offers, in the folder pane's order.
    pub folders: Vec<RuleFolder>,
    /// What the account would not keep of the rule as it stands, each by the part it names: a
    /// client words each beside its row, or above the rows for a part of the whole rule.
    pub problems: Vec<RuleLoss>,
    /// The rule has no action: the editor says so. Said once the last action was removed, or a
    /// held Save is pressed; Save is held by a rule with no action either way.
    pub no_action: bool,
    /// "Add a condition": `None` where the account offers no kind for one; held while a save runs.
    pub add_condition: Option<ControlState>,
    /// "Add an exception", as `add_condition`.
    pub add_exception: Option<ControlState>,
    /// "Add an action", as `add_condition`.
    pub add_action: Option<ControlState>,
    /// Every field and row control: held while a save runs.
    pub fields: ControlState,
    /// Held while a field is refused, there is no action, or the account would not keep the rule
    /// whole; running while the save runs.
    pub save: ControlState,
    /// Closes the editor without writing. Free while a save runs too, so a window closed
    /// meanwhile leaves no editor behind: pressed then, it runs until the save ends, the editor
    /// closes, and what the save came to is the page's `outcome`.
    pub cancel: ControlState,
    /// What the last save came to while the editor stays open: the rules changed elsewhere, or
    /// a refusal. Cleared when the next save starts. Never also the page's `outcome`, so a client
    /// says it once, here.
    pub outcome: Option<RulesOutcome>,
    /// The rules could not be read again since the editor opened, for this reason: the editor
    /// says so, keeps the kinds and folders it had, and Save tries again.
    pub read_failure: Option<super::records::RulesFailure>,
}
