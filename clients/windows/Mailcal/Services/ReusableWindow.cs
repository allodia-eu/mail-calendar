// A window that is hidden and kept when it is closed, and shown again for the next thing of its kind.
//
// Why: a window whose content is extended into its title bar leaves about fifty GDI objects behind
// when it is destroyed, and a process may hold 10,000 (docs/client-traps.md;
// https://github.com/microsoft/WindowsAppSDK/issues/7018). Settings, reading and composer
// windows open and close all session, so none of them is destroyed before the app exits: what the
// person closes is hidden, its view is torn down as before, and the window waits for the next open.
// The cost is bounded by how many windows were ever open at once.
//
// What a window is about lives in its view and is built fresh for every open; what belongs to the
// window (its caption, icon, owner, backdrop, the handlers on its own AppWindow) is set once.

using System;
using System.Threading.Tasks;
using Allodia.Mailcal.Dialogs;
using Allodia.Mailcal.Views;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Windows.Graphics;

namespace Allodia.Mailcal.Services;

/// <summary>A window put away rather than destroyed when it is closed.</summary>
internal abstract class ReusableWindow : Window
{
    // Set only by End: the one close that destroys the window.
    private bool _ending;

    // Between a close being asked for and the window put away, while LeaveAsync runs.
    private bool _leaving;

    /// <summary>Whether the window is put away, waiting for its next open. A new window is too
    /// until it is filled.</summary>
    internal bool IsParked { get; private set; } = true;

    /// <summary>
    /// Shows <paramref name="content"/> in this window under <paramref name="title"/>. The first
    /// time dresses the window (WindowChrome.Dress); later times swap the view in the dressed
    /// window and, unless <paramref name="keepPlace"/>, give it its opening size again.
    /// </summary>
    protected void Fill(UIElement content, string title, SizeInt32 logical, bool keepPlace = false)
    {
        if (Content is WindowShell shell)
        {
            shell.Init(title, content);
            Title = title;
            if (!keepPlace)
            {
                AppWindow.Resize(WindowChrome.ToDpi(this, logical));
            }
        }
        else
        {
            WindowChrome.Dress(this, content, title, logical, OnClosedForGood, OnClosing);
        }
        IsParked = false;
    }

    /// <summary>What the window's own close holds itself for before it is put away: a composer
    /// reading its document, say. Not run for <see cref="Park"/> called directly.</summary>
    protected virtual Task LeaveAsync() => Task.CompletedTask;

    /// <summary>Whether the person's close goes ahead: <c>false</c> keeps the window open, as an
    /// editor does when the person backs out of losing a change.</summary>
    protected virtual Task<bool> MayLeaveAsync() => Task.FromResult(true);

    /// <summary>Tears down what this open of the window showed: forgetting the window, releasing
    /// the view. Runs once per open, whether the window is put away or destroyed.</summary>
    protected abstract void OnParked();

    /// <summary>
    /// Puts the window away: hidden, its view torn down and taken out of it. What a Close() was
    /// before windows were kept: Send, Discard, Archive and the like call this.
    /// </summary>
    internal void Park()
    {
        if (IsParked)
        {
            return;
        }
        IsParked = true;
        DialogHelper.HideAll(Content?.XamlRoot);
        WindowChrome.Withdraw(this);
        OnParked();
        (Content as WindowShell)?.Empty();
    }

    /// <summary>Destroys the window, for the app's exit.</summary>
    internal void End()
    {
        _ending = true;
        Close();
    }

    // The person's close (the caption's button, Alt+F4, WM_CLOSE). A Close() call raises none.
    private async void OnClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (_ending)
        {
            return;
        }
        args.Cancel = true;
        if (IsParked || _leaving)
        {
            return;
        }
        _leaving = true;
        var leaves = true;
        try
        {
            leaves = await MayLeaveAsync();
            if (leaves)
            {
                await LeaveAsync();
            }
        }
        finally
        {
            _leaving = false;
            if (leaves)
            {
                Park();
            }
        }
    }

    private void OnClosedForGood()
    {
        if (!IsParked)
        {
            IsParked = true;
            OnParked();
        }
    }
}
