// Settings → Rules in words: every kind, reason and outcome the core's records carry, worded from
// the catalog (docs/mail-rules.md). The core decides what each one is; this only says it, and says
// it as the Linux and Android clients do, so a support answer quotes one summary on all three.
// WinUI-free and L10n-free, so Mailcal.Tests can link it.

using System.Linq;
using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;

namespace Allodia.Mailcal.Services;

/// <summary>The rules page's and the editor's words, from <paramref name="say"/>.</summary>
internal sealed class RulesWords(RulesCatalog say)
{
    /// <summary>Between parts of one line: the conditions of a summary, an account and its offer.</summary>
    private const string Between = " · ";

    /// <summary>What the picker says beside an account that does not offer rules; nothing for one
    /// that does.</summary>
    internal string? Offer(RulesOffer offer) => offer switch
    {
        RulesOffer.NotOffered => say.OfferNotOffered,
        RulesOffer.NotConnected => say.OfferNotConnected,
        RulesOffer.NotKnownYet => say.OfferNotKnownYet,
        _ => null,
    };

    /// <summary>An account as the picker lists it: its address, and what it offers where that is
    /// not rules.</summary>
    internal string Account(RulesAccount account) =>
        Offer(account.Offer) is { } offer ? $"{account.Email}{Between}{offer}" : account.Email;

    internal string Failure(RulesFailure failure) => failure switch
    {
        RulesFailure.Unreachable => say.FailureUnreachable,
        RulesFailure.SignIn => say.FailureSignIn,
        RulesFailure.NotPermitted => say.FailureNotPermitted,
        RulesFailure.StorageFull => say.FailureStorageFull,
        RulesFailure.NotAccepted => say.FailureNotAccepted,
        _ => say.FailureFailed,
    };

    internal string ConditionKind(RuleConditionKind kind) => kind switch
    {
        RuleConditionKind.From => say.ConditionFrom,
        RuleConditionKind.To => say.ConditionTo,
        RuleConditionKind.Cc => say.ConditionCc,
        RuleConditionKind.ToOrCc => say.ConditionToOrCc,
        RuleConditionKind.Subject => say.ConditionSubject,
        RuleConditionKind.Body => say.ConditionBody,
        RuleConditionKind.Header => say.ConditionHeader,
        RuleConditionKind.SentToMe => say.ConditionSentToMe,
        RuleConditionKind.HasAttachment => say.ConditionHasAttachment,
        RuleConditionKind.LargerThan => say.ConditionLargerThan,
        RuleConditionKind.SmallerThan => say.ConditionSmallerThan,
        RuleConditionKind.ImportanceHigh => say.ConditionImportanceHigh,
        _ => say.ConditionImportanceLow,
    };

    internal string Operator(RuleTextOperator op) => op switch
    {
        RuleTextOperator.Contains => say.OperatorContains,
        RuleTextOperator.Is => say.OperatorIs,
        _ => say.OperatorWords,
    };

    internal string ActionKind(RuleActionKind kind) => kind switch
    {
        RuleActionKind.MoveToFolder => say.ActionMoveToFolder,
        RuleActionKind.CopyToFolder => say.ActionCopyToFolder,
        RuleActionKind.MoveToTrash => say.ActionMoveToTrash,
        RuleActionKind.MarkRead => say.ActionMarkRead,
        RuleActionKind.Flag => say.ActionFlag,
        RuleActionKind.ApplyLabel => say.ActionApplyLabel,
        RuleActionKind.MarkImportanceHigh => say.ActionMarkImportanceHigh,
        RuleActionKind.MarkImportanceLow => say.ActionMarkImportanceLow,
        RuleActionKind.Forward => say.ActionForward,
        RuleActionKind.Redirect => say.ActionRedirect,
        _ => say.ActionDelete,
    };

    internal string Refusal(RuleValueRefusal refusal) => refusal switch
    {
        RuleValueRefusal.Empty => say.RefusalEmpty,
        RuleValueRefusal.LineBreak => say.RefusalLineBreak,
        RuleValueRefusal.NotAnAddress => say.RefusalNotAnAddress,
        RuleValueRefusal.NotANumber => say.RefusalNotANumber,
        _ => say.RefusalNotAHeaderName,
    };

