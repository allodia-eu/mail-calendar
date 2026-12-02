// Settings → Rules driven as a person does (docs/mail-rules.md): open the page, wait for the
// selected account's rules, make one in the editor, find a row by what its title says, and delete
// what a case made. The suites on the harness share it, over JMAP Sieve and over ManageSieve.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

internal sealed class RulesFlow(App app)
{
    private static readonly TimeSpan Write = TimeSpan.FromSeconds(30);

    private Agent Agent => app.Agent;

    /// <summary>Settings, on Rules, once the selected account's rules are listed: New rule is drawn.</summary>
    internal Element Page()
    {
        var dialog = new SetupFlow(app).OpenCategory("rules");
        Assert.True(App.Eventually(() => Find(dialog, "RulesNew") is { Enabled: true }, Write),
            $"the harness account's rules are listed with New rule; the page reads {string.Join(" | ", Notes(dialog))}");
        Idle(dialog);
        return dialog;
    }

    internal Element? Find(Element under, string id) => Agent.Find(new Filter { Id = id, Under = under });

    /// <summary>What the page says where it lists no rules.</summary>
    private IEnumerable<string> Notes(Element dialog) =>
        Agent.FindAll(new Filter { Type = "Text", Under = dialog })
            .Where(e => e.Id.StartsWith("Rules", StringComparison.Ordinal))
            .Select(e => $"#{e.Id} '{e.Name}'");

    /// <summary>Presses <paramref name="id"/> once it can be pressed.</summary>
    internal void Press(Element under, string id)
    {
        Assert.True(App.Eventually(() => Find(under, id) is { Enabled: true }, Write), $"#{id} can be pressed");
        Agent.Invoke(Find(under, id)!);
    }

    /// <summary>The rows' titles, top to bottom, each with the key its controls are named by.</summary>
    internal List<(string Key, string Title)> Rows(Element dialog) =>
        Agent.FindAll(new Filter { Type = "Text", Under = dialog })
            .Where(e => e.Id.StartsWith("Rule_", StringComparison.Ordinal) && e.Id.EndsWith("_Title", StringComparison.Ordinal))
            .OrderBy(e => e.Y)
            .Select(e => (e.Id["Rule_".Length..^"_Title".Length], e.Name))
            .ToList();

    /// <summary>The key of the one row whose title holds <paramref name="said"/>, once it is listed.</summary>
    internal string Row(Element dialog, string said)
    {
        string? key = null;
        Assert.True(App.Eventually(() => (key = Rows(dialog).Where(row => row.Title.Contains(said, StringComparison.Ordinal)).Select(row => row.Key).SingleOrDefault()) is not null, Write),
            $"a rule titled with '{said}' is listed; the rows read {string.Join(" | ", Rows(dialog).Select(row => row.Title))}");
        return key!;
    }

    /// <summary>Picks <paramref name="label"/> from the menu button <paramref name="id"/> opens.</summary>
    internal void Pick(Element under, string id, string label)
    {
        Assert.True(App.Eventually(() => Find(under, id) is { Enabled: true }, Write), $"#{id} can be pressed");
        Agent.ScrollIntoView(Find(under, id)!);
        Agent.Settle(quiet: TimeSpan.FromMilliseconds(200));
        Element? item = null;
        if (!app.Open(() => Find(under, id), () => (item = Agent.Find(new Filter { Name = label, Type = "MenuItem" })) is not null))
        {
            throw new InvalidOperationException($"#{id} offers no '{label}'");
        }
        Agent.Invoke(item!);
        Assert.True(App.Eventually(() => Find(under, id)?.Name.EndsWith(label, StringComparison.Ordinal) == true, Write),
            $"#{id} shows '{label}' once picked; it reads '{Find(under, id)?.Name}'");
    }

    /// <summary>Types <paramref name="text"/> into the editor's field <paramref name="id"/>.</summary>
    internal void Type(Element under, string id, string text)
    {
        var field = Agent.Wait(new Filter { Id = id, Type = "Edit", Under = under }, Write)
            ?? throw new InvalidOperationException($"the editor draws no #{id}");
        Agent.SetText(field, text);
    }

    /// <summary>Opens the editor on a new rule: mail from <paramref name="sender"/> is marked
    /// read. The editor is left open.</summary>
    internal void Draft(Element dialog, string sender)
    {
        Press(dialog, "RulesNew");
        Assert.NotNull(Agent.Wait(new Filter { Id = "RuleEditorTitle", Under = dialog }, Write));
        Type(dialog, "RuleCondition_0_Value_0", sender);
        Pick(dialog, "RuleAction_0_Kind", Catalog.English("rules_action_mark_read"));
    }

    /// <summary>Makes a rule marking mail from <paramref name="sender"/> read, and returns its key.</summary>
    internal string Add(Element dialog, string sender)
    {
        Draft(dialog, sender);
        Save(dialog);
        var key = Row(dialog, sender);
        Idle(dialog);
        return key;
    }

    /// <summary>Presses Save and waits for the editor to close.</summary>
    internal void Save(Element dialog)
    {
        Press(dialog, "RuleSave");
        Assert.True(Agent.WaitGone(new Filter { Id = "RuleEditorTitle", Under = dialog }, Write),
            $"the editor closes once its rule is written; it says {string.Join(" | ", Notes(dialog).Concat(Said(dialog, "RuleEditor")))}");
    }

    /// <summary>The lines named <paramref name="prefix"/> and a number, or a word after it, in order.</summary>
    internal IEnumerable<string> Said(Element dialog, string prefix) =>
        Agent.FindAll(new Filter { Type = "Text", Under = dialog })
            .Where(e => e.Id.StartsWith(prefix + "_", StringComparison.Ordinal) || (e.Id.StartsWith(prefix, StringComparison.Ordinal) && e.Name.Length > 0))
            .OrderBy(e => e.Y)
            .Select(e => e.Name);

    /// <summary>Waits until no work runs on the page: a control held while work runs refuses a
    /// press, and keeps its usual look while the work is quick (docs/waiting.md rule 8).</summary>
    internal void Idle(Element dialog) =>
        Assert.True(App.Eventually(() => !Agent.FindAll(new Filter { Type = "ProgressBar", Under = dialog }).Any(ring => ring.Width > 0), Write),
            "the page's work ends");

    /// <summary>Deletes the rule keyed <paramref name="key"/>, answering the question Delete asks.</summary>
    internal void Delete(Element dialog, string key)
    {
        Press(dialog, $"Rule_{key}_Delete");
        app.Answer($"Rule_{key}_DeleteAsk", action: true);
        Assert.True(Agent.WaitGone(new Filter { Id = $"Rule_{key}_Title", Under = dialog }, Write), "the deleted rule's row goes");
        Idle(dialog);
    }

    /// <summary>Deletes every rule whose title holds <paramref name="marker"/>, so a case starts
    /// from rules an earlier run did not leave behind.</summary>
    internal void Forget(Element dialog, string marker)
    {
        for (var left = 0; left < 10; left++)
        {
            var row = Rows(dialog).FirstOrDefault(row => row.Title.Contains(marker, StringComparison.Ordinal));
            if (row.Key is null)
            {
                return;
            }
            Delete(dialog, row.Key);
        }
    }
}
