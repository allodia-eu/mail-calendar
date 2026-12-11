// Dialogs over the mailbox: the one holding a given element, once it has opened, and closing them
// all until the last has finished closing.

namespace Allodia.Mailcal.UiTests.Driver;

internal sealed partial class App
{
    /// <summary>
    /// The open dialog holding <paramref name="holding"/>, once it has finished opening: a dialog is
    /// a popup over the shell (the shell keeps an empty popup of its own beside it), and it moves its
    /// focus, and its form with it, as it finishes opening.
    /// </summary>
    internal Element Dialog(Filter holding)
    {
        var dialog = Agent.Wait(new Filter { Type = "Window", Window = Mailbox.Hwnd, Has = holding }, TimeSpan.FromSeconds(15))
            ?? throw new InvalidOperationException("no dialog opened");
        Agent.Settle(quiet: TimeSpan.FromMilliseconds(300));
        return dialog;
    }

    /// <summary>The Settings window, or null while it is not open.</summary>
    internal AppWindow? SettingsWindow() => Agent.Windows().FirstOrDefault(w => w.Kind == "SettingsWindow");

    /// <summary>The Settings window's content, to look elements up under, or null while it is not
    /// open.</summary>
    internal Element? SettingsContent() =>
        SettingsWindow() is { } window ? Agent.Find(Filter.ById("SettingsView") with { Window = window.Hwnd }) : null;

    /// <summary>The Settings window's content, once the window has opened and finished settling: for
    /// a case whose own action opens it.</summary>
    internal Element WaitSettings()
    {
        Element? content = null;
        if (!Eventually(() => (content = SettingsContent()) is not null, TimeSpan.FromSeconds(15)))
        {
            throw new InvalidOperationException("the Settings window did not open");
        }
        Agent.Settle(quiet: TimeSpan.FromMilliseconds(300));
        return content!;
    }

    /// <summary>The question a Settings page opened over the Settings window, by the id its
    /// <c>ConfirmDialog</c> was given (its message is <c>{id}Message</c>), or null while none is
    /// open. A question is a dialog of the Settings window, not part of its page.</summary>
    internal Element? FindQuestion(string id) =>
        SettingsWindow() is { } window
            ? Agent.Find(new Filter { Type = "Window", Window = window.Hwnd, Has = Filter.ById(id + "Message") })
            : null;

    /// <summary>The question <paramref name="id"/>, once it has opened.</summary>
    internal Element Question(string id)
    {
        Element? question = null;
        if (!Eventually(() => (question = FindQuestion(id)) is not null, TimeSpan.FromSeconds(10)))
        {
            throw new InvalidOperationException($"no question #{id} opened over the Settings window");
        }
        Agent.Settle(quiet: TimeSpan.FromMilliseconds(300));
        return question!;
    }

    /// <summary>What the question <paramref name="id"/> says.</summary>
    internal Element QuestionMessage(string id) =>
        Agent.Wait(Filter.ById(id + "Message") with { Under = Question(id) }, TimeSpan.FromSeconds(5))
            ?? throw new InvalidOperationException($"the question #{id} says nothing");

    /// <summary>The question's action button, or its dismiss button (<paramref name="action"/>
    /// false).</summary>
    internal Element QuestionButton(string id, bool action) =>
        Agent.Wait(Filter.ById(action ? "PrimaryButton" : "CloseButton", "Button") with { Under = Question(id) }, TimeSpan.FromSeconds(5))
            ?? throw new InvalidOperationException($"the question #{id} has no {(action ? "action" : "dismiss")} button");

    /// <summary>Answers the question <paramref name="id"/>: its action, or its dismiss button.</summary>
    internal void Answer(string id, bool action) => Agent.Invoke(QuestionButton(id, action));

    /// <summary>Whether the question <paramref name="id"/> has closed, within a few seconds.</summary>
    internal bool QuestionGone(string id) => Eventually(() => FindQuestion(id) is null, TimeSpan.FromSeconds(5));

    /// <summary>Closes the Settings window, as its close button does, and waits until it is gone.</summary>
    internal void CloseSettings()
    {
        if (SettingsWindow() is not { } window)
        {
            return;
        }
        SendMessage((nint)window.Hwnd, WmClose, 0, 0);
        if (!Eventually(() => SettingsWindow() is null, TimeSpan.FromSeconds(10)))
        {
            throw new InvalidOperationException("the Settings window would not close");
        }
    }

