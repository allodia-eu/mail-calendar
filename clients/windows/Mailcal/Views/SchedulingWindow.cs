// The scheduling assistant in a window of its own (docs/scheduling-assistant.md, rule 14): the event
// editor window keeps its form, so the assistant opens beside it, as a message opens in a reading
// window (docs/reading-window.md). It edits the editor's own draft, which the editor shows as it
// changes.

using System;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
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
    internal void Open(MailboxModel model, EventDraftEditor state, SchedulingSession session, Action closed)
    {
        _closed = closed;
        var view = new SchedulingView(model, state, session);
        _view = view;
        Fill(Unfocused(view), L10n.SchedulingTitle(), new SizeInt32(DefaultWidth, DefaultHeight));
        // The scheduling screenshot is of this window, so it takes the frame the store documents.
        if (ShowcaseMode.OpensAssistant)
        {
            App.Shell?.ShowcaseSizeChild(this);
        }
        AppearanceApplied(App.Shell?.Painted.Current ?? model.CurrentAppearance);
    }

    // The assistant opens with no field holding the keyboard (rule 14): WinUI would give it to the
    // first one, the start date. The holder takes it instead, drawing no focus, and leaves the tab
    // order once it lets go, so Tab goes on to the start date and never comes back to it.
    private static ContentControl Unfocused(SchedulingView view)
    {
        var holder = new ContentControl
        {
            Content = view,
            IsTabStop = true,
            UseSystemFocusVisuals = false,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            VerticalContentAlignment = VerticalAlignment.Stretch,
        };
        AutomationProperties.SetAccessibilityView(holder, AccessibilityView.Raw);
        holder.Loaded += (_, _) => holder.Focus(FocusState.Programmatic);
        holder.LostFocus += (_, e) =>
        {
            if (ReferenceEquals(e.OriginalSource, holder))
            {
                holder.IsTabStop = false;
            }
        };
        return holder;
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
