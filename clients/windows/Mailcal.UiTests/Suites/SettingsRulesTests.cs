// Settings → Rules on the harness (docs/mail-rules.md), over JMAP Sieve and over ManageSieve: each change a person makes
// is written to alice's server and read back. What the page offers and what a change comes to are
// the core's, pinned in mailcal-app; what is pinned here is that the Windows client draws the
// records, sends each press as its intent, words the rows as the other clients do, and keeps the
// focus and the row's height where a person expects them. The cases make rules whose sender is
// their own marker, and delete them again, so alice's rules are as an earlier run found them.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(HarnessCollection.Name)]
[Trait("Dataset", "harness")]
public sealed class SettingsRulesTests(HarnessApp harness) : RulesCases(harness);

/// <summary>The same cases over ManageSieve, the IMAP account's rules (docs/mail-rules.md rule 2).</summary>
[Collection(ImapHarnessCollection.Name)]
[Trait("Dataset", "harness")]
public sealed class SettingsRulesImapTests(ImapHarnessApp harness) : RulesCases(harness);

/// <summary>The cases, on whichever launch the suite above them gives.</summary>
public abstract class RulesCases(HarnessApp harness)
{
    private const string Marker = "rules-ui-";

    private void Case(string name, Action<App, RulesFlow, Element> body) =>
        harness.Case(name, app =>
        {
            var rules = new RulesFlow(app);
            var dialog = rules.Page();
            rules.Forget(dialog, Marker);
            body(app, rules, dialog);
        }, app =>
        {
            var rules = new RulesFlow(app);
            var dialog = new SetupFlow(app).OpenCategory("rules");
            if (rules.Find(dialog, "RuleCancel") is { } cancel)
            {
                app.Agent.Invoke(cancel);
            }
            rules.Forget(rules.Page(), Marker);
            app.CloseDialogs();
        });

    [HarnessFact]
    public void RulesSitsAfterLabelsAndBeforeAutomaticReplies() => harness.Case(nameof(RulesSitsAfterLabelsAndBeforeAutomaticReplies), app =>
    {
        var categories = new SetupFlow(app).Categories();
        var at = categories.IndexOf("rules");
        Assert.True(at > 0 && categories[at + 1] == "automatic-replies" && categories[at - 1] == "labels",
            $"Rules follows Labels and precedes Automatic replies (docs/settings.md); the order is {string.Join(" | ", categories)}");
    }, app => app.CloseDialogs());

    [HarnessFact]
    public void ARuleMadeInTheEditorIsListedTitledByWhatItDoes() => Case(nameof(ARuleMadeInTheEditorIsListedTitledByWhatItDoes), (app, rules, dialog) =>
    {
        var sender = Marker + "made@test.local";
        rules.Draft(dialog, sender);
        // The sentence above the fields follows what is typed, worded as a row's summary.
        Assert.True(App.Eventually(() => rules.Said(dialog, "RulePreview").Any(line => line.Contains(sender, StringComparison.Ordinal)), TimeSpan.FromSeconds(5)),
            $"the preview says the rule as it stands; it reads {string.Join(" | ", rules.Said(dialog, "RulePreview"))}");
        rules.Save(dialog);
        var key = rules.Row(dialog, sender);
        // Unnamed, it is titled by its first condition and its first action, as on Linux and Android.
        var title = rules.Rows(dialog).Single(row => row.Key == key).Title;
        Assert.Contains(Catalog.English("rules_action_mark_read"), title, StringComparison.Ordinal);
        // Focus goes back to the rule the editor saved.
        Assert.True(App.Eventually(() => app.Agent.Focused()?.Id == $"Rule_{key}_Edit", TimeSpan.FromSeconds(5)),
            $"the saved rule's Edit takes the focus; it is on #{app.Agent.Focused()?.Id}");
    });

