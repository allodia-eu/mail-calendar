// The scheduling assistant (docs/scheduling-assistant.md): a window of its own, opened from the
// event editor, following the editor's state.
//
// The showcase, because its server answers busy times from a fixed seed: Design sync is organised
// by the showcase account and invites Sofia Ruiz, who is busy in the week of now; Daniel Owusu does
// not share his calendar; and the rooms are listed in full. The timeline is one drawn canvas, so
// its rows, blocks and chosen time are read through the nodes its automation peer publishes.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(ShowcaseCollection.Name)]
[Trait("Dataset", "showcase")]
public sealed class SchedulingAssistantTests(ShowcaseApp showcase)
{
    private const string Meeting = "Design sync";
    private const string Busy = "sofia.ruiz@northwind.example";
    private const string NotShared = "daniel.owusu@northwind.example";
    private const string Room = "room.amstel@northwind.example";
    private const string RoomName = "Amstel room";

    private void Case(string name, Action<App, CalendarFlow> body) =>
        showcase.Case(name, app => body(app, new CalendarFlow(app)), app =>
        {
            app.CloseExtraWindows();
            app.CloseDialogs();
        });

    // Opens the assistant from the editor and returns its window, once its timeline is drawn.
    private static AppWindow Open(App app, Element editor)
    {
        var button = app.Agent.Find(new Filter { Id = "EventSchedulingAssistant", Type = "Button", Under = editor })
            ?? throw new InvalidOperationException("the editor of a meeting its account organises offers no Scheduling assistant");
        app.Agent.Invoke(button);
        AppWindow? window = null;
        if (!App.Eventually(() => (window = app.Agent.Windows().FirstOrDefault(w => w.Kind == "SchedulingWindow")) is not null, TimeSpan.FromSeconds(10)))
        {
            throw new InvalidOperationException("Scheduling assistant opened no window");
        }
        _ = app.Agent.Wait(Filter.ById("SchedulingTimeline") with { Window = window!.Hwnd }, App.Patience)
            ?? throw new InvalidOperationException("the assistant's window drew no timeline");
        return window!;
    }

    private static Element Node(App app, AppWindow window, string id, string missing) =>
        app.Agent.Wait(Filter.ById(id) with { Window = window.Hwnd }, App.Patience)
        ?? throw new InvalidOperationException(missing);

    [OfflineFact]
    public void TheTimelineShowsBusyTimesAndWhyAPersonCannotBeChecked() => Case(nameof(TheTimelineShowsBusyTimesAndWhyAPersonCannotBeChecked), (app, flow) =>
    {
        var window = Open(app, flow.OpenEditor(Meeting));
        var block = Node(app, window, $"SchedulingBlock:{Busy}:0",
            $"{Busy} is busy this week in the showcase, and the timeline names none of it");
        Assert.Contains(Catalog.English("scheduling_block_busy"), block.Name, StringComparison.Ordinal);

        // Typed into the assistant's own field, so the row is added while the window is open: the
        // redraw that follows keeps the field and its note in place.
        var add = Node(app, window, "SchedulingAdd:Required", "the Required group offers no field to invite by address");
        app.Agent.SetText(add, NotShared + ",");
        var unknown = Node(app, window, $"SchedulingUnknown:{NotShared}",
            $"{NotShared}, whose calendar is not shared, has no row saying why");
        Assert.Equal(Catalog.English("scheduling_unknown_not_permitted"), unknown.Name);
        Assert.NotEqual(Catalog.English("scheduling_everyone_free"),
            Node(app, window, "SchedulingSummary", "the assistant shows no summary line").Name);
    });

    // Rule 14: the window opens with no field holding the keyboard, and Tab goes to the first one.
    [OfflineFact]
    public void TheAssistantOpensWithNoFieldFocusedAndTabReachesTheStartDate() => Case(nameof(TheAssistantOpensWithNoFieldFocusedAndTabReachesTheStartDate), (app, flow) =>
    {
        var window = Open(app, flow.OpenEditor(Meeting));
        string[] fields = ["EventStartDate", "EventStartTime", "EventEndDate", "EventEndTime", "EventAllDay"];
        Assert.False(App.Eventually(() => app.Agent.Focused() is { } held && held.Window == window.Hwnd && (fields.Contains(held.Id) || held.Id.StartsWith("SchedulingAdd:", StringComparison.Ordinal)), TimeSpan.FromSeconds(2)),
            $"the assistant opened with '{app.Agent.Focused()?.Id}' holding the keyboard");

        Input.BringToFront(window.Hwnd);
        Input.Press(Input.Tab);
        Assert.True(App.Eventually(() => app.Agent.Focused() is { Id: "EventStartDate" } held && held.Window == window.Hwnd, TimeSpan.FromSeconds(5)),
            $"Tab from the opened assistant went to '{app.Agent.Focused()?.Id}', not the start date");
    });

    [OfflineFact]
    public void ARoomTypedByAddressIsInvitedUnderItsListedName() => Case(nameof(ARoomTypedByAddressIsInvitedUnderItsListedName), (app, flow) =>
    {
        var window = Open(app, flow.OpenEditor(Meeting));
        var add = Node(app, window, "SchedulingAdd:Rooms", "the Rooms group offers no field to add a room");
        app.Agent.SetText(add, Room + ",");
        var row = Node(app, window, $"SchedulingPerson:{Room}", $"{Room} was typed into Rooms and has no row");
        Assert.Contains(RoomName, row.Name, StringComparison.Ordinal);
        Assert.True(app.Agent.Find(Filter.ById("SchedulingRoomsNote") with { Window = window.Hwnd, OnScreen = true }) is null,
            "the showcase lists every room, and the Rooms group still says the listing is incomplete");
    });

    [OfflineFact]
    public void ASuggestionMovesTheMeetingInTheEditor() => Case(nameof(ASuggestionMovesTheMeetingInTheEditor), (app, flow) =>
    {
        var editor = flow.OpenEditor(Meeting);
        var window = Open(app, editor);
        var suggestion = Node(app, window, "SchedulingSuggestion:0",
            "the showcase leaves free times for Design sync's people, and the assistant suggests none");
        // "Thursday 10 December, 08:00–09:00, 1 person not checked": the day and the time come first.
        var parts = suggestion.Name.Split(", ");
        var when = $"{parts[0]}, {parts[1]}";
        app.Agent.Invoke(suggestion);
        var meeting = Catalog.English("scheduling_block_this_meeting");
        Assert.True(App.Eventually(() => app.Agent.Find(Filter.ById("SchedulingChosen") with { Window = window.Hwnd })?.Name == $"{meeting}, {when}", TimeSpan.FromSeconds(5)),
            $"choosing '{when}' left the chosen time at '{app.Agent.Find(Filter.ById("SchedulingChosen") with { Window = window.Hwnd })?.Name}'");

        // The assistant edits the editor's own draft: opened again, it starts where it was left.
        app.CloseWindow(window);
        var again = Open(app, editor);
        Assert.Equal($"{meeting}, {when}", Node(app, again, "SchedulingChosen", "the reopened assistant has no chosen time").Name);
    });
}
