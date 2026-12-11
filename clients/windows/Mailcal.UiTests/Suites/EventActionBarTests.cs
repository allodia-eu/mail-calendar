using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

/// <summary>
/// The editor window's action bar and its time fields (docs/event-editor.md, section 2), against the
/// harness: the bar is the core's (Save disabled while the draft lists a problem, Delete on an edit
/// asking first), a time is typed as well as picked, and an edit offers no All day.
/// </summary>
[Collection(HarnessCollection.Name)]
[Trait("Dataset", "harness")]
public sealed class EventActionBarTests(HarnessApp harness)
{
    private static readonly string Title = $"Bar {DateTime.Now:yyyyMMdd-HHmmss}";

    private void Case(string name, Action<App, CalendarFlow> body) =>
        harness.Case(name, app => body(app, new CalendarFlow(app)), app => app.CloseDialogs());

    private static Element Field(App app, Element holder, string id) =>
        app.Agent.Wait(new Filter { Id = id, Under = holder }, TimeSpan.FromSeconds(5))
        ?? throw new InvalidOperationException($"#{holder.Id} draws no #{id}");

    // Types into a time field as a person does: its window comes to the front, the field takes the
    // keyboard, its text is replaced, and Enter hands it in.
    private static void TypeTime(App app, Element field, string text)
    {
        Input.BringToFront(field.Window);
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(150));
        // On its text, left of the arrow, so the click puts the caret there and opens no list.
        Input.Click(field with { Width = field.Width / 2 });
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(200));
        Input.Chord(0x41, Input.Control);
        Input.Type(text);
        Input.Press(Input.Enter);
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(250));
    }

    [HarnessFact]
    public void ATypedTimeIsReadByTheCoreAndOneItCannotReadIsPutBack() => Case(nameof(ATypedTimeIsReadByTheCoreAndOneItCannotReadIsPutBack), (app, flow) =>
    {
        var editor = flow.OpenNewEvent();
        Assert.False(app.Agent.Read(Field(app, editor, "EventSave")).Element.Enabled,
            "Save is enabled on a draft with no title, which the core lists as a problem");
        var start = Field(app, editor, "EventStartTime");
        TypeTime(app, start, "1115");
        Assert.True(App.Eventually(() => app.Agent.Read(start).Value?.StartsWith("11:15", StringComparison.Ordinal) == true, TimeSpan.FromSeconds(5)),
            $"'1115' typed into the start reads '{app.Agent.Read(start).Value}', not 11:15");
        TypeTime(app, start, "soon");
        app.Agent.Focus(Field(app, editor, "EventLocationBox"));
        Assert.True(App.Eventually(() => app.Agent.Read(start).Value?.StartsWith("11:15", StringComparison.Ordinal) == true, TimeSpan.FromSeconds(5)),
            $"a text naming no time was not put back when the field was left: '{app.Agent.Read(start).Value}'");
        app.Agent.SetText(Field(app, editor, "EventTitleBox"), Title);
        Assert.True(App.Eventually(() => app.Agent.Read(Field(app, editor, "EventSave")).Element.Enabled, TimeSpan.FromSeconds(5)),
            "Save stayed disabled once the draft had a title");
        Assert.True(app.Agent.Find(new Filter { Id = "EventWindowDelete", Under = editor }) is null,
            "a new event's bar carries Delete, which belongs to an edit");
        flow.Save(editor);
    });

    [HarnessFact]
    public void AnEditOffersNoAllDayAndItsBarDeletesTheEventAfterAsking() => Case(nameof(AnEditOffersNoAllDayAndItsBarDeletesTheEventAfterAsking), (app, flow) =>
    {
        var editor = flow.OpenEditor(Title);
        Assert.True(app.Agent.Find(new Filter { Id = "EventAllDay", Under = editor }) is not { Rendered: true },
            "an edit offers All day, which the core offers on a new event only");
        flow.Press(editor, "EventWindowDelete");
        var confirm = app.Agent.Wait(Filter.ById("EventWindowDeleteConfirm") with { Window = editor.Window }, App.Patience)
            ?? throw new InvalidOperationException("Delete asked nothing before deleting");
        app.Agent.Invoke(app.Agent.Wait(new Filter { Id = "PrimaryButton", Type = "Button", Under = confirm, Window = editor.Window }, TimeSpan.FromSeconds(5))
            ?? throw new InvalidOperationException("the delete question offers no Delete"));
        Assert.True(App.Eventually(() => flow.Editors().Count == 0, TimeSpan.FromSeconds(10)), "Delete left the editor window open");
        flow.ShowAgenda();
        Assert.True(app.Agent.WaitGone(Filter.Named(Title, "Text"), App.Patience), "the confirmed delete left the event on the calendar");
    });
}