    internal string LossReason(RuleLossReason reason) => reason switch
    {
        RuleLossReason.NotExpressible => say.LossNotExpressible,
        RuleLossReason.Approximated => say.LossApproximated,
        RuleLossReason.MissingFolder => say.LossMissingFolder,
        RuleLossReason.ForwardNotAllowed => say.LossForwardNotAllowed,
        RuleLossReason.LimitExceeded => say.LossLimitExceeded,
        RuleLossReason.LabelBesideArchive => say.LossLabelBesideArchive,
        RuleLossReason.InError => say.LossInError,
        RuleLossReason.OtherServer => say.LossOtherServer,
        RuleLossReason.NotWritten => say.LossNotWritten,
        _ => say.LossLeftBeside,
    };

    /// <summary>A part of a rule by its name, counting rows from 1 as a person does.</summary>
    internal string Part(RulePart part) => part switch
    {
        RulePart.Condition at => say.PartCondition(Counted(at.Index)),
        RulePart.Exception at => say.PartException(Counted(at.Index)),
        RulePart.Action at => say.PartAction(Counted(at.Index)),
        RulePart.Mode => say.PartMode,
        RulePart.Stop => say.PartStop,
        RulePart.Enabled => say.PartEnabled,
        RulePart.Name => say.PartName,
        RulePart.Order => say.PartOrder,
        _ => say.PartRule,
    };

    /// <summary>A part lost, and why: "Condition 2: This account’s rules cannot do this."</summary>
    internal string Loss(RuleLoss loss) => say.LossLine(Part(loss.Part), LossReason(loss.Reason));

    /// <summary>How much of a rule was kept; nothing for a rule kept whole.</summary>
    internal string? Kept(RuleKept kept) => kept switch
    {
        RuleKept.Reduced => say.KeptReduced,
        RuleKept.Disabled => say.KeptDisabled,
        RuleKept.NotKept => say.KeptNotKept,
        _ => null,
    };

    /// <summary>A folder as the picker lists it, beside its indent: the app's own word for a role,
    /// else its name.</summary>
    internal string Folder(RuleFolder folder) => Named(folder.Role, folder.Name);

    /// <summary>A folder as a summary and a chosen picker name it: the app's own word for a role,
    /// else its name with the folders it sits inside ("Archive / 2025").</summary>
    internal string FolderPath(RuleFolder folder) => Named(folder.Role, folder.Path);

    private string Named(FolderRole? role, string name) =>
        role is { } known && say.Role(known) is { } word ? word : name;

    /// <summary>What an action row's folder picker says while no folder it offers is chosen, in
    /// the record's order (docs/mail-rules.md rule 15).</summary>
    internal string UnchosenFolder(RuleActionRow row) =>
        row.FolderName
        ?? (row.FolderRole is { } role ? say.Role(role) : null)
        ?? row.FolderPath
        ?? (row.FolderGone ? say.SummaryUnknownFolder : say.ChooseFolder);

    /// <summary>Both units, smallest first: the order the picker draws them in.</summary>
    internal static readonly RuleSizeUnit[] SizeUnits = [RuleSizeUnit.Kb, RuleSizeUnit.Mb];

    /// <summary>A size unit as a picker words it.</summary>
    internal string SizeUnit(RuleSizeUnit unit) => unit == RuleSizeUnit.Mb ? say.Megabytes : say.Kilobytes;

    private string SizeIn(RuleSizeUnit unit, int count) => unit == RuleSizeUnit.Mb ? say.SizeMb(count) : say.SizeKb(count);

    /// <summary>One condition as a kind with its values, never a sentence: "From contains
    /// ada@test.local or grace@test.local", "Larger than 512 KB".</summary>
    internal string Condition(RuleConditionSummary condition)
    {
        if (condition.Kind is not { } kind)
        {
            return say.SummaryUnknownCondition;
        }
        var values = condition is { SizeUnit: { } unit, SizeAmount: { } size }
            ? SizeIn(unit, (int)Math.Min(size, int.MaxValue))
            : string.Join($" {say.SummaryOr} ", condition.Values);
        var parts = new[]
        {
            ConditionKind(kind),
            condition.Header,
            condition.Operator is { } op ? Operator(op) : null,
            values.Length == 0 ? null : values,
        };
        return string.Join(" ", parts.OfType<string>());
    }

    /// <summary>One action as a kind with what it names: "Move to folder Archive", "Forward to
    /// ada@test.local".</summary>
    internal string Action(RuleActionSummary action)
    {
        if (action.Kind is not { } kind)
        {
            return say.SummaryUnknownAction;
        }
        string? named = action.TakesFolder
            ? (action.Folder is { } folder ? FolderPath(folder) : null)
                ?? action.FolderPath
                ?? (action.FolderRole is { } role ? say.Role(role) : null)
                ?? say.SummaryUnknownFolder
            : action.Labels.Length > 0 ? string.Join(", ", action.Labels.Select(label => label.Name))
            : action.Addresses.Length == 0 ? null : string.Join(", ", action.Addresses);
        return named is null ? ActionKind(kind) : $"{ActionKind(kind)} {named}";
    }

