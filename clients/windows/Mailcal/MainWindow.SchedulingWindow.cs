// The shell's half of the scheduling assistant's window: one at a time, opened from the event
// editor, kept for the next open when it closes (Services/ReusableWindow.cs), and swept with the
// other windows when the mailbox closes.

using System;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Services;
using Allodia.Mailcal.Views;

namespace Allodia.Mailcal;

public sealed partial class MainWindow
{
    private SchedulingWindow? _schedulingWindow;
    private SchedulingWindow? _spareSchedulingWindow;

    /// <summary>Opens the assistant over an editor's <paramref name="state"/>, in place of one
    /// still open; <paramref name="closed"/> runs when it closes.</summary>
    internal void OpenSchedulingWindow(EventDraftEditor state, SchedulingSession session, Action closed)
    {
        _schedulingWindow?.Park();
        ShowWindow(() =>
        {
            var window = _spareSchedulingWindow ?? new SchedulingWindow();
            _spareSchedulingWindow = null;
            window.Open(Model, state, session, closed);
            _schedulingWindow = window;
            Log.Info("scheduling window: opened");
            return window;
        });
    }

    /// <summary>Closes the assistant, for an editor that closed under it.</summary>
    internal void CloseSchedulingWindow() => _schedulingWindow?.Park();

    /// <summary>The assistant's window has closed, and is kept for the next open.</summary>
    internal void ForgetSchedulingWindow(SchedulingWindow window)
    {
        if (_schedulingWindow == window)
        {
            _schedulingWindow = null;
            _spareSchedulingWindow = window;
        }
        ForgetPresented(window);
    }
}
