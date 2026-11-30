// Settings → Automatic replies on the harness (docs/automatic-replies.md), alice's JMAP
// VacationResponse: the page draws the core's form, the message is written in the app's composer
// and reaches the form as it is typed, Save writes it and a read brings it back. What the form offers,
// refuses and writes is the core's, pinned in mailcal-app; what is pinned here is that the Windows
// client draws the record, sends each change as its intent, and loses nothing typed in the editor.
// Every case leaves alice's reply switched off, with nothing typed on the form.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(HarnessCollection.Name)]
[Trait("Dataset", "harness")]
public sealed class SettingsAutomaticRepliesTests(HarnessApp harness)
{
    private void Case(string name, Action<App, Element> body) => AutomaticRepliesFlow.Case(harness, name, body);

    [HarnessFact]
    public void AutomaticRepliesSitsAfterRulesAndBeforeNotifications() => harness.Case(nameof(AutomaticRepliesSitsAfterRulesAndBeforeNotifications), app =>
    {
        var categories = new SetupFlow(app).Categories();
        var at = categories.IndexOf(AutomaticRepliesFlow.Tag);
        Assert.True(at > 0 && categories[at - 1] == "rules" && categories[at + 1] == "notifications",
            $"Automatic replies follows Rules and precedes Notifications (docs/settings.md); the order is {string.Join(" | ", categories)}");
    }, app => app.CloseDialogs());

    [HarnessFact]
    public void AMessageWrittenInTheEditorIsSavedAndReadBack() => Case(nameof(AMessageWrittenInTheEditorIsSavedAndReadBack), (app, dialog) =>
    {
        var flow = new AutomaticRepliesFlow(app);
        Assert.False(flow.On(dialog), "the case starts with the reply off");
        // Words of this run's own: the same words as the reply already holds would be no change.
        flow.TypeMessage(dialog, $"Away until Monday, written on Windows ({Guid.NewGuid():N})");
        // The editor's words reach the form as they are typed: the form now holds a change.
        Assert.NotNull(flow.Wait(dialog, "AutomaticRepliesDiscard"));
        app.Agent.SetToggle(flow.Find(dialog, "AutomaticRepliesSwitch")!, true);
        flow.Press(dialog, "AutomaticRepliesSave");
        // Written and read again: the form is the reply as read, so nothing is left to discard.
        Assert.True(flow.Gone(dialog, "AutomaticRepliesDiscard"), "Save writes the reply and the form shows it as read");
        flow.Idle(dialog);
        Assert.Null(flow.Find(dialog, "AutomaticRepliesRefusal_0"));

        // Read again from the server on coming back.
        new SetupFlow(app).OpenCategory("notifications");
        dialog = flow.Page();
        Assert.True(flow.On(dialog), "the reply read back is on");
        Assert.Null(flow.Find(dialog, "AutomaticRepliesDiscard"));
    });

    [HarnessFact]
    public void AStartGivenADayIsADayAndATimeAndTakenAwayIsAsRead() => Case(nameof(AStartGivenADayIsADayAndATimeAndTakenAwayIsAsRead), (app, dialog) =>
    {
        var flow = new AutomaticRepliesFlow(app);
        Assert.NotNull(flow.Find(dialog, "AutomaticRepliesStart_None"));
        app.Agent.SetToggle(flow.Find(dialog, "AutomaticRepliesStart")!, true);
        Assert.NotNull(flow.Wait(dialog, "AutomaticRepliesStart_Day"));
        Assert.NotNull(flow.Find(dialog, "AutomaticRepliesStart_Time"));
        Assert.Null(flow.Find(dialog, "AutomaticRepliesStart_None"));
        Assert.NotNull(flow.Wait(dialog, "AutomaticRepliesDiscard"));
        app.Agent.SetToggle(flow.Find(dialog, "AutomaticRepliesStart")!, false);
        // A day taken away where none was read is the form as read again (rule 10).
        Assert.True(flow.Gone(dialog, "AutomaticRepliesStart_Day"));
        Assert.True(flow.Gone(dialog, "AutomaticRepliesDiscard"), "the form holds no change once the day is taken away again");
    });
}

/// <summary>What is typed in the message reaches the form when the page is left or Settings
/// closed, on a launch whose editor is otherwise read only once a minute, so nothing but that send
/// can carry it.</summary>
[Collection(SlowReplyEditorHarnessCollection.Name)]
[Trait("Dataset", "harness")]
public sealed class SettingsAutomaticRepliesTypingTests(SlowReplyEditorHarnessApp harness)
{

