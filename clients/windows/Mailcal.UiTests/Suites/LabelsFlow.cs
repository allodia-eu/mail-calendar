// Labels driven as a person does (docs/labels.md): Settings → Labels, a label made, renamed and
// deleted through the page's name dialog and its question, the Labels submenu of a row's menu and
// of the command bar, and the picker the reading pane's overflow opens. A label is found by the name it was given; its id is read
// from the automation ids the page names its controls by.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

internal sealed class LabelsFlow(App app)
{
    private static readonly TimeSpan Write = TimeSpan.FromSeconds(30);

    private Agent Agent => app.Agent;

    /// <summary>Settings, on Labels, once the selected account's labels are listed: New label is drawn.</summary>
    internal Element Page()
    {
        var dialog = new SetupFlow(app).OpenCategory("labels");
        Assert.True(App.Eventually(() => Find(dialog, "LabelsNew") is { Enabled: true }, Write),
            $"the harness account's labels are listed with New label; the page reads {string.Join(" | ", Texts(dialog))}");
        return dialog;
    }

    internal Element? Find(Element under, string id) => Agent.Find(new Filter { Id = id, Under = under });

    private IEnumerable<string> Texts(Element dialog) =>
        Agent.FindAll(new Filter { Type = "Text", Under = dialog })
            .Where(e => e.Id.StartsWith("Label", StringComparison.Ordinal))
            .Select(e => $"#{e.Id} '{e.Name}'");

    /// <summary>Presses <paramref name="id"/> once it can be pressed.</summary>
    internal void Press(Element under, string id)
    {
        Assert.True(App.Eventually(() => Find(under, id) is { Enabled: true }, Write), $"#{id} can be pressed");
        Agent.Invoke(Find(under, id)!);
    }

    /// <summary>The labels listed, by id, each with its name.</summary>
    internal Dictionary<string, string> Labels(Element dialog) =>
        Agent.FindAll(new Filter { Type = "Text", Under = dialog })
            .Where(e => e.Id.StartsWith("Label_", StringComparison.Ordinal) && e.Id.EndsWith("_Name", StringComparison.Ordinal))
            .ToDictionary(e => e.Id["Label_".Length..^"_Name".Length], e => e.Name);

    /// <summary>The id of the label called <paramref name="name"/>, once it is listed.</summary>
    internal string Id(Element dialog, string name)
    {
        string? id = null;
        Assert.True(App.Eventually(() => (id = Labels(dialog).Where(label => label.Value == name).Select(label => label.Key).SingleOrDefault()) is not null, Write),
            $"a label called '{name}' is listed; the page lists {string.Join(" | ", Labels(dialog).Values)}");
        return id!;
    }

    /// <summary>The name dialog open over <paramref name="window"/>, by its field.</summary>
    internal Element NameDialog(long window) =>
        Agent.Wait(new Filter { Type = "Window", Window = window, Has = Filter.ById("LabelNameField", "Edit") }, Write)
            ?? throw new InvalidOperationException("no name dialog opened");

    /// <summary>Types <paramref name="name"/> into the open name dialog and says whether its button
    /// can be pressed, with the line beneath the field.</summary>
    internal (bool Ok, string Line) Type(Element dialog, string name)
    {
        Agent.SetText(Agent.Find(Filter.ById("LabelNameField", "Edit") with { Under = dialog })!, name);
        Agent.Settle(quiet: TimeSpan.FromMilliseconds(200));
        var button = Agent.Find(Filter.ById("PrimaryButton", "Button") with { Under = dialog })!;
        var line = Agent.Find(Filter.ById("LabelNameLine") with { Under = dialog })?.Name ?? string.Empty;
        return (Agent.Read(button).Element.Enabled, line);
    }

    /// <summary>Names the label in the open dialog and presses its button.</summary>
    internal void Name(Element dialog, string name)
    {
        Assert.True(App.Eventually(() => Type(dialog, name).Ok, Write), $"'{name}' is a name the dialog takes; it says '{Type(dialog, name).Line}'");
        Agent.Invoke(Agent.Find(Filter.ById("PrimaryButton", "Button") with { Under = dialog })!);
        Assert.True(Agent.WaitGone(Filter.ById("LabelNameField", "Edit"), Write), "the name dialog closes");
    }

    /// <summary>Makes a label called <paramref name="name"/> on the page and returns its id.</summary>
    internal string Add(Element page, string name)
    {
        Press(page, "LabelsNew");
        Name(NameDialog(app.SettingsWindow()!.Hwnd), name);
        return Id(page, name);
    }