    /// <summary>
    /// Closes every open dialog and the Settings window, the editor stacked over a detail included, and waits until the
    /// last of them has finished closing. A dialog's own popup goes at once, but the layer that dims
    /// the window behind it stays until the close is complete, and the app opens no other dialog
    /// before then: a press on the next event in that time opens nothing. And a dialog closed can
    /// raise another in its place, as backing out of a scope question reopens the editor it was
    /// asked about, so once it has closed one it looks again after a moment.
    /// </summary>
    internal void CloseDialogs()
    {
        CloseSettings();
        CloseEventEditors();
        CloseFlyouts();
        var close = Filter.ById("CloseButton", "Button");
        var closed = false;
        for (var i = 0; i < 6; i++)
        {
            var open = Dialogs(close);
            if (open.Count == 0)
            {
                if (!closed)
                {
                    break;
                }
                closed = false;
                Agent.Settle(quiet: TimeSpan.FromMilliseconds(300), floor: TimeSpan.FromMilliseconds(400));
                continue;
            }
            Agent.Invoke(open[0]);
            Eventually(() => Dialogs(close).Count < open.Count, TimeSpan.FromSeconds(5));
            closed = true;
        }
        WaitPopupsGone();
    }

    /// <summary>Closes every event editor window, answering Discard when it asks whether to lose a
    /// change, and waits until they are gone.</summary>
    internal void CloseEventEditors()
    {
        foreach (var window in Agent.Windows().Where(w => w.Kind == "EventEditorWindow").ToList())
        {
            // A close that lands while a question is still finishing its own close raises none
            // (one dialog at a time) and keeps the window, so a close that has had no effect is sent
            // again.
            var sent = DateTime.MinValue;
            Eventually(() =>
            {
                if (DateTime.UtcNow - sent > TimeSpan.FromSeconds(2)
                    && Agent.Windows().Any(w => w.Hwnd == window.Hwnd)
                    && Agent.Find(Filter.ById("EventDiscardConfirm")) is null)
                {
                    SendMessage((nint)window.Hwnd, WmClose, 0, 0);
                    sent = DateTime.UtcNow;
                }
                // A window gone is a window the agent refuses to look in.
                if (Agent.Windows().All(w => w.Hwnd != window.Hwnd))
                {
                    return true;
                }
                try
                {
                    if (Agent.Find(Filter.ById("EventDiscardConfirm") with { Window = window.Hwnd }) is { } question
                        && Agent.Find(new Filter { Id = "PrimaryButton", Type = "Button", Under = question }) is { } discard)
                    {
                        Agent.Invoke(discard);
                    }
                }
                catch (AgentRefusal)
                {
                    // Closed between the look and the query; the next look says so.
                }
                return Agent.Windows().All(w => w.Hwnd != window.Hwnd);
            }, TimeSpan.FromSeconds(10));
        }
        if (Agent.Windows().Any(w => w.Kind == "EventEditorWindow"))
        {
            throw new InvalidOperationException("an event editor window would not close");
        }
    }

    /// <summary>Closes the event peek and the New event flyout, as Escape does.</summary>
    internal void CloseFlyouts()
    {
        foreach (var id in new[] { "EventPeek", "EventFlyout" })
        {
            if (Agent.Find(Filter.ById(id)) is not { } open)
            {
                continue;
            }
            if (Agent.Find(new Filter { Type = "Button", Under = open }) is { } inside)
            {
                Agent.Focus(inside);
            }
            Input.Press(Input.Escape);
            if (!Agent.WaitGone(Filter.ById(id), TimeSpan.FromSeconds(5)))
            {
                throw new InvalidOperationException($"#{id} would not close on Escape");
            }
        }
    }

    /// <summary>Waits until no popup with a size is left in the window: the layer that dims it
    /// behind a dialog goes last, and a press before then opens nothing. A popup with no size draws
    /// nothing and catches no press, whatever it holds: a closed suggestion list or tooltip can
    /// leave one behind.</summary>
    internal void WaitPopupsGone()
    {
        IReadOnlyList<Element> popups = [];
        if (!Eventually(() => (popups = Agent.FindAll(new Filter { Type = "Window", Window = Mailbox.Hwnd })
                .Where(w => w.Class == "Popup" && w.Width > 0 && w.Height > 0).ToList()).Count == 0, TimeSpan.FromSeconds(5)))
        {
            var held = popups.Select(p => $"'{p.Name}' #{p.Id} {p.Width}x{p.Height} holding {Agent.FindAll(new Filter { Under = p }).Count}");
            throw new InvalidOperationException($"a dialog was still closing 5 s after it was closed: {string.Join(" | ", held)}");
        }
    }

    /// <summary>The dialogs' close buttons. A closable InfoBar's close button carries the same
    /// AutomationId, and pressing it is dismissing a notice, which no reset may do: a case about
    /// the notice would find it gone (docs/notices.md rule 9).</summary>
    private List<Element> Dialogs(Filter close)
    {
        var notices = Agent.FindAll(Filter.ById("NoticeBar"))
            .Concat(Agent.FindAll(Filter.ById("SettingsNotice")))
            .Concat(Agent.FindAll(Filter.ById("AccountNotice")))
            .SelectMany(bar => Agent.FindAll(close with { Under = bar }))
            .Select(Spot)
            .ToHashSet();
        return Agent.FindAll(close).Where(button => !notices.Contains(Spot(button))).ToList();
    }

    private static (long, double, double, double, double) Spot(Element e) => (e.Window, e.X, e.Y, e.Width, e.Height);
}
