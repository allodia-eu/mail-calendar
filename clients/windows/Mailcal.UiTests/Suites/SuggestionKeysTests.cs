// Recipient suggestions answer the keyboard (docs/contacts.md §4, "Suggestions answer the
// keyboard"): the list starts on the row the core names, Down and Up move that highlight while the
// caret stays in the field, Return adds the highlighted row, Escape closes the list and keeps the
// text, and Tab finishes the typed text whatever is highlighted. Mailcal.Tests holds the stepping
// (SuggestionHighlightTests); whether the field forwards the keys, draws the highlight and adds the
// row is only visible here.
//
// The showcase, because its people answer a token deterministically: `sofi` offers Sofia Ruiz then
// Sofie Vermeulen, `a` offers Ahmed El Amrani then Amara Mensah (neither invited to Design sync), and
// `room` the three listed rooms. A whole address that only begins a known one,
// `tom.devries@northwind.ex`, is offered Tom de Vries with nothing highlighted. The keys are real,
// since the rule is about keys. Nothing is sent or saved: the composer is discarded and the editor
// cancelled.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(ShowcaseCollection.Name)]
[Trait("Dataset", "showcase")]
public sealed class SuggestionKeysTests(ShowcaseApp showcase)
{
    private const string TwoPeople = "sofi";
    private const string NewAddress = "tom.devries@northwind.ex";
    private const string Uninvited = "a";
    private const string Meeting = "Design sync";
    private const string Rooms = "room";

    private void ComposerCase(string name, Action<App, Element> body) =>
        showcase.Case(name, app =>
        {
            new DraftsFlow(app).OpenNewComposer();
            body(app, app.Agent.Find(Filter.ById("ToField") with { OnScreen = true }) ?? throw new InvalidOperationException("no ToField on screen"));
        }, app =>
        {
            Input.Press(Input.Escape);
            app.CloseComposer();
        });

    private void EditorCase(string name, Action<App, CalendarFlow> body) =>
        showcase.Case(name, app => body(app, new CalendarFlow(app)), app =>
        {
            app.CloseExtraWindows();
            app.CloseDialogs();
        });

