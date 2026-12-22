// Settings as a window of its own (docs/settings.md): owned by the mailbox and modeless, one at a
// time, opened from the gear or Ctrl+,, and left by its own close button. Escape, Alt+Left and Back
// step out of a sub-page and never close the window.

using System.Runtime.InteropServices;
using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(ShowcaseCollection.Name)]
[Trait("Dataset", "showcase")]
public sealed class SettingsWindowTests(ShowcaseApp showcase)
{
    private const uint GwOwner = 4;

    [DllImport("user32.dll")] private static extern nint GetWindow(nint hwnd, uint command);
    [DllImport("user32.dll")] private static extern bool IsWindowEnabled(nint hwnd);

    private void Case(string name, Action<App, SetupFlow> body) =>
        showcase.Case(name, app => body(app, new SetupFlow(app)), app => app.CloseDialogs());

    private static Element OpenAccountPage(App app, SetupFlow settings) =>
        settings.OpenAccount(settings.AccountRows()[0].Name);

    private static bool OnAccountPage(App app, Element settings, bool wait = false) =>
        wait
            ? app.Agent.Wait(new Filter { Id = "AccountRemove", Under = settings }, TimeSpan.FromSeconds(10)) is not null
            : app.Agent.Find(new Filter { Id = "AccountRemove", Under = settings }) is not null;

    [OfflineFact]
    public void SettingsIsAWindowTheMailboxOwnsAndStaysUsableBeside() => Case(nameof(SettingsIsAWindowTheMailboxOwnsAndStaysUsableBeside), (app, settings) =>
    {
        settings.Settings();
        var window = app.SettingsWindow() ?? throw new InvalidOperationException("no Settings window is open");
        Assert.Equal(app.Mailbox.Hwnd, GetWindow((nint)window.Hwnd, GwOwner));
        Assert.True(IsWindowEnabled((nint)app.Mailbox.Hwnd), "the mailbox is not disabled while Settings is open");
    });

    // The title is drawn through a template that reads its text by name, which a native build answers
    // with nothing when the type is not marked for it.
    [OfflineFact]
    public void EveryPageIsTitledAsItsCategoryAndASubPageByWhatItShows() => Case(nameof(EveryPageIsTitledAsItsCategoryAndASubPageByWhatItShows), (app, settings) =>
    {
        string? Title(string id) => app.Agent.Find(new Filter { Id = id, Under = settings.Settings() })?.Name;
        foreach (var tag in settings.Categories())
        {
            var dialog = settings.OpenCategory(tag);
            var label = app.Agent.Find(new Filter { Id = $"SettingsCategory_{tag}", Under = dialog })?.Name;
            Assert.False(string.IsNullOrEmpty(label), $"the category {tag} has a name");
            Assert.True(App.Eventually(() => Title("SettingsPageTitle") == label, TimeSpan.FromSeconds(5)),
                $"the page of {tag} is titled '{label}'; it reads '{Title("SettingsPageTitle")}'");
        }
        OpenAccountPage(app, settings);
        Assert.True(App.Eventually(() => Title("AccountPageTitle")?.Contains('@') == true, TimeSpan.FromSeconds(5)),
            $"an account's page is titled by its address; it reads '{Title("AccountPageTitle")}'");
    });

    [OfflineFact]
    public void AnAccountRowIsOneButtonTheKeyboardReachesNamesAndOpens() => Case(nameof(AnAccountRowIsOneButtonTheKeyboardReachesNamesAndOpens), (app, settings) =>
    {
        var row = settings.AccountRows()[0];
        var dialog = settings.Settings();
        app.Agent.Focus(row);
        Input.BringToFront(app.SettingsWindow()!.Hwnd);
        // Away from the row and back with the Tab key, so the row is a stop of its own.
        Input.Chord(Input.Tab, Input.Shift);
        Input.Press(Input.Tab);
        // Waited for: a key press returns before the app has handled it.
        Assert.True(App.Eventually(() => app.Agent.Focused() is { Type: "Button" } focused && focused.Name == row.Name, TimeSpan.FromSeconds(5)),
            $"Tab comes back to the row's button; the focus is on '{app.Agent.Focused()?.Name}'");
        Input.Press(Input.Enter);
        Assert.True(OnAccountPage(app, dialog, wait: true), "Enter on the focused row opens the account's page");
    });