    private void Case(string name, Action<App, AutomaticRepliesFlow, Element> leave) =>
        AutomaticRepliesFlow.Case(harness, name, (app, dialog) =>
        {
            var flow = new AutomaticRepliesFlow(app);
            Assert.Null(flow.Find(dialog, "AutomaticRepliesDiscard"));
            flow.TypeMessage(dialog, $"Typed just before going ({Guid.NewGuid():N})");
            // The keystrokes have landed and no read has carried them yet: the form holds nothing.
            app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(800), floor: TimeSpan.FromSeconds(1));
            Assert.Null(flow.Find(dialog, "AutomaticRepliesDiscard"));
            leave(app, flow, dialog);
            dialog = new SetupFlow(app).OpenCategory(AutomaticRepliesFlow.Tag);
            Assert.NotNull(flow.Wait(dialog, "AutomaticRepliesDiscard"));
        });

    [HarnessFact]
    public void WhatIsTypedIsNotLostOnLeavingThePage() => Case(nameof(WhatIsTypedIsNotLostOnLeavingThePage),
        (app, _, _) => new SetupFlow(app).OpenCategory("notifications"));

    [HarnessFact]
    public void WhatIsTypedIsNotLostOnClosingSettings() => Case(nameof(WhatIsTypedIsNotLostOnClosingSettings),
        // As its close button does: the form is the core's, so it outlives the window.
        (app, _, _) => app.CloseSettings());
}

/// <summary>Settings → Automatic replies driven as a person does.</summary>
internal sealed class AutomaticRepliesFlow(App app)
{
    internal const string Tag = "automatic-replies";
    private static readonly TimeSpan Write = TimeSpan.FromSeconds(30);
    private const ushort VkA = 0x41;
    private const ushort VkControl = 0x11;

    /// <summary>A case on the page, which leaves alice's reply off with nothing typed on the form.</summary>
    internal static void Case(UiApp launch, string name, Action<App, Element> body) =>
        launch.Case(name, app => body(app, new AutomaticRepliesFlow(app).Page()), app =>
        {
            var flow = new AutomaticRepliesFlow(app);
            var dialog = flow.Page();
            if (flow.Find(dialog, "AutomaticRepliesDiscard") is { Enabled: true } discard)
            {
                app.Agent.Invoke(discard);
                Assert.True(flow.Gone(dialog, "AutomaticRepliesDiscard"), "the form is put back to the reply as read");
            }
            if (flow.On(dialog))
            {
                app.Agent.SetToggle(flow.Find(dialog, "AutomaticRepliesSwitch")!, false);
                flow.Press(dialog, "AutomaticRepliesSave");
                Assert.True(flow.Gone(dialog, "AutomaticRepliesDiscard"), "the switched-off reply is written");
            }
            app.CloseDialogs();
        });

    internal Element? Find(Element under, string id) => app.Agent.Find(new Filter { Id = id, Under = under });

    internal Element? Wait(Element under, string id) => app.Agent.Wait(new Filter { Id = id, Under = under }, Write);

    internal bool Gone(Element under, string id) => app.Agent.WaitGone(new Filter { Id = id, Under = under }, Write);

    /// <summary>Whether the reply's switch is on.</summary>
    internal bool On(Element dialog) => app.Agent.Read(Find(dialog, "AutomaticRepliesSwitch")!).Active == true;

    /// <summary>Settings, on Automatic replies, once alice's reply is read: its switch is drawn and
    /// the message's editor holds it, which it is held and says it reads until.</summary>
    internal Element Page()
    {
        var dialog = new SetupFlow(app).OpenCategory(Tag);
        Assert.True(App.Eventually(() => Find(dialog, "AutomaticRepliesSwitch") is { Enabled: true }, Write),
            "alice's automatic reply is read and its form drawn");
        Assert.True(App.Eventually(() => Find(dialog, "AutomaticRepliesEditor") is { } editor && app.Agent.Read(editor).Help.Length == 0, Write),
            "the message's editor has loaded the reply");
        Idle(dialog);
        return dialog;
    }

    internal void Press(Element under, string id)
    {
        Assert.True(App.Eventually(() => Find(under, id) is { Enabled: true }, Write), $"#{id} can be pressed");
        app.Agent.Invoke(Find(under, id)!);
    }

    /// <summary>Waits until no work runs on the page.</summary>
    internal void Idle(Element dialog) =>
        Assert.True(App.Eventually(() => !app.Agent.FindAll(new Filter { Type = "ProgressBar", Under = dialog }).Any(ring => ring.Width > 0), Write),
            "the page's work ends");

    /// <summary>Puts the caret in the message's editor and types <paramref name="text"/> over what
    /// it holds.</summary>
    internal void TypeMessage(Element dialog, string text)
    {
        app.Agent.ScrollIntoView(Find(dialog, "AutomaticRepliesEditor")!);
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(300));
        Input.Click(Find(dialog, "AutomaticRepliesEditor")!);
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(200));
        Input.Chord(VkA, VkControl);
        Input.Type(text);
    }
}
