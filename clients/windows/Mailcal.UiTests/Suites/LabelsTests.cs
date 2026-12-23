// Labels on the harness (docs/labels.md): Settings → Labels makes, renames and deletes a label on
// alice's JMAP account, whose labels are keywords with names kept on this device; the Labels
// submenu of a row's menu and of the command bar puts one on and takes it off, marks one some of
// the selection carries as mixed, makes one and opens Settings → Labels; the reading pane's
// overflow keeps the picker; a label pressed in the reading header searches for its mail, and the
// field shows the core's query. What each answer is
// belongs to the core, pinned in mailcal-app; what is pinned here is that the Windows client draws
// the records, sends each press as its intent and shows what comes back.
//
// WHY THE HARNESS. A label put on a message is a mail write, which the showcase engine performs
// none of. Each case makes labels named by its marker and deletes them again, which takes their
// keyword off every message, so alice's mailbox is left as an earlier run found it.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(HarnessCollection.Name)]
[Trait("Dataset", "harness")]
public sealed class LabelsTests(HarnessApp harness)
{
    private const string Marker = "ui-label-";
    private const string Subject = "Harness baseline message";
    private static readonly TimeSpan Write = TimeSpan.FromSeconds(30);
    private static readonly string Inbox = Catalog.English("folder_inbox");

    /// <summary>A case starting on the Labels page with no label of an earlier run left, which
    /// deletes what it made, closes what it opened and empties the search field.</summary>
    private void Case(string name, Action<App, LabelsFlow, Element> body) =>
        harness.Case(name, app =>
        {
            var labels = new LabelsFlow(app);
            var page = labels.Page();
            labels.Forget(page, Marker);
            body(app, labels, page);
        }, app =>
        {
            var labels = new LabelsFlow(app);
            labels.CloseMenus();
            labels.ClosePicker();
            if (app.Agent.Find(Filter.ById("TextBox", "Edit") with { Window = app.Mailbox.Hwnd }) is { } box)
            {
                app.Agent.SetText(box, "");
            }
            app.CloseDialogs();
            labels.Forget(labels.Page(), Marker);
            app.CloseDialogs();
        });

    /// <summary>Makes a label on the page, closes Settings and opens the Inbox; the label's id.</summary>
    private static string Made(App app, LabelsFlow labels, Element page, string name)
    {
        var id = labels.Add(page, name);
        app.CloseDialogs();
        app.OpenFolder(Inbox);
        return id;
    }

    /// <summary>Puts the label <paramref name="id"/> on or off <paramref name="subject"/> through its
    /// row menu's Labels submenu, and waits until the row says so.</summary>
    private static void Toggle(App app, LabelsFlow labels, string subject, string id, string name, bool on)
    {
        labels.RowSubmenu(subject);
        var item = labels.MenuItem($"LabelsMenu_{id}");
        Assert.Equal<bool?>(!on, app.Agent.Read(item).Active);
        app.Agent.Toggle(item);
        Assert.True(App.Eventually(() => labels.RowSays(subject, name) == on, Write),
            $"the row {(on ? "says" : "no longer says")} it carries {name}");
    }

    [HarnessFact]
    public void LabelsSitsAfterWritingStyleAndBeforeRules() => harness.Case(nameof(LabelsSitsAfterWritingStyleAndBeforeRules), app =>
    {
        var categories = new SetupFlow(app).Categories();
        var at = categories.IndexOf("labels");
        Assert.True(at > 0 && categories[at + 1] == "rules" && categories[at - 1] is "writing_style" or "signatures",
            $"Labels follows Writing style (or Signatures where the assistant is not offered) and precedes Rules (docs/settings.md); the order is {string.Join(" | ", categories)}");
    }, app => app.CloseDialogs());

