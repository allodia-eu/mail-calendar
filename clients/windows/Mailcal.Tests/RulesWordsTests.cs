// What Settings → Rules says for each record the core hands it (docs/mail-rules.md), as the Linux
// and Android clients say it. Which kinds, parts and outcomes there are is the core's, pinned in
// mailcal-app; what is pinned here is which catalog words each is said with, and how they join.
// Each catalog word is drawn as its own name in brackets, so a case reads which key it says.

using System.Reflection;
using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class RulesWordsTests
{
    internal static RulesCatalog Catalog()
    {
        var catalog = (RulesCatalog)Activator.CreateInstance(typeof(RulesCatalog), nonPublic: true)!;
        foreach (var property in typeof(RulesCatalog).GetProperties(BindingFlags.Instance | BindingFlags.NonPublic))
        {
            var name = property.Name;
            object said = property.PropertyType switch
            {
                var type when type == typeof(string) => $"[{name}]",
                var type when type == typeof(Func<string, string>) => new Func<string, string>(a => $"[{name} {a}]"),
                var type when type == typeof(Func<string, string, string>) => new Func<string, string, string>((a, b) => $"[{name} {a} {b}]"),
                var type when type == typeof(Func<int, string>) => new Func<int, string>(n => $"[{name} {n}]"),
                _ => new Func<FolderRole, string?>(role => role == FolderRole.Other ? null : $"[{role}]"),
            };
            property.SetValue(catalog, said);
        }
        return catalog;
    }

    private static readonly RulesWords Words = new(Catalog());

    private static RuleConditionSummary Text(RuleConditionKind kind, params string[] values) =>
        new(Kind: kind, Operator: RuleTextOperator.Contains, Header: null, Values: values, SizeUnit: null, SizeAmount: null);

    private static RuleActionSummary Act(RuleActionKind? kind, RuleFolder? folder = null, string? path = null, FolderRole? role = null, params string[] addresses) =>
        new(Kind: kind, TakesFolder: kind is RuleActionKind.MoveToFolder or RuleActionKind.CopyToFolder, Folder: folder,
            FolderPath: path, FolderRole: role, Addresses: addresses, Labels: []);

    private static RuleLabel Label(string name) =>
        new(Id: $"category:{name}", Name: name, Known: true, Chosen: true, Coloured: false, Colour: null,
            Light: new Swatch("#eeeeee", "#111111", "#cccccc"), Dark: new Swatch("#eeeeee", "#111111", "#cccccc"));

    private static RuleFolder Folder(string name, string path, FolderRole? role = null, uint depth = 0) =>
        new(Key: path, Name: name, Path: path, Role: role, Depth: depth);

    private static RuleSummary Summary(RuleConditionSummary[] conditions, RuleActionSummary[] actions, bool any = false, bool stop = false, RuleConditionSummary[]? exceptions = null) =>
        new(MatchAny: any, Conditions: conditions, Exceptions: exceptions ?? [], Actions: actions, Stop: stop);

    [Fact]
    public void AConditionIsItsKindWithItsValuesNeverASentence()
    {
        Assert.Equal(
            "[ConditionFrom] [OperatorContains] ada@test.local [SummaryOr] grace@test.local",
            Words.Condition(Text(RuleConditionKind.From, "ada@test.local", "grace@test.local")));
        Assert.Equal(
            "[ConditionHeader] X-Spam [OperatorContains] yes",
            Words.Condition(Text(RuleConditionKind.Header, "yes") with { Header = "X-Spam" }));
        var size = Text(RuleConditionKind.LargerThan, "512") with { Operator = null, SizeUnit = RuleSizeUnit.Kb, SizeAmount = 512 };
        Assert.Equal("[ConditionLargerThan] [SizeKb 512]", Words.Condition(size));
        Assert.Equal("[ConditionLargerThan] [SizeMb 5]", Words.Condition(size with { SizeUnit = RuleSizeUnit.Mb, SizeAmount = 5 }));
        Assert.Equal("[Kilobytes]", Words.SizeUnit(RuleSizeUnit.Kb));
        Assert.Equal("[Megabytes]", Words.SizeUnit(RuleSizeUnit.Mb));
        // A size the core gives no number for is said as its text.
        Assert.Equal("[ConditionLargerThan] 512", Words.Condition(size with { SizeAmount = null }));
        Assert.Equal("[ConditionHasAttachment]", Words.Condition(Text(RuleConditionKind.HasAttachment) with { Operator = null }));
        Assert.Equal("[SummaryUnknownCondition]", Words.Condition(Text(RuleConditionKind.From) with { Kind = null }));
    }

    [Fact]
    public void AFolderActionNamesItsFolderItsPathOrSaysItIsGone()
    {
        Assert.Equal("[ActionMoveToFolder] [Inbox]", Words.Action(Act(RuleActionKind.MoveToFolder, Folder("INBOX", "INBOX", FolderRole.Inbox))));
        Assert.Equal("[ActionMoveToFolder] Archive / 2025", Words.Action(Act(RuleActionKind.MoveToFolder, Folder("2025", "Archive / 2025", depth: 1))));
        Assert.Equal("[ActionCopyToFolder] Old/Stuff", Words.Action(Act(RuleActionKind.CopyToFolder, path: "Old/Stuff")));
        Assert.Equal("[ActionMoveToFolder] [Archive]", Words.Action(Act(RuleActionKind.MoveToFolder, role: FolderRole.Archive)));
        Assert.Equal("[ActionMoveToFolder] [SummaryUnknownFolder]", Words.Action(Act(RuleActionKind.MoveToFolder)));
        Assert.Equal("[ActionForward] ada@test.local, grace@test.local", Words.Action(Act(RuleActionKind.Forward, addresses: ["ada@test.local", "grace@test.local"])));
        Assert.Equal("[ActionMarkRead]", Words.Action(Act(RuleActionKind.MarkRead)));
        Assert.Equal("[SummaryUnknownAction]", Words.Action(Act(null)));
    }

    [Fact]
    public void AnApplyLabelActionNamesItsLabelsAndIsNeitherDeleteNorBlank()
    {
        var applies = Act(RuleActionKind.ApplyLabel) with { Labels = [Label("Work"), Label("Receipts")] };
        Assert.Equal("[ActionApplyLabel] Work, Receipts", Words.Action(applies));
        Assert.Equal("[LossLabelBesideArchive]", Words.LossReason(RuleLossReason.LabelBesideArchive));
    }

    [Fact]
    public void APickerListsAFolderByItsNameAndShowsAChosenOneByItsPath()
    {
        var nested = Folder("2025", "Archive / 2025", depth: 1);
        Assert.Equal("2025", Words.Folder(nested));
        Assert.Equal("Archive / 2025", Words.FolderPath(nested));
        Assert.Equal("[Trash]", Words.Folder(Folder("Deleted", "Deleted", FolderRole.Trash)));
    }

    [Fact]
    public void AFolderPickerWithNothingChosenSaysWhatTheRowNamesInTheRecordsOrder()
    {
        var row = new RuleActionRow(
            Kind: RuleActionKind.MoveToFolder, TakesFolder: true, Folder: null, FolderName: null, NeedsFolder: false,
            FolderPath: null, FolderRole: null, FolderGone: false, TakesLabels: false, Labels: [], NeedsLabel: false,
            CanAddLabel: false, CanRemoveLabel: false, Addresses: [], CanAddAddress: false,
            CanRemoveAddress: false, Destructive: false, Kinds: []);
        Assert.Equal("[ChooseFolder]", Words.UnchosenFolder(row));
        Assert.Equal("[SummaryUnknownFolder]", Words.UnchosenFolder(row with { FolderGone = true }));
        Assert.Equal("Old", Words.UnchosenFolder(row with { FolderGone = true, FolderPath = "Old" }));
        Assert.Equal("[Archive]", Words.UnchosenFolder(row with { FolderPath = "Old", FolderRole = FolderRole.Archive }));
        Assert.Equal("All Mail", Words.UnchosenFolder(row with { FolderName = "All Mail", FolderRole = FolderRole.Archive }));
    }

    [Fact]
    public void ASummarySaysEachListOnALineAndTheModeOnlyForSeveralConditions()
    {
        var from = Text(RuleConditionKind.From, "bob");
        var subject = Text(RuleConditionKind.Subject, "invoice");
        var read = Act(RuleActionKind.MarkRead);
        Assert.Equal(["[SummaryWhen [ConditionFrom] [OperatorContains] bob]", "[SummaryThen [ActionMarkRead]]"], Words.Summary(Summary([from], [read])));
        Assert.Equal(
            ["[SummaryWhenAny [ConditionFrom] [OperatorContains] bob · [ConditionSubject] [OperatorContains] invoice]",
             "[SummaryExcept [ConditionSubject] [OperatorContains] invoice]",
             "[SummaryThenStop [ActionMarkRead] · [ActionFlag]]"],
            Words.Summary(Summary([from, subject], [read, Act(RuleActionKind.Flag)], any: true, stop: true, exceptions: [subject])));
        Assert.Equal("[SummaryWhenAll [ConditionFrom] [OperatorContains] bob · [ConditionSubject] [OperatorContains] invoice]", Words.Summary(Summary([from, subject], [read]))[0]);
        // An editor's preview leaves out what is not filled in yet, actions included.
        Assert.Equal(["[SummaryEveryMessage]"], Words.Summary(Summary([], [])));
    }

    [Fact]
    public void ThePickerSaysWhatAnAccountOffersOnlyWhereItIsNotRules()
    {
        Assert.Equal("ada@test.local", Words.Account(new RulesAccount("a", "ada@test.local", RulesOffer.Offered)));
        Assert.Equal("ada@test.local · [OfferNotOffered]", Words.Account(new RulesAccount("a", "ada@test.local", RulesOffer.NotOffered)));
        Assert.Equal("ada@test.local · [OfferNotKnownYet]", Words.Account(new RulesAccount("a", "ada@test.local", RulesOffer.NotKnownYet)));
        Assert.Equal("ada@test.local · [OfferNotConnected]", Words.Account(new RulesAccount("a", "ada@test.local", RulesOffer.NotConnected)));
    }

    [Fact]
    public void ARuleIsAskedAboutByItsNameWhereItHasOne()
    {
        Assert.Equal("[DeleteTitleNamed Newsletters]", Words.DeleteTitle("Newsletters"));
        Assert.Equal("[DeleteTitle]", Words.DeleteTitle(null));
        Assert.Equal("[DeleteTitle]", Words.DeleteTitle(string.Empty));
    }

    [Fact]
    public void ARuleWithoutANameIsTitledByWhatItDoes()
    {
        var summary = Summary([Text(RuleConditionKind.From, "bob")], [Act(RuleActionKind.MarkRead), Act(RuleActionKind.Flag)]);
        Assert.Equal("Newsletters", Words.Title("Newsletters", summary));
        Assert.Equal("[TitleUnnamed [ConditionFrom] [OperatorContains] bob [ActionMarkRead]]", Words.Title(null, summary));
        Assert.Equal("[TitleUnnamed [SummaryEveryMessage] [ActionMarkRead]]", Words.Title("", Summary([], [Act(RuleActionKind.MarkRead)])));
        // Kept only as the server's text, it says neither.
        Assert.Equal("[Unnamed]", Words.Title(null, null));
    }

    [Fact]
    public void APartIsCountedFromOne()
    {
        Assert.Equal("[PartCondition 1]", Words.Part(new RulePart.Condition(0)));
        Assert.Equal("[PartException 3]", Words.Part(new RulePart.Exception(2)));
        Assert.Equal("[PartAction 2]", Words.Part(new RulePart.Action(1)));
        Assert.Equal("[PartMode]", Words.Part(new RulePart.Mode()));
        Assert.Equal("[LossLine [PartStop] [LossNotExpressible]]", Words.Loss(new RuleLoss(new RulePart.Stop(), RuleLossReason.NotExpressible)));
    }

    [Fact]
    public void EachOutcomeIsSaidWithWhatTheAccountDidNotKeep()
    {
        RulesOutcome Outcome(RulesResult result) => new(Serial: 1, Change: RulesChangeKind.Save, Result: result, Transient: false);
        Assert.Equal(["[OutcomeSaved]"], Words.Outcome(Outcome(new RulesResult.Saved([]))));
        Assert.False(RulesWords.IsFailure(Outcome(new RulesResult.Saved([]))));
        var lost = new RulesResult.Saved([
            new RuleReceiptRow(Position: 2, Name: null, Kept: RuleKept.Reduced, Losses: [new RuleLoss(new RulePart.Condition(0), RuleLossReason.Approximated)]),
            new RuleReceiptRow(Position: 0, Name: "Bob", Kept: RuleKept.Whole, Losses: []),
        ]);
        Assert.Equal(
            ["[OutcomeSavedWithLosses]", "[ReceiptLine [ReceiptRule 3] [KeptReduced]]", "[LossLine [PartCondition 1] [LossApproximated]]", "Bob"],
            Words.Outcome(Outcome(lost)));
        Assert.True(RulesWords.IsFailure(Outcome(lost)));
        Assert.Equal(["[OutcomeChangedElsewhere]"], Words.Outcome(Outcome(new RulesResult.ChangedElsewhere(RuleElsewhere.Untouched))));
        Assert.Equal(["[OutcomeChangedElsewhere]", "[ElsewhereChanged]"], Words.Outcome(Outcome(new RulesResult.ChangedElsewhere(RuleElsewhere.Changed))));
        Assert.Equal(["[OutcomeChangedElsewhere]", "[OutcomeEditedGone]"], Words.Outcome(Outcome(new RulesResult.ChangedElsewhere(RuleElsewhere.Removed))));
        Assert.Equal(["[OutcomeMayHaveSaved]"], Words.Outcome(Outcome(new RulesResult.MayHaveSaved())));
        Assert.Equal(["[OutcomeNotSaved]", "[FailureStorageFull]"], Words.Outcome(Outcome(new RulesResult.Refused(RulesFailure.StorageFull))));
        Assert.Equal(["[OutcomeAccountGone]"], Words.Outcome(Outcome(new RulesResult.AccountGone())));
        Assert.True(RulesWords.IsFailure(Outcome(new RulesResult.AccountGone())));
    }
}