    [HarnessFact]
    public void ASwitchedOffRuleSaysOffBesideItsTitleAndKeepsItsHeight() => Case(nameof(ASwitchedOffRuleSaysOffBesideItsTitleAndKeepsItsHeight), (app, rules, dialog) =>
    {
        var key = rules.Add(dialog, Marker + "off@test.local");
        var toggle = $"Rule_{key}_Toggle";
        double Below()
        {
            app.Agent.ScrollIntoView(rules.Find(dialog, $"Rule_{key}_Summary_0")!);
            app.Agent.Settle();
            var (summary, title) = (rules.Find(dialog, $"Rule_{key}_Summary_0")!, rules.Find(dialog, $"Rule_{key}_Title")!);
            Assert.True(summary.Rendered && title.Rendered, "the row is on screen to be measured");
            return summary.Y - title.Y;
        }
        var before = Below();
        Assert.True(app.Agent.Read(rules.Find(dialog, toggle)!).Active, "a new rule runs");
        // Flipped where the keyboard is, so the focus is followed across the write.
        app.Agent.Focus(rules.Find(dialog, toggle)!);
        app.Agent.SetToggle(rules.Find(dialog, toggle)!, false);
        Assert.True(App.Eventually(() => rules.Find(dialog, $"Rule_{key}_Off") is not null, TimeSpan.FromSeconds(30)),
            "the switched rule says Off beside its title");
        rules.Idle(dialog);
        Assert.False(app.Agent.Read(rules.Find(dialog, toggle)!).Active);
        Assert.True(App.Eventually(() => app.Agent.Focused()?.Id == toggle, TimeSpan.FromSeconds(5)),
            $"the switch keeps the focus across its write; it is on #{app.Agent.Focused()?.Id}");
        var after = Below();
        Assert.True(Math.Abs(after - before) < 1, $"the row keeps its height: its summary sat {before} below its title, and {after} once off");
        app.Agent.SetToggle(rules.Find(dialog, toggle)!, true);
        Assert.True(App.Eventually(() => rules.Find(dialog, $"Rule_{key}_Off") is null, TimeSpan.FromSeconds(30)), "switched back on, Off goes");
    });

    [HarnessFact]
    public void MovingARuleDownSwapsItWithTheNext() => Case(nameof(MovingARuleDownSwapsItWithTheNext), (app, rules, dialog) =>
    {
        var first = rules.Add(dialog, Marker + "first@test.local");
        var second = rules.Add(dialog, Marker + "second@test.local");
        List<string> Order() => rules.Rows(dialog).Select(row => row.Key).Where(key => key == first || key == second).ToList();
        Assert.Equal([first, second], Order());
        // Pressed from the keyboard's focus, as a person does, so it is the focus that is followed.
        app.Agent.Focus(rules.Find(dialog, $"Rule_{first}_Down")!);
        Assert.Equal($"Rule_{first}_Down", app.Agent.Focused()?.Id);
        rules.Press(dialog, $"Rule_{first}_Down");
        Assert.True(App.Eventually(() => Order().SequenceEqual([second, first]), TimeSpan.FromSeconds(30)),
            $"the rule moved below the next; the order is {string.Join(" | ", rules.Rows(dialog).Select(row => row.Title))}");
        // The focus stays on the moved rule's control, found by its key, not its place.
        Assert.True(App.Eventually(() => app.Agent.Focused()?.Id?.StartsWith($"Rule_{first}_", StringComparison.Ordinal) == true, TimeSpan.FromSeconds(5)),
            $"the focus stays on the moved rule ({first}, below {second}); it is on #{app.Agent.Focused()?.Id}");
    });

    [HarnessFact]
    public void AnEditIsWrittenAndTheRowSaysWhatTheRuleNowDoes() => Case(nameof(AnEditIsWrittenAndTheRowSaysWhatTheRuleNowDoes), (app, rules, dialog) =>
    {
        var key = rules.Add(dialog, Marker + "before@test.local");
        rules.Press(dialog, $"Rule_{key}_Edit");
        Assert.NotNull(app.Agent.Wait(new Filter { Id = "RuleEditorTitle", Under = dialog }, TimeSpan.FromSeconds(10)));
        Assert.Equal(Catalog.English("rules_editor_edit_title"), rules.Find(dialog, "RuleEditorTitle")!.Name);
        rules.Type(dialog, "RuleCondition_0_Value_0", Marker + "after@test.local");
        // Saved at once: the edit is sent as it is made, before a Save pressed straight after it.
        rules.Save(dialog);
        rules.Row(dialog, Marker + "after@test.local");
        Assert.DoesNotContain(rules.Rows(dialog), row => row.Title.Contains(Marker + "before@", StringComparison.Ordinal));
    });