    /// <summary>Deletes the label <paramref name="id"/>, answering the question Delete asks.</summary>
    internal void Delete(Element page, string id)
    {
        Press(page, $"Label_{id}_Delete");
        app.Answer($"Label_{id}_DeleteAsk", action: true);
        Assert.True(Agent.WaitGone(new Filter { Id = $"Label_{id}_Name", Under = page }, Write), "the deleted label's row goes");
    }

    /// <summary>Deletes every label whose name starts with <paramref name="marker"/>.</summary>
    internal void Forget(Element page, string marker)
    {
        for (var left = 0; left < 10; left++)
        {
            var label = Labels(page).FirstOrDefault(label => label.Value.StartsWith(marker, StringComparison.Ordinal));
            if (label.Key is null)
            {
                return;
            }
            Delete(page, label.Key);
        }
    }

    /// <summary>The picker's box for the label <paramref name="id"/>, once the picker is open.</summary>
    internal Element PickerBox(string id) =>
        Agent.Wait(Filter.ById($"LabelPicker_{id}", "CheckBox") with { Window = app.Mailbox.Hwnd }, Write)
            ?? throw new InvalidOperationException($"the picker lists no box for {id}");

    /// <summary>Opens <paramref name="subject"/>'s row menu and its Labels submenu.</summary>
    internal void RowSubmenu(string subject)
    {
        app.ShowMailbox();
        Input.Click(app.RowTitled(subject), right: true);
        var item = Agent.Wait(Filter.ById("RowMenuLabels", "MenuItem") with { Window = app.Mailbox.Hwnd }, Write)
            ?? throw new InvalidOperationException("the row's menu offers no Labels where the account offers labels");
        // A submenu's title carries no ellipsis (docs/labels.md rule 27).
        Assert.Equal(Catalog.English("action_labels_menu"), item.Name);
        Agent.Expand(item);
    }

    /// <summary>Opens the command bar's More and the Labels submenu in it, over the selection.</summary>
    internal void BarSubmenu()
    {
        app.ShowMailbox();
        Agent.Invoke(Agent.Wait(Filter.ById("MoreButton", "Button") with { Window = app.Mailbox.Hwnd }, Write)
            ?? throw new InvalidOperationException("the bar draws no More button"));
        var item = Agent.Wait(Filter.ById("CommandLabels") with { Window = app.Mailbox.Hwnd, OnScreen = true }, Write)
            ?? throw new InvalidOperationException("More holds no Labels while a message of an account offering labels is selected");
        Assert.Equal(Catalog.English("action_labels_menu"), item.Name);
        Agent.Invoke(item);
    }

    /// <summary>The open submenu's item <paramref name="id"/>: a label's (<c>LabelsMenu_</c> and its
    /// id), <c>LabelsMenuNew</c> or <c>LabelsMenuManage</c>.</summary>
    internal Element MenuItem(string id) =>
        Agent.Wait(Filter.ById(id, "MenuItem") with { Window = app.Mailbox.Hwnd, OnScreen = true }, Write)
            ?? throw new InvalidOperationException($"the Labels submenu holds no #{id}");

    /// <summary>Puts every open menu away.</summary>
    internal void CloseMenus()
    {
        for (var left = 0; left < 4 && Agent.Find(Filter.ById("LabelsMenuManage") with { Window = app.Mailbox.Hwnd, OnScreen = true }) is not null; left++)
        {
            Input.BringToFront(app.Mailbox.Hwnd);
            Input.Press(Input.Escape);
            Agent.Settle(quiet: TimeSpan.FromMilliseconds(200));
        }
        for (var left = 0; left < 3 && (Agent.Find(Filter.ById("RowMenuLabels") with { Window = app.Mailbox.Hwnd, OnScreen = true }) is not null
            || Agent.Find(Filter.ById("CommandLabels") with { Window = app.Mailbox.Hwnd, OnScreen = true }) is not null); left++)
        {
            Input.BringToFront(app.Mailbox.Hwnd);
            Input.Press(Input.Escape);
            Agent.Settle(quiet: TimeSpan.FromMilliseconds(200));
        }
    }

    /// <summary>Puts the picker away.</summary>
    internal void ClosePicker()
    {
        if (Agent.Find(Filter.ById("LabelPickerList") with { Window = app.Mailbox.Hwnd }) is null)
        {
            return;
        }
        Input.BringToFront(app.Mailbox.Hwnd);
        Input.Press(Input.Escape);
        Agent.WaitGone(Filter.ById("LabelPickerList") with { Window = app.Mailbox.Hwnd }, TimeSpan.FromSeconds(5));
    }

    /// <summary>Whether the row <paramref name="subject"/> says it carries <paramref name="name"/>.</summary>
    internal bool RowSays(string subject, string name) =>
        Agent.Read(app.RowTitled(subject)).Element.Name.Contains(", " + name, StringComparison.Ordinal);
}
