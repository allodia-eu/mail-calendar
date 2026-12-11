// The shell's half of the event editor windows (docs/event-editor.md §2): opened from the flyout's
// More options and from Edit, kept for the next open when they close (Services/ReusableWindow.cs),
// and swept with the other windows when the mailbox closes.

using System.Collections.Generic;
using Allodia.Mailcal.Services;
using Allodia.Mailcal.Views;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal;

public sealed partial class MainWindow
{
    private readonly List<EventEditorWindow> _eventEditorWindows = new();
    private readonly Stack<EventEditorWindow> _spareEventEditorWindows = new();

    /// <summary>Opens <paramref name="draft"/> in an editor window of its own;
    /// <paramref name="save"/> dispatches what it saves.</summary>
    internal void OpenEventEditorWindow(EventDraft draft, System.Action<EventDraft> save) =>
        ShowWindow(() =>
        {
            var window = _spareEventEditorWindows.TryPop(out var spare) ? spare : new EventEditorWindow();
            window.Open(Model, draft, save);
            _eventEditorWindows.Add(window);
            Log.Info("event editor window: opened");
            return window;
        });

    /// <summary>An event editor window has closed, and is kept for the next open.</summary>
    internal void ForgetEventEditorWindow(EventEditorWindow window)
    {
        if (_eventEditorWindows.Remove(window))
        {
            _spareEventEditorWindows.Push(window);
        }
        ForgetPresented(window);
    }
}