    [HarnessFact]
    public void ARuleThatDeletesMailAsksBeforeItIsSaved() => Case(nameof(ARuleThatDeletesMailAsksBeforeItIsSaved), (app, rules, dialog) =>
    {
        var sender = Marker + "gone@test.local";
        rules.Draft(dialog, sender);
        rules.Pick(dialog, "RuleAction_0_Kind", Catalog.English("rules_action_delete"));
        Assert.NotNull(app.Agent.Wait(new Filter { Id = "RuleAction_0_DeleteWarning", Under = dialog }, TimeSpan.FromSeconds(5)));
        rules.Press(dialog, "RuleSave");
        // Asked, and nothing written until the person says so.
        app.Question("RuleSaveAsks");
        Assert.NotNull(rules.Find(dialog, "RuleEditorTitle"));
        app.Answer("RuleSaveAsks", action: true);
        Assert.True(app.Agent.WaitGone(new Filter { Id = "RuleEditorTitle", Under = dialog }, TimeSpan.FromSeconds(30)), "confirmed, the rule is written");
        rules.Row(dialog, sender);
    });

    [HarnessFact]
    public void TheDeleteQuestionStaysOpenWhileTheRulesAreReadAgain() => Case(nameof(TheDeleteQuestionStaysOpenWhileTheRulesAreReadAgain), (app, rules, dialog) =>
    {
        var key = rules.Add(dialog, Marker + "asked@test.local");
        rules.Press(dialog, $"Rule_{key}_Delete");
        app.Question($"Rule_{key}_DeleteAsk");
        // A read again lists the rules under new ids; the question is the rule's, not the listing's.
        rules.Press(dialog, "RulesRefresh");
        rules.Idle(dialog);
        Assert.NotNull(app.FindQuestion($"Rule_{key}_DeleteAsk"));
        app.Answer($"Rule_{key}_DeleteAsk", action: true);
        Assert.True(app.Agent.WaitGone(new Filter { Id = $"Rule_{key}_Title", Under = dialog }, TimeSpan.FromSeconds(30)), "confirmed, the rule goes");
    });

    [HarnessFact]
    public void ClosingSettingsWithTheEditorOpenLeavesNoEditorToComeBackTo() => Case(nameof(ClosingSettingsWithTheEditorOpenLeavesNoEditorToComeBackTo), (app, rules, dialog) =>
    {
        rules.Draft(dialog, Marker + "abandoned@test.local");
        app.CloseDialogs();
        var reopened = rules.Page();
        Assert.Null(rules.Find(reopened, "RuleEditorTitle"));
        Assert.DoesNotContain(rules.Rows(reopened), row => row.Title.Contains(Marker + "abandoned@", StringComparison.Ordinal));
    });

    [HarnessFact]
    public void DeletingARuleAsksFirstAndTakesItsRowAway() => Case(nameof(DeletingARuleAsksFirstAndTakesItsRowAway), (app, rules, dialog) =>
    {
        var key = rules.Add(dialog, Marker + "delete@test.local");
        rules.Press(dialog, $"Rule_{key}_Delete");
        app.Question($"Rule_{key}_DeleteAsk");
        app.Answer($"Rule_{key}_DeleteAsk", action: false);
        Assert.NotNull(rules.Find(dialog, $"Rule_{key}_Title"));
        rules.Delete(dialog, key);
    });

    [HarnessFact]
    public void EscapeAndBackStepOutOfTheEditorAsItsCancelDoesAndLeaveTheWindowOpen() => Case(nameof(EscapeAndBackStepOutOfTheEditorAsItsCancelDoesAndLeaveTheWindowOpen), (app, rules, dialog) =>
    {
        var before = rules.Rows(dialog).Count;
        rules.Draft(dialog, Marker + "escaped@test.local");
        Input.BringToFront(app.SettingsWindow()!.Hwnd);
        Input.Press(Input.Escape);
        Assert.True(app.Agent.WaitGone(new Filter { Id = "RuleEditorTitle", Under = dialog }, TimeSpan.FromSeconds(10)), "Escape closes the editor, as Cancel does");
        Assert.NotNull(app.SettingsWindow());
        Assert.Equal(before, rules.Rows(dialog).Count);

        rules.Draft(dialog, Marker + "back@test.local");
        app.Agent.Invoke(app.Agent.Find(new Filter { Id = "NavigationViewBackButton", Under = dialog })
            ?? throw new InvalidOperationException("the editor shows no Back button"));
        Assert.True(app.Agent.WaitGone(new Filter { Id = "RuleEditorTitle", Under = dialog }, TimeSpan.FromSeconds(10)), "Back closes the editor, as Cancel does");
        Assert.Equal(before, rules.Rows(dialog).Count);
    });

