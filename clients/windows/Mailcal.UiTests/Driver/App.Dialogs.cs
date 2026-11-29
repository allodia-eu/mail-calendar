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
        // A popup with no size draws nothing and catches no press, whatever it holds: a closed
        // suggestion list or tooltip can leave one behind.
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
