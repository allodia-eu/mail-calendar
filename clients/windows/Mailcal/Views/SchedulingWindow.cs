// The scheduling assistant in a window of its own (docs/scheduling-assistant.md, rule 14): the event
// editor is a dialog, which cannot hold a timeline, so the assistant opens beside it, as a message
// opens in a reading window (docs/reading-window.md). It edits the editor's own state, which the
// editor shows when this window closes.

using System;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Windows.Graphics;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

/// <summary>The scheduling assistant's window.</summary>
internal sealed class SchedulingWindow : ReusableWindow
{
    private const int DefaultWidth = 1180;
    private const int DefaultHeight = 860;

    private SchedulingView? _view;
    private Action? _closed;

    /// <summary>Shows the assistant over <paramref name="state"/>; <paramref name="closed"/> runs
    /// once the window is closed.</summary>
    internal void Open(MailboxModel model, EventEditorState state, SchedulingSession session, Action closed)
    {
        _closed = closed;
        var view = new SchedulingView(model, state, session);
        _view = view;
        Fill(view, L10n.SchedulingTitle(), new SizeInt32(DefaultWidth, DefaultHeight));
        AppearanceApplied(App.Shell?.Painted.Current ?? model.CurrentAppearance);
    }

    /// <summary>Repaints this window when the app's appearance changes under it.</summary>
    internal void AppearanceApplied(Appearance appearance)
    {
        if (Content is FrameworkElement root)
        {
            root.RequestedTheme = MainWindow.Theme(appearance);
        }
    }

    protected override void OnParked()
    {
        App.Shell?.ForgetSchedulingWindow(this);
        _view?.Teardown();
        _view = null;
        var closed = _closed;
        _closed = null;
        closed?.Invoke();
    }
}
