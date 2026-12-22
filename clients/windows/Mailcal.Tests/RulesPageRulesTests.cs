// What Settings → Rules decides about drawing the core's records (docs/mail-rules.md rules 11, 12
// and 21; docs/waiting.md rule 8). The records and every control's state are the core's, pinned in
// mailcal-app; what is pinned here is what the client keeps: whether a quiet hold starts, the order
// a kind picker lists, when the editor is drawn again whole, what a field does with a record read
// while it is typed in, where focus goes once the editor closes, and an outcome said once.

using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class RulesPageRulesTests
{
    private static readonly ControlState Free = new(true, false);
    private static readonly ControlState Held = new(false, false);
    private static readonly ControlState Running = new(false, true);

    private static RuleRow Row(string key, ControlState? toggle = null) =>
        new(Id: "r-" + key, Key: key, Name: null, Summary: null, Enabled: true, InError: false, MadeElsewhere: false,
            ReadOnly: false, Toggle: toggle ?? Held, Edit: Held, MoveUp: Held, MoveDown: Held, Delete: Held);

    private static RulesPage Page(RuleRow[] rules, ControlState? refresh = null, RulesOutcome? outcome = null) =>
        new(Accounts: [new RulesAccount("a", "ada@test.local", RulesOffer.Offered)], Selected: "a", Picker: Held,
            State: new RulesListState.Listed(), Rules: rules, Inactive: false, Add: Held, Refresh: refresh ?? Held,
            Remedy: null, Outcome: outcome, EditorOpen: false, FocusAfterEditor: null, FocusPending: false);

    private static RuleValue Value(string text, RuleValueRefusal? refusal = null) => new(text, refusal);

    private static RuleConditionRow Condition(params RuleValue[] values) =>
        new(Kind: RuleConditionKind.From, Operator: RuleTextOperator.Contains, Operators: [RuleTextOperator.Contains, RuleTextOperator.Is],
            Header: null, Values: values, SizeUnit: null, SizeAmount: null, CanAddValue: true, CanRemoveValue: values.Length > 1);

    private static RuleSummary Nothing() => new(false, [], [], [], false);

    private static RuleEditor Editor(RuleConditionRow[] conditions, string name = "", ControlState? save = null) =>
        new(AccountId: "a", IsNew: false, Name: name, NameRefusal: null, Enabled: true, Stop: false, StopExpert: true,
            MatchAny: null, Conditions: conditions, Exceptions: [], Actions: [],
            ConditionKinds: [RuleConditionKind.From, RuleConditionKind.Header, RuleConditionKind.Subject],
            ExceptionKinds: [RuleConditionKind.From], ActionKinds: [RuleActionKind.MarkRead],
            ExpertConditionKinds: [RuleConditionKind.Header], ExpertActionKinds: [], Preview: Nothing(), SaveAsks: null,
            Labels: [], Folders: [], Problems: [], NoAction: true, AddCondition: Free, AddException: Free, AddAction: Free,
            Fields: Free, Save: save ?? Held, Cancel: Free, Outcome: null, ReadFailure: null);

    [Fact]
    public void AQuietHoldStartsOnlyWhileAControlOnThePageRuns()
    {
        Assert.False(RulesPageRules.Runs(Page([Row("k1"), Row("k2")])));
        Assert.True(RulesPageRules.Runs(Page([Row("k1"), Row("k2", toggle: Running)])));
        Assert.True(RulesPageRules.Runs(Page([], refresh: Running)));
    }

    [Fact]
    public void AKindPickerListsTheCommonKindsThenTheExpertOnesAfterMoreOptions()
    {
        var menu = RulesPageRules.Menu(
            [RuleConditionKind.From, RuleConditionKind.Header, RuleConditionKind.Subject], [RuleConditionKind.Header]);
        Assert.Equal([RuleConditionKind.From, RuleConditionKind.Subject, RuleConditionKind.Header], menu.Kinds);
        Assert.Equal(2, menu.MoreFrom);
        Assert.Null(RulesPageRules.Menu([RuleActionKind.MarkRead], []).MoreFrom);
    }

    [Fact]
    public void RecordsWhoseArraysHoldTheSameAreTheSame()
    {
        Assert.True(RulesPageRules.Same(Page([Row("k1")]), Page([Row("k1")])));
        Assert.False(RulesPageRules.Same(Page([Row("k1")]), Page([Row("k1"), Row("k2")])));
        Assert.False(RulesPageRules.Same(Page([Row("k1")]), Page([Row("k1", toggle: Running)])));
    }

    [Fact]
    public void TheEditorKeepsItsShapeWhileOnlyTextsRefusalsAndSaveMove()
    {
        var before = Editor([Condition(Value("bo"))]);
        var typed = Editor([Condition(Value("bob", RuleValueRefusal.NotAnAddress))], name: "Bob", save: Free);
        Assert.True(RulesPageRules.Same(RulesPageRules.Shape(before), RulesPageRules.Shape(typed)));
        // A value added, or the fields held while a save runs, draws the form again whole.
        Assert.False(RulesPageRules.Same(RulesPageRules.Shape(before), RulesPageRules.Shape(Editor([Condition(Value("bo"), Value(""))]))));
        Assert.False(RulesPageRules.Same(RulesPageRules.Shape(before), RulesPageRules.Shape(before with { Fields = Held })));
    }

    [Fact]
    public void TypingASizeKeepsTheEditorsShapeThoughItsNumberMoves()
    {
        // Drawn again whole on each keystroke, the field would be made anew with its caret first,
        // and "512" typed would land as "215".
        RuleConditionRow Size(string text, ulong? kb) =>
            Condition(Value(text)) with { Kind = RuleConditionKind.LargerThan, Operator = null, Operators = [], SizeUnit = RuleSizeUnit.Kb, SizeAmount = kb, CanAddValue = false };
        Assert.True(RulesPageRules.Same(
            RulesPageRules.Shape(Editor([Size("5", 5)])), RulesPageRules.Shape(Editor([Size("51", 51)]))));
        Assert.True(RulesPageRules.Same(
            RulesPageRules.Shape(Editor([Size("51", 51)])), RulesPageRules.Shape(Editor([Size("51x", null)]))));
    }

    [Fact]
    public void AControlHeldForItsOwnReasonIsDrawnHeldAtOnceWhileWorkRuns()
    {
        var look = new HeldLook();
        // Nothing runs: the first rule's Move up is held for its own reason, its Edit free.
        look.Drawing(working: false);
        Assert.False(look.LooksFree("Rule_k1_Up", Held));
        Assert.True(look.LooksFree("Rule_k1_Edit", Free));
        // Work starts and is still quick: what was free keeps its look, Move up stays held.
        look.Drawing(working: true);
        look.Quiet = true;
        Assert.False(look.LooksFree("Rule_k1_Up", Held));
        Assert.True(look.LooksFree("Rule_k1_Edit", Held));
        // A control first drawn while the work runs is held at once; a running one keeps its look.
        Assert.False(look.LooksFree("Rule_k2_Edit", Held));
        Assert.True(look.LooksFree("Rule_k1_Toggle", Running));
        // The work outlasts the threshold: every held control is drawn held.
        look.Quiet = false;
        Assert.False(look.LooksFree("Rule_k1_Edit", Held));
        Assert.True(look.LooksFree("Rule_k1_Toggle", Running));
    }

    [Fact]
    public void WhatASingleLineBoxMakesOfTheRecordsTextIsNotSentAsAnEdit()
    {
        const string LineBreak = "\n";
        var field = new RuleFieldText("a" + LineBreak + "b");
        // The box drops the line break; nobody typed that.
        field.Shown("ab");
        Assert.False(field.Type("ab"));
        Assert.True(field.Type("abc"));
        // The same when the record moves the field to such a text later.
        Assert.True(field.Follow("x" + LineBreak + "y"));
        field.Shown("xy");
        Assert.False(field.Type("xy"));
    }

    [Fact]
    public void AFieldIgnoresARecordThatIsTheCoreCatchingUpWithWhatWasTyped()
    {
        var field = new RuleFieldText("b");
        Assert.True(field.Type("bo"));
        Assert.True(field.Type("bob"));
        Assert.False(field.Type("bob"));
        // The record that holds "bo" was read before the core had "bob": the field stays.
        Assert.False(field.Follow("bo"));
        Assert.Equal("bob", field.Text);
        Assert.False(field.Follow("bob"));
        // A text the field never sent (a row's kind changed) is drawn over what is typed.
        Assert.True(field.Follow("ada@test.local"));
        Assert.Equal("ada@test.local", field.Text);
    }

    [Fact]
    public void FocusGoesBackToTheRuleTheEditorClosedOnElseToNewRule()
    {
        var focus = new RulesFocusReturn();
        Assert.Null(focus.Follow(false, false, "k1", ["k1"]));
        Assert.Null(focus.Follow(true, false, null, ["k1"]));
        Assert.Equal("k1", focus.Follow(false, false, "k1", ["k1", "k2"]));
        // Only once: a later read with the editor still closed moves nothing.
        Assert.Null(focus.Follow(false, false, "k1", ["k1"]));
        Assert.Null(focus.Follow(true, false, null, ["k1"]));
        Assert.Equal(string.Empty, focus.Follow(false, false, null, ["k1"]));
        Assert.Null(focus.Follow(true, false, null, ["k1"]));
        Assert.Equal(string.Empty, focus.Follow(false, false, "gone", ["k1"]));
    }

    [Fact]
    public void FocusWaitsForTheRulesTheEditorSavedToBeListed()
    {
        var focus = new RulesFocusReturn();
        Assert.Null(focus.Follow(true, false, null, ["k1"]));
        // The editor closed before the re-list: neither the new rule nor New rule is chosen yet.
        Assert.Null(focus.Follow(false, true, null, ["k1"]));
        Assert.Null(focus.Follow(false, true, null, ["k1"]));
        Assert.Equal("k2", focus.Follow(false, false, "k2", ["k1", "k2"]));
        Assert.Null(focus.Follow(false, false, "k2", ["k1", "k2"]));
    }

    [Fact]
    public void AnOutcomeIsSaidOnceAndTheOneStandingWhenThePageOpenedIsNot()
    {
        RulesOutcome Outcome(ulong serial) => new(serial, RulesChangeKind.Toggle, new RulesResult.Saved([]), true);
        var said = new RulesOutcomeSerials(3);
        Assert.False(said.Fresh(Outcome(3)));
        Assert.True(said.Fresh(Outcome(4)));
        Assert.False(said.Fresh(Outcome(4)));
        Assert.False(said.Fresh(null));
        Assert.True(new RulesOutcomeSerials(null).Fresh(Outcome(1)));
    }

    [Fact]
    public void AProblemOfARowIsSaidBesideItAndOneOfTheWholeRuleAboveTheRows()
    {
        RuleLoss[] problems =
        [
            new(new RulePart.Condition(1), RuleLossReason.NotExpressible),
            new(new RulePart.Mode(), RuleLossReason.NotExpressible),
            new(new RulePart.Action(1), RuleLossReason.MissingFolder),
        ];
        Assert.Single(RulesPageRules.Of(problems, new RulePart.Condition(1)));
        Assert.Empty(RulesPageRules.Of(problems, new RulePart.Exception(1)));
        Assert.True(RulesPageRules.OfWholeRule(new RulePart.Mode()));
        Assert.False(RulesPageRules.OfWholeRule(new RulePart.Action(0)));
    }
}