    [OfflineFact]
    public void CtrlCommaOpensSettingsAndAnotherOpenKeepsTheOneWindow() => Case(nameof(CtrlCommaOpensSettingsAndAnotherOpenKeepsTheOneWindow), (app, settings) =>
    {
        app.CloseSettings();
        Input.BringToFront(app.Mailbox.Hwnd);
        Input.Chord(Input.Comma, Input.Control);
        Assert.True(App.Eventually(() => app.SettingsWindow() is not null, TimeSpan.FromSeconds(10)), "Ctrl+, opens Settings");
        settings.Settings();
        Input.BringToFront(app.Mailbox.Hwnd);
        Assert.Equal(1, app.Agent.Windows().Count(w => w.Kind == "SettingsWindow"));
    });

    [OfflineFact]
    public void EscapeOnATopPageLeavesTheWindowOpen() => Case(nameof(EscapeOnATopPageLeavesTheWindowOpen), (app, settings) =>
    {
        settings.OpenCategory("general");
        Input.BringToFront(app.SettingsWindow()!.Hwnd);
        Input.Press(Input.Escape);
        Input.Chord(Input.Left, Input.Alt);
        Assert.NotNull(app.SettingsWindow());
        Assert.NotNull(app.Agent.Find(new Filter { Id = "SettingsCategory_general", Under = app.SettingsContent()! }));
    });

    [OfflineFact]
    public void AQuestionInSettingsIsADialogOverTheSettingsWindowAndEscapeClosesOnlyIt() => Case(nameof(AQuestionInSettingsIsADialogOverTheSettingsWindowAndEscapeClosesOnlyIt), (app, settings) =>
    {
        var content = OpenAccountPage(app, settings);
        app.Agent.Invoke(app.Agent.Find(new Filter { Id = "AccountRemove", Under = content })
            ?? throw new InvalidOperationException("the account page offers no Remove"));
        app.Question("AccountRemove");
        Assert.Null(app.Agent.Find(new Filter { Type = "Window", Window = app.Mailbox.Hwnd, Has = Filter.ById("AccountRemoveMessage") }));
        Assert.True(IsWindowEnabled((nint)app.Mailbox.Hwnd), "the mailbox is not disabled while Settings asks");
        Input.BringToFront(app.SettingsWindow()!.Hwnd);
        Input.Press(Input.Escape);
        Assert.True(app.QuestionGone("AccountRemove"), "Escape closes the question");
        Assert.NotNull(app.SettingsWindow());
        Assert.True(OnAccountPage(app, content), "and leaves the page it asked about");
    });

    [OfflineFact]
    public void EscapeAltLeftAndBackStepOutOfAnAccountPage() => Case(nameof(EscapeAltLeftAndBackStepOutOfAnAccountPage), (app, settings) =>
    {
        var content = OpenAccountPage(app, settings);
        Assert.NotNull(app.Agent.Find(new Filter { Id = "NavigationViewBackButton", Under = content }));
        Input.BringToFront(app.SettingsWindow()!.Hwnd);
        Input.Press(Input.Escape);
        Assert.True(App.Eventually(() => !OnAccountPage(app, content), TimeSpan.FromSeconds(10)), "Escape goes back to the account list");
        Assert.NotNull(app.SettingsWindow());

        content = OpenAccountPage(app, settings);
        Input.BringToFront(app.SettingsWindow()!.Hwnd);
        Input.Chord(Input.Left, Input.Alt);
        Assert.True(App.Eventually(() => !OnAccountPage(app, content), TimeSpan.FromSeconds(10)), "Alt+Left goes back to the account list");

        content = OpenAccountPage(app, settings);
        app.Agent.Invoke(app.Agent.Find(new Filter { Id = "NavigationViewBackButton", Under = content })!);
        Assert.True(App.Eventually(() => !OnAccountPage(app, content), TimeSpan.FromSeconds(10)), "Back goes back to the account list");
    });

    [OfflineFact]
    public void EscapeClosesAnOpenListBeforeItStepsOut() => Case(nameof(EscapeClosesAnOpenListBeforeItStepsOut), (app, settings) =>
    {
        var content = OpenAccountPage(app, settings);
        var list = app.Agent.FindAll(new Filter { Type = "ComboBox", Under = content }).FirstOrDefault()
            ?? throw new InvalidOperationException("the account's page has no list to open");
        app.OpenList(list);
        Input.BringToFront(app.SettingsWindow()!.Hwnd);
        Input.Press(Input.Escape);
        Assert.True(App.Eventually(() => app.Agent.Read(list).Expanded != true, TimeSpan.FromSeconds(5)), "Escape closes the open list");
        Assert.True(OnAccountPage(app, content), "and the page it closed on is still the one shown");
    });
}
