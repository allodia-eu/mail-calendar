//! The rule editor as the core holds it while it is open (`docs/mail-rules.md`): each field as
//! typed, why one is refused, the kinds the account offers, and what the account would not keep.

use super::{
    RuleActionKind, RuleConditionKind, RuleFolder, RuleLoss, RuleSizeUnit, RuleSummary,
    RuleTextOperator,
    RulesOutcome,
};

/// What Save asks the person before it writes the rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleSaveQuestion {
    /// The rule deletes the mail it matches for good, an action this editor added.
    DeletesMail,
}

/// Why a value in the editor is refused. The client words it beside the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleValueRefusal {
    /// It is empty.
    Empty,
    /// It holds a line break, which no rule can carry.
    LineBreak,
    /// It is not an email address.
    NotAnAddress,
    /// It is not a whole number above zero.
    NotANumber,
    /// It is not a header field's name.
    NotAHeaderName,
}

/// A value as typed, and why it is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleValueView {
    /// The text in the field.
    pub text: String,
    /// Why it is refused, said beside the field once the person has typed in it or pressed Save;
    /// a field just added says nothing yet, though Save is held while any field is refused.
    pub refusal: Option<RuleValueRefusal>,
}

/// One condition or exception row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleConditionRowView {
    /// Its kind.
    pub kind: RuleConditionKind,
    /// How its text is compared, for a text kind.
    pub operator: Option<RuleTextOperator>,
    /// The operators the account offers for its kind.
    pub operators: Vec<RuleTextOperator>,
    /// The header field's name, for [`RuleConditionKind::Header`].
    pub header: Option<RuleValueView>,
    /// Its values, any of which matches; none for a kind without values.
    pub values: Vec<RuleValueView>,
    /// For a size kind, the unit its one value, typed as digits, is in.
    pub size_unit: Option<RuleSizeUnit>,
    /// For a size kind whose value reads as one, its number in `size_unit`.
    pub size_amount: Option<u64>,
    /// Whether another value may be added: a text kind.
    pub can_add_value: bool,
    /// Whether a value may be removed: there is more than one.
    pub can_remove_value: bool,
}

/// One action row.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts about what the row takes, each drawn on its own"
)]
pub struct RuleActionRowView {
    /// Its kind.
    pub kind: RuleActionKind,
    /// Whether the kind files into a folder, so the row draws a folder picker.
    pub takes_folder: bool,
    /// The folder's key, for a kind that names one: always one of the editor's `folders`; `None`
    /// when none is chosen, or the rule names a folder the editor does not offer.
    pub folder: Option<String>,
    /// Where `folder` is `None` on a row read from the server and not changed: the folder the
    /// rule names, by its name with the folders it sits inside, where the account has it but the
    /// editor does not offer it (a JMAP all-mail mailbox). Such a row stays savable.
    pub folder_name: Option<String>,
    /// Whether the row needs a folder and has none, said once the row was touched (a kind chosen,
    /// a folder set) or a held Save asked for every refusal; Save is held either way.
    pub needs_folder: bool,
    /// Where `folder` is `None` on a row read from the server and not changed, and the account
    /// does not have the folder: its path as the rule names it, where it names one. Such a row
    /// stays savable.
    pub folder_path: Option<String>,
    /// Where `folder` is `None` on a row read from the server and not changed: the role of the
    /// folder named, where a client can name it, beside `folder_name`, or alone for a role no
    /// single folder holds; drawn in place of `folder_name`.
    pub folder_role: Option<crate::FolderRole>,
    /// Whether the row was read from the server and names a folder nothing else here names: one
    /// the account no longer has, or one that resolves to no folder. Such a row stays savable.
    pub folder_gone: bool,
    /// The addresses, for a kind that sends mail on.
    pub addresses: Vec<RuleValueView>,
    /// Whether an address may be added: a kind that sends mail on.
    pub can_add_address: bool,
    /// Whether an address may be removed: there is more than one.
    pub can_remove_address: bool,
    /// Whether the kind deletes the mail it matches for good: the row carries a warning.
    pub destructive: bool,
}

/// The editor, open on one rule of one account.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts the editor draws, each on its own"
)]
pub struct RuleEditorView {
    /// The account whose rule it is.
    pub account_id: String,
    /// Whether it makes a new rule: opened on New, or the rule it edited is gone and Save adds
    /// it.
    pub is_new: bool,
    /// The name as typed; `None` where the account keeps no names.
    pub name: Option<String>,
    /// Why the name is refused.
    pub name_refusal: Option<RuleValueRefusal>,
    /// Whether the rule runs; `None` where the account cannot store a rule switched off, and on a
    /// new rule, which starts on: the switch is for a rule that exists.
    pub enabled: Option<bool>,
    /// Whether no later rule runs on mail it matched; `None` where the account cannot say it.
    pub stop: Option<bool>,
    /// Whether the stop switch goes under "More options": it is offered and off.
    pub stop_expert: bool,
    /// Whether any condition suffices; `None` where the account combines them one way only, and
    /// where there are fewer than two conditions, where the choice is not worth asking. The mode
    /// a rule with one condition was read with is written back as it was.
    pub match_any: Option<bool>,
    /// The conditions.
    pub conditions: Vec<RuleConditionRowView>,
    /// The exceptions; `None` where the account keeps none.
    pub exceptions: Option<Vec<RuleConditionRowView>>,
    /// The actions.
    pub actions: Vec<RuleActionRowView>,
    /// The kinds a condition may be.
    pub condition_kinds: Vec<RuleConditionKind>,
    /// The kinds an exception may be.
    pub exception_kinds: Vec<RuleConditionKind>,
    /// The kinds an action may be.
    pub action_kinds: Vec<RuleActionKind>,
    /// Of `condition_kinds` and `exception_kinds`, those a client offers under "More options".
    pub expert_condition_kinds: Vec<RuleConditionKind>,
    /// Of `action_kinds`, those a client offers under "More options".
    pub expert_action_kinds: Vec<RuleActionKind>,
    /// The rule as the draft stands, as a row of the page summarises a rule: what a client words
    /// as a sentence above the fields. A part not filled in yet is left out, never shown as an
    /// error.
    pub preview: RuleSummary,
    /// What Save asks first, where it asks anything: the client asks, and sends a confirmed save.
    /// An unconfirmed save is refused while this is set.
    pub save_asks: Option<RuleSaveQuestion>,
    /// The folders a rule may file into, in the folder pane's order.
    pub folders: Vec<RuleFolder>,
    /// What the account would not keep of the rule as it stands, by part.
    pub problems: Vec<RuleLoss>,
    /// Whether the rule has no action, said once its last action was removed or a held Save asked
    /// for every refusal; Save is held by no action either way.
    pub no_action: bool,
    /// Whether a condition may be added: the account offers a kind for one.
    pub can_add_condition: bool,
    /// Whether an exception may be added.
    pub can_add_exception: bool,
    /// Whether an action may be added.
    pub can_add_action: bool,
    /// Whether Cancel was pressed while the save ran: the editor closes when it ends, and what it
    /// came to is the page's.
    pub closing: bool,
    /// Whether Save may be pressed: nothing is refused, there is an action, and the account
    /// would keep the rule whole.
    pub can_save: bool,
    /// Whether a save runs.
    pub saving: bool,
    /// Why the rules could not be read again since the editor opened: the editor keeps what it
    /// last read, and Save tries again.
    pub read_failure: Option<super::RulesFailure>,
    /// What the last save from this editor came to, while it stays open. Never also the page's.
    pub outcome: Option<RulesOutcome>,
}