    [HarnessFact]
    public void CancellingANewRuleWritesNothingAndGivesFocusToNewRule() => Case(nameof(CancellingANewRuleWritesNothingAndGivesFocusToNewRule), (app, rules, dialog) =>
    {
        var before = rules.Rows(dialog).Count;
        rules.Draft(dialog, Marker + "cancelled@test.local");
        rules.Press(dialog, "RuleCancel");
        Assert.True(app.Agent.WaitGone(new Filter { Id = "RuleEditorTitle", Under = dialog }, TimeSpan.FromSeconds(10)), "Cancel closes the editor");
        Assert.Equal(before, rules.Rows(dialog).Count);
        Assert.True(App.Eventually(() => app.Agent.Focused()?.Id == "RulesNew", TimeSpan.FromSeconds(5)),
            $"New rule takes the focus; it is on #{app.Agent.Focused()?.Id}");
    });

    [HarnessFact]
    public void TheFolderPickerSaysHowDeepEachFolderSits() => Case(nameof(TheFolderPickerSaysHowDeepEachFolderSits), (app, rules, dialog) =>
    {
        rules.Press(dialog, "RulesNew");
        Assert.NotNull(app.Agent.Wait(new Filter { Id = "RuleEditorTitle", Under = dialog }, TimeSpan.FromSeconds(30)));
        rules.Pick(dialog, "RuleAction_0_Kind", Catalog.English("rules_action_move_to_folder"));
        var picker = app.Agent.Wait(new Filter { Id = "RuleAction_0_Folder", Under = dialog }, TimeSpan.FromSeconds(30))
            ?? throw new InvalidOperationException("Move to folder draws no folder picker");
        app.Agent.ScrollIntoView(picker);
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(200));
        Assert.True(app.Open(() => app.Agent.Find(new Filter { Id = "RuleAction_0_Folder", Under = dialog }), () => app.Agent.Find(new Filter { Name = "Acme", Type = "MenuItem" }) is not null),
            "the folder picker opens on the harness's folders");
        // The harness's Projects/Clients/Acme, each a level deeper than the one it sits in, as the
        // folder pane draws them; the picker's indent is drawn with the same depth.
        int? Level(string folder) =>
            app.Agent.Read(app.Agent.Wait(new Filter { Name = folder, Type = "MenuItem" }, TimeSpan.FromSeconds(5))
                ?? throw new InvalidOperationException($"the folder picker offers no '{folder}'")).Level;
        try
        {
            Assert.Equal(new int?[] { 1, 2, 3 }, new[] { Level("Projects"), Level("Clients"), Level("Acme") });
        }
        finally
        {
            // An open list keeps the page from being drawn again, so the case's cleanup would wait.
            app.Agent.Collapse(picker);
        }
    });

    [HarnessFact]
    public void ARuleFilingIntoARoleFolderNamesItAsTheFolderPaneDoes() => Case(nameof(ARuleFilingIntoARoleFolderNamesItAsTheFolderPaneDoes), (app, rules, dialog) =>
    {
        // The server calls this folder "Junk Mail"; the app's word for it comes from its role.
        var junk = Catalog.English("folder_junk");
        var sender = Marker + "role@test.local";
        rules.Draft(dialog, sender);
        rules.Pick(dialog, "RuleAction_0_Kind", Catalog.English("rules_action_move_to_folder"));
        rules.Pick(dialog, "RuleAction_0_Folder", junk);
        rules.Save(dialog);
        rules.Row(dialog, sender);
        var title = rules.Rows(dialog).Single(row => row.Title.Contains(sender, StringComparison.Ordinal)).Title;
        Assert.Contains(junk, title, StringComparison.Ordinal);
        Assert.DoesNotContain("Junk Mail", title, StringComparison.Ordinal);
    });
}