    [HarnessFact]
    public void ALabelIsMadeRenamedAndDeletedAfterAskingWithTheNameCheckedAsItIsTyped() => Case(nameof(ALabelIsMadeRenamedAndDeletedAfterAskingWithTheNameCheckedAsItIsTyped), (app, labels, page) =>
    {
        // A keyword account keeps its names and colours here, and the page says so.
        Assert.NotNull(labels.Find(page, "LabelsKeptOnDevice"));
        labels.Press(page, "LabelsNew");
        var dialog = labels.NameDialog(app.SettingsWindow()!.Hwnd);
        // The core's check, worded: held and said while refused, free once the name is one it takes.
        var padded = labels.Type(dialog, " " + Marker + "padded");
        Assert.False(padded.Ok, "a name with a space at its start is refused");
        Assert.Equal(Catalog.English("labels_name_padded"), padded.Line);
        var made = Marker + "made";
        labels.Name(dialog, made);
        var id = labels.Id(page, made);

        labels.Press(page, $"Label_{id}_Rename");
        var rename = labels.NameDialog(app.SettingsWindow()!.Hwnd);
        Assert.Equal(made, app.Agent.Read(app.Agent.Find(Filter.ById("LabelNameField", "Edit") with { Under = rename })!).Value);
        var renamed = Marker + "renamed";
        labels.Name(rename, renamed);
        Assert.True(App.Eventually(() => labels.Labels(page).Values.Contains(renamed), Write),
            $"the label is listed under its new name; the page lists {string.Join(" | ", labels.Labels(page).Values)}");

        labels.Press(page, $"Label_{labels.Id(page, renamed)}_Delete");
        var ask = $"Label_{labels.Id(page, renamed)}_DeleteAsk";
        Assert.Contains(Catalog.English("labels_delete_message"), app.QuestionMessage(ask).Name, StringComparison.Ordinal);
        app.Answer(ask, action: false);
        Assert.True(app.QuestionGone(ask), "Cancel puts the question away");
        Assert.Contains(renamed, labels.Labels(page).Values);
        labels.Delete(page, labels.Id(page, renamed));
    });

    [HarnessFact]
    public void TheRowMenusLabelsSubmenuPutsALabelOnAndTakesItOff() => Case(nameof(TheRowMenusLabelsSubmenuPutsALabelOnAndTakesItOff), (app, labels, page) =>
    {
        var name = Marker + "row";
        var id = Made(app, labels, page, name);
        labels.RowSubmenu(Subject);
        var item = labels.MenuItem($"LabelsMenu_{id}");
        Assert.Equal(name, item.Name);
        Assert.Equal(Catalog.English("labels_picker_new"), labels.MenuItem("LabelsMenuNew").Name);
        Assert.Equal(Catalog.English("labels_manage"), labels.MenuItem("LabelsMenuManage").Name);
        labels.CloseMenus();
        // Each pick reads the core's state again: the menu is built afresh as it opens.
        Toggle(app, labels, Subject, id, name, on: true);
        Toggle(app, labels, Subject, id, name, on: false);
    });

    [HarnessFact]
    public void TheCommandBarsOverflowOpensTheSameSubmenuOverTheSelection() => Case(nameof(TheCommandBarsOverflowOpensTheSameSubmenuOverTheSelection), (app, labels, page) =>
    {
        var name = Marker + "bar";
        var id = Made(app, labels, page, name);
        app.Agent.Invoke(app.RowTitled(Subject));
        labels.BarSubmenu();
        app.Agent.Toggle(labels.MenuItem($"LabelsMenu_{id}"));
        Assert.True(App.Eventually(() => labels.RowSays(Subject, name), Write), $"the selected row says it carries {name}");
    });

    [HarnessFact]
    public void ALabelSomeOfTheSelectionCarriesIsMixedAndAPickPutsItOnEvery() => Case(nameof(ALabelSomeOfTheSelectionCarriesIsMixedAndAPickPutsItOnEvery), (app, labels, page) =>
    {
        var name = Marker + "mixed";
        var id = Made(app, labels, page, name);
        Toggle(app, labels, Subject, id, name, on: true);
        // The message and the one above it: the label is on one of the two. It can be the last row, being
        // the first the seed files, and is never the first: the seed files others seconds later.
        app.Agent.Invoke(app.RowTitled(Subject));
        app.Agent.Focus(app.RowTitled(Subject));
        Input.BringToFront(app.Mailbox.Hwnd);
        Input.Chord(Input.Up, Input.Shift);
        Assert.True(App.Eventually(() => app.Rows().Count(row => app.Agent.Read(row).Selected == true) == 2, Write), "two rows are selected");
        labels.BarSubmenu();
        var mixed = app.Agent.Read(labels.MenuItem($"LabelsMenu_{id}"));
        Assert.Null(mixed.Active);
        Assert.Equal(Catalog.English("labels_mixed"), mixed.Help);
        app.Agent.Toggle(mixed.Element);
        Assert.True(App.Eventually(() => app.Rows().Where(row => app.Agent.Read(row).Selected == true).All(row => app.Agent.Read(row).Element.Name.Contains(", " + name, StringComparison.Ordinal)), Write),
            $"both selected rows say they carry {name}");
    });