    // Types `token` into `field` and returns the list's rows once at least `atLeast` are drawn.
    private static List<Element> Offer(App app, Element field, string token, int atLeast, long? window = null)
    {
        app.TypeInto(field, token);
        Element? list = null;
        List<Element> rows = [];
        var filter = Filter.ById("RecipientSuggestions") with { OnScreen = true, Window = window };
        var offered = App.Eventually(() =>
        {
            list = app.Agent.Find(filter);
            rows = list is null ? [] : [.. app.Agent.FindAll(new Filter { Type = "ListItem", Under = list })];
            return rows.Count >= atLeast;
        }, TimeSpan.FromSeconds(10));
        Assert.True(offered, $"typing '{token}' offered {rows.Count} suggestion(s), fewer than the {atLeast} this case needs");
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(300), floor: TimeSpan.FromMilliseconds(300));
        return rows;
    }

    private static string Highlighted(App app, List<Element> rows)
    {
        var on = rows.Select((row, index) => (index, app.Agent.Read(row).Selected == true)).Where(r => r.Item2).Select(r => r.index.ToString()).ToList();
        return on.Count == 0 ? "none" : string.Join(",", on);
    }

    private static void Key(App app, ushort key, long hwnd)
    {
        Input.BringToFront(hwnd);
        Input.Press(key);
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(300), floor: TimeSpan.FromMilliseconds(300));
    }

    // A row reads "Name, address"; the address is what the field adds.
    private static string Address(Element row) => row.Name[(row.Name.LastIndexOf(", ", StringComparison.Ordinal) + 2)..];

    private static bool ListGone(App app, long? window = null) =>
        app.Agent.WaitGone(Filter.ById("RecipientSuggestions") with { OnScreen = true, Window = window }, TimeSpan.FromSeconds(5));

    // A pill's remove button is named "<address>, Remove recipient".
    private static bool HasPill(App app, string address) =>
        App.Eventually(() => app.Agent.FindAll(new Filter { Type = "Button", TextLike = address })
            .Any(b => b.Name.StartsWith(address + ", ", StringComparison.Ordinal)), TimeSpan.FromSeconds(5));

    // Down and Up move one highlight; the caret stays in the field throughout.
    private static void StepsAndReturns(App app, Element field, List<Element> rows, long hwnd)
    {
        Assert.Equal("0", Highlighted(app, rows));
        Key(app, Input.Down, hwnd);
        Assert.True(Highlighted(app, rows) == "1", $"Down left the highlight on {Highlighted(app, rows)}, not the second row");
        Assert.True(app.Agent.Read(field).Focused, "Down took the keyboard out of the field");
        Key(app, Input.Up, hwnd);
        Assert.True(Highlighted(app, rows) == "0", $"Up left the highlight on {Highlighted(app, rows)}, not the first row");
        Key(app, Input.Up, hwnd);
        Assert.True(Highlighted(app, rows) == "none", $"Up from the first row left {Highlighted(app, rows)} highlighted, not the token as typed");
        Key(app, Input.Down, hwnd);
        Assert.Equal("0", Highlighted(app, rows));
    }

    [OfflineFact]
    public void TheComposerListStartsOnTheFirstRowAndReturnAddsTheHighlightedOne() => ComposerCase(nameof(TheComposerListStartsOnTheFirstRowAndReturnAddsTheHighlightedOne), (app, to) =>
    {
        var rows = Offer(app, to, TwoPeople, 2);
        StepsAndReturns(app, to, rows, app.Mailbox.Hwnd);
        Key(app, Input.Down, app.Mailbox.Hwnd);
        var second = Address(rows[1]);
        Key(app, Input.Enter, app.Mailbox.Hwnd);
        Assert.True(HasPill(app, second), $"Return over the highlighted {second} did not add it to To");
        Assert.False(HasPill(app, TwoPeople), $"Return added the typed '{TwoPeople}' as well as or instead of the highlighted row");
        Assert.True(App.Eventually(() => app.Agent.Read(to).Value is null or "", TimeSpan.FromSeconds(3)), "the typed token stayed in the field after its row was added");
        Assert.True(app.Agent.Read(to).Focused, "adding a suggestion took the caret out of To");
        Assert.True(ListGone(app), "the list stayed open after its row was added");
    });

    [OfflineFact]
    public void EscapeClosesTheListAndKeepsTheText() => ComposerCase(nameof(EscapeClosesTheListAndKeepsTheText), (app, to) =>
    {
        Offer(app, to, TwoPeople, 2);
        Key(app, Input.Escape, app.Mailbox.Hwnd);
        Assert.True(ListGone(app), "Escape left the suggestion list open");
        Assert.Equal(TwoPeople, app.Agent.Read(to).Value);
        Key(app, Input.Enter, app.Mailbox.Hwnd);
        Assert.True(HasPill(app, TwoPeople), $"Return after Escape did not finish the typed '{TwoPeople}'");
    });

    [OfflineFact]
    public void TabFinishesTheTypedTextWhateverIsHighlighted() => ComposerCase(nameof(TabFinishesTheTypedTextWhateverIsHighlighted), (app, to) =>
    {
        var rows = Offer(app, to, TwoPeople, 2);
        Assert.Equal("0", Highlighted(app, rows));
        Key(app, Input.Tab, app.Mailbox.Hwnd);
        Assert.True(HasPill(app, TwoPeople), $"Tab did not finish the typed '{TwoPeople}'");
        Assert.False(HasPill(app, Address(rows[0])), "Tab added the highlighted row: only Return and a click pick a suggestion");
    });

    [OfflineFact]
    public void AWholeNewAddressStartsWithNothingHighlightedAndReturnAddsItAsTyped() => ComposerCase(nameof(AWholeNewAddressStartsWithNothingHighlightedAndReturnAddsItAsTyped), (app, to) =>
    {
        var rows = Offer(app, to, NewAddress, 1);
        Assert.True(Highlighted(app, rows) == "none",
            $"'{NewAddress}' is a whole address no row holds, and row {Highlighted(app, rows)} starts highlighted: Return would swap it for a known one");
        Key(app, Input.Enter, app.Mailbox.Hwnd);
        Assert.True(HasPill(app, NewAddress), $"Return did not add '{NewAddress}' as typed");
        Assert.False(HasPill(app, Address(rows[0])), $"Return swapped '{NewAddress}' for {Address(rows[0])}");
    });

    [OfflineFact]
    public void TheInviteeFieldAddsTheHighlightedRow() => EditorCase(nameof(TheInviteeFieldAddsTheHighlightedRow), (app, flow) =>
    {
        var editor = flow.OpenEditor(Meeting);
        var hwnd = flow.Editors().Single().Hwnd;
        var field = flow.Reveal(editor, "EventInviteeField", $"{Meeting}'s editor offers no invitee field");
        var rows = Offer(app, field, Uninvited, 2, hwnd);
        StepsAndReturns(app, field, rows, hwnd);
        var first = Address(rows[0]);
        Key(app, Input.Enter, hwnd);
        Assert.True(app.Agent.Wait(new Filter { Id = $"EventInviteeRemove:{first}", Under = editor }, TimeSpan.FromSeconds(5)) is not null,
            $"Return over the highlighted {first} did not put them on the invitee list");
        Assert.True(flow.InviteeFieldValue() == "", "the typed token stayed in the invitee field");
    });

    [OfflineFact]
    public void TheSchedulingAssistantAddsTheHighlightedPersonAndRoom() => EditorCase(nameof(TheSchedulingAssistantAddsTheHighlightedPersonAndRoom), (app, flow) =>
    {
        var window = OpenAssistant(app, flow.OpenEditor(Meeting));
        var people = Node(app, window, "SchedulingAdd:Required");
        var rows = Offer(app, people, Uninvited, 2, window.Hwnd);
        StepsAndReturns(app, people, rows, window.Hwnd);
        var person = Address(rows[0]);
        Key(app, Input.Enter, window.Hwnd);
        Assert.True(app.Agent.Wait(Filter.ById($"SchedulingPerson:{person}") with { Window = window.Hwnd }, App.Patience) is not null,
            $"Return over the highlighted {person} added no row to the assistant");

        var rooms = Node(app, window, "SchedulingAdd:Rooms");
        var roomRows = Offer(app, rooms, Rooms, 2, window.Hwnd);
        StepsAndReturns(app, rooms, roomRows, window.Hwnd);
        Key(app, Input.Down, window.Hwnd);
        var room = Address(roomRows[1]);
        Key(app, Input.Enter, window.Hwnd);
        Assert.True(app.Agent.Wait(Filter.ById($"SchedulingPerson:{room}") with { Window = window.Hwnd }, App.Patience) is not null,
            $"Return over the highlighted room {room} added no row to the assistant");
    });

    private static AppWindow OpenAssistant(App app, Element editor)
    {
        app.Agent.Invoke(app.Agent.Find(new Filter { Id = "EventSchedulingAssistant", Type = "Button", Under = editor })
            ?? throw new InvalidOperationException("the editor offers no Scheduling assistant"));
        AppWindow? window = null;
        if (!App.Eventually(() => (window = app.Agent.Windows().FirstOrDefault(w => w.Kind == "SchedulingWindow")) is not null, TimeSpan.FromSeconds(10)))
        {
            throw new InvalidOperationException("Scheduling assistant opened no window");
        }
        _ = Node(app, window!, "SchedulingTimeline");
        return window!;
    }

    private static Element Node(App app, AppWindow window, string id) =>
        app.Agent.Wait(Filter.ById(id) with { Window = window.Hwnd }, App.Patience)
        ?? throw new InvalidOperationException($"the assistant draws no #{id}");
}