    /// <summary>What a rule does, a line per list: its conditions, its exceptions, and its actions
    /// with whether it stops later rules. An editor's preview leaves out what is not filled in.</summary>
    internal string[] Summary(RuleSummary summary)
    {
        var conditions = summary.Conditions.Select(Condition).ToArray();
        var lines = new List<string>
        {
            conditions.Length switch
            {
                0 => say.SummaryEveryMessage,
                1 => say.SummaryWhen(conditions[0]),
                _ when summary.MatchAny => say.SummaryWhenAny(string.Join(Between, conditions)),
                _ => say.SummaryWhenAll(string.Join(Between, conditions)),
            },
        };
        if (summary.Exceptions.Length > 0)
        {
            lines.Add(say.SummaryExcept(string.Join(Between, summary.Exceptions.Select(Condition))));
        }
        if (summary.Actions.Length > 0)
        {
            var actions = string.Join(Between, summary.Actions.Select(Action));
            lines.Add(summary.Stop ? say.SummaryThenStop(actions) : say.SummaryThen(actions));
        }
        return lines.ToArray();
    }

    /// <summary>A rule's title: its name, else its first condition and its first action as the
    /// summary words them ("From has the words bob → Copy to folder Archive / 2026"). A rule kept
    /// only as the server's text, which says neither, is a rule without a name.</summary>
    internal string Title(string? name, RuleSummary? summary)
    {
        if (!string.IsNullOrEmpty(name))
        {
            return name;
        }
        if (summary is null || summary.Actions.Length == 0)
        {
            return say.Unnamed;
        }
        var when = summary.Conditions.Length > 0 ? Condition(summary.Conditions[0]) : say.SummaryEveryMessage;
        return say.TitleUnnamed(when, Action(summary.Actions[0]));
    }

    /// <summary>The question asked before a rule is deleted: by its name where it has one.</summary>
    internal string DeleteTitle(string? name) =>
        string.IsNullOrEmpty(name) ? say.DeleteTitle : say.DeleteTitleNamed(name);

    /// <summary>What a change came to, a line each: the headline, then any rule not kept whole.</summary>
    internal string[] Outcome(RulesOutcome outcome) => outcome.Result switch
    {
        RulesResult.Saved { NotKept.Length: 0 } => [say.OutcomeSaved],
        RulesResult.Saved saved => [say.OutcomeSavedWithLosses, .. saved.NotKept.SelectMany(Receipt)],
        RulesResult.ChangedElsewhere { Edited: RuleElsewhere.Changed } =>
            [say.OutcomeChangedElsewhere, say.ElsewhereChanged],
        RulesResult.ChangedElsewhere { Edited: RuleElsewhere.Removed } =>
            [say.OutcomeChangedElsewhere, say.OutcomeEditedGone],
        RulesResult.ChangedElsewhere => [say.OutcomeChangedElsewhere],
        RulesResult.MayHaveSaved => [say.OutcomeMayHaveSaved],
        RulesResult.Refused refused => [say.OutcomeNotSaved, Failure(refused.Failure)],
        _ => [say.OutcomeAccountGone],
    };

    /// <summary>Whether an outcome reports something that did not go as asked, which is drawn as
    /// an error.</summary>
    internal static bool IsFailure(RulesOutcome outcome) =>
        outcome.Result is not RulesResult.Saved { NotKept.Length: 0 };

    /// <summary>A rule a write did not keep whole: its name or its place, how much was kept, each
    /// part lost.</summary>
    private IEnumerable<string> Receipt(RuleReceiptRow row)
    {
        var rule = string.IsNullOrEmpty(row.Name) ? say.ReceiptRule(Counted(row.Position)) : row.Name;
        yield return Kept(row.Kept) is { } kept ? say.ReceiptLine(rule, kept) : rule;
        foreach (var loss in row.Losses)
        {
            yield return Loss(loss);
        }
    }

    /// <summary>A row or value at <paramref name="index"/>, counted from 1 as a person does.</summary>
    internal static string Counted(uint index) => ((ulong)index + 1).ToString(System.Globalization.CultureInfo.InvariantCulture);
}
