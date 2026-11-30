// Ctrl+Enter sends from the composer (docs/sending.md rule 7). A send is never pressed here: the
// showcase account is offline, so a message that went would only sit in the Outbox. What can fail
// is that the shortcut is not named on the Send button, and that it sends with no recipient.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(ShowcaseCollection.Name)]
[Trait("Dataset", "showcase")]
public sealed class ComposerSendShortcutTests(ShowcaseApp showcase)
{
    private const ushort VkReturn = 0x0D;
    private const ushort VkControl = 0x11;
    private const int HoverSettleMs = 1800;

    private void Case(string name, Action<App> body) =>
        showcase.Case(name, app =>
        {
            new DraftsFlow(app).OpenNewComposer();
            body(app);
        }, app => app.CloseComposer());

    [OfflineFact]
    public void TheSendButtonNamesTheShortcutInItsTooltip() => Case(nameof(TheSendButtonNamesTheShortcutInItsTooltip), app =>
    {
        // A disabled button raises no tooltip, so the message is addressed first.
        new DraftsFlow(app).SetText("ToField", "someone@test.local");
        var send = app.Agent.Wait(Filter.ById("SendButton", "Button") with { OnScreen = true }, App.Patience)
            ?? throw new InvalidOperationException("the composer drew no Send");
        Input.Hover(app.Steady(send), HoverSettleMs);
        var tips = app.Agent.FindAll(new Filter { Type = "ToolTip" }).Select(t => t.Name).ToList();
        Assert.True(tips.Any(tip => System.Text.RegularExpressions.Regex.IsMatch(tip, @"\S \(\S+\)$")),
            $"the Send button's tooltip is [{string.Join(" | ", tips)}], which does not end in the shortcut in brackets (the key is worded by the catalog, in the app's language)");
    });

    [OfflineFact]
    public void CtrlEnterWithNoRecipientSendsNothing() => Case(nameof(CtrlEnterWithNoRecipientSendsNothing), app =>
    {
        app.ClickToType(app.Agent.Find(Filter.ById("SubjectBox")) ?? throw new InvalidOperationException("the composer has no Subject"));
        Input.Chord(VkReturn, VkControl);
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(300), floor: TimeSpan.FromMilliseconds(800));
        Assert.True(app.Agent.Find(Filter.ById("SendButton")) is not null,
            "Ctrl+Enter closed a composer with nobody in To: the shortcut does not follow Send's enablement");
    });
}