    [HarnessFact]
    public void NewLabelInTheSubmenuMakesALabelAndPutsItOnTheMessage() => Case(nameof(NewLabelInTheSubmenuMakesALabelAndPutsItOnTheMessage), (app, labels, page) =>
    {
        app.CloseDialogs();
        app.OpenFolder(Inbox);
        labels.RowSubmenu(Subject);
        app.Agent.Invoke(labels.MenuItem("LabelsMenuNew"));
        var name = Marker + "new";
        labels.Name(labels.NameDialog(app.Mailbox.Hwnd), name);
        // A keyword account knows its label's id up front, so the message carries it at once.
        Assert.True(App.Eventually(() => labels.RowSays(Subject, name), Write), $"the row says it carries the new {name}");
    });

    [HarnessFact]
    public void ManageLabelsOpensSettingsOnLabels() => Case(nameof(ManageLabelsOpensSettingsOnLabels), (app, labels, page) =>
    {
        app.CloseDialogs();
        app.OpenFolder(Inbox);
        labels.RowSubmenu(Subject);
        app.Agent.Invoke(labels.MenuItem("LabelsMenuManage"));
        Assert.True(App.Eventually(() => app.SettingsWindow() is { } settings
            && app.Agent.Find(Filter.ById("LabelsNew") with { Window = settings.Hwnd, OnScreen = true }) is not null, Write),
            "Settings opens on Labels, with the account's labels listed");
    });

    [HarnessFact]
    public void TheReadingPanesOverflowKeepsThePicker() => Case(nameof(TheReadingPanesOverflowKeepsThePicker), (app, labels, page) =>
    {
        var name = Marker + "reading";
        var id = Made(app, labels, page, name);
        app.Agent.Invoke(app.RowTitled(Subject));
        app.Agent.Invoke(app.Agent.Wait(Filter.ById("ReadingOverflow") with { Window = app.Mailbox.Hwnd, OnScreen = true }, Write)
            ?? throw new InvalidOperationException("the reading pane draws no overflow"));
        var item = app.Agent.Wait(Filter.ById("ReadingLabelsItem") with { Window = app.Mailbox.Hwnd, OnScreen = true }, Write)
            ?? throw new InvalidOperationException("the reading pane's overflow offers no Labels…");
        Assert.Equal(Catalog.English("action_labels"), item.Name);
        app.Agent.Invoke(item);
        var box = labels.PickerBox(id);
        Assert.False(app.Agent.Read(box).Active, "the message does not carry the label yet");
        app.Agent.Toggle(box);
        Assert.True(App.Eventually(() => labels.RowSays(Subject, name), Write), $"the row says it carries {name}");
        // The box shows what the core says the message carries, never a flip of its own.
        Assert.True(App.Eventually(() => app.Agent.Read(labels.PickerBox(id)).Active == true, Write), "the picker reads the label as on");
    });

    [HarnessFact]
    public void ALabelInTheReadingHeaderSearchesForItsMailAndTheFieldShowsTheCoresQuery() => Case(nameof(ALabelInTheReadingHeaderSearchesForItsMailAndTheFieldShowsTheCoresQuery), (app, labels, page) =>
    {
        var name = Marker + "search";
        var id = Made(app, labels, page, name);
        Toggle(app, labels, Subject, id, name, on: true);
        app.Agent.Invoke(app.RowTitled(Subject));
        var chip = app.Agent.Wait(Filter.ById($"HeaderLabel_{id}", "Button") with { Window = app.Mailbox.Hwnd }, Write)
            ?? throw new InvalidOperationException($"the reading header draws no button for {name}");
        Assert.Equal(name, chip.Name);
        app.Agent.Invoke(chip);
        var box = Filter.ById("TextBox", "Edit") with { Window = app.Mailbox.Hwnd };
        // The core quotes the id where it holds a space; the client writes none of it.
        Assert.True(App.Eventually(() => app.Agent.Read(app.Agent.Find(box)!).Value is { } query && (query == $"label:{id}" || query == $"label:\"{id}\""), Write),
            $"the field shows the query the core runs; it reads '{app.Agent.Read(app.Agent.Find(box)!).Value}'");
        Assert.True(App.Eventually(() => app.Rows().Count == 1, Write),
            $"the search finds the one message carrying {name}; the list holds {string.Join(" | ", app.Rows().Select(row => row.Name))}");
    });
}
