// Settings in a window of its own: owned by the shell, so it stays above it and minimises and
// restores with it, and modeless, so the mailbox stays usable beside it. Everything the window
// draws is SettingsView; what this file adds is what only a window has: where it opens and that it
// remembers where it was left, the owner link, the appearance, and ending the view's subscriptions
// once it has closed. The window itself is kept when it closes and shown again for the next open
// (Services/ReusableWindow.cs); the view is built fresh each time.

using System;
using System.Runtime.InteropServices;
using Allodia.Mailcal.Services;
using Allodia.Mailcal.ViewModels;
using Microsoft.UI.Composition.SystemBackdrops;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Settings;

/// <summary>The one Settings window of the running app.</summary>
internal sealed class SettingsWindow : ReusableWindow
{
    // Logical sizes, scaled by the monitor's DPI where they are applied. The first open is wide
    // enough for the pane to stand expanded beside a page, within the share of the display below.
    private static readonly SizeInt32 DefaultLogicalSize = new(1200, 860);
    private const double MaxShareOfDisplay = 0.9;
    private const int MinLogicalWidth = 640;
    private const int MinLogicalHeight = 500;

    // The stored placement's name (Services/WindowStateStore.cs).
    private const string PlacementName = "settings-window";

    private readonly MainWindow _owner;

    // This open's view, or null while the window is put away.
    private SettingsView? _view;

    // The latest restored bounds and maximised flag, kept as the window moves so the close can
    // store whatever it last was.
    private RectInt32 _restoredBounds;
    private bool _maximized;

    /// <summary>Builds the window, empty until <see cref="Open"/>.</summary>
    internal SettingsWindow(MainWindow owner)
    {
        _owner = owner;
        // Not in the showcase: Mica tints itself from the wallpaper, so a store screenshot keeps the
        // shell's plain surface, which is Mica's own fallback.
        if (!ShowcaseMode.IsOn)
        {
            SystemBackdrop = new MicaBackdrop { Kind = MicaKind.Base };
        }
        OwnedBy(owner);
        LimitSize();
        AppWindow.Changed += OnAppWindowChanged;
    }

    /// <summary>Fills the window with a new view on <paramref name="category"/>, and within
    /// Accounts on <paramref name="account"/>'s page with <paramref name="notice"/> said over it,
    /// where it was last left.</summary>
    internal void Open(MailboxModel model, string category, string? account, (string Title, string Message)? notice)
    {
        var view = new SettingsView(model, category, account, notice) { RequestClose = Park };
        _view = view;
        var first = Content is null;
        Fill(view, L10n.SettingsTitle(), DefaultLogicalSize, keepPlace: true);
        if (first && Content is Views.WindowShell shell)
        {
            if (!ShowcaseMode.IsOn)
            {
                shell.ShowBackdrop();
            }
            SettingsView.WatchStepOut(shell, () => _view);
        }
        AppearanceApplied(App.Shell?.Painted.Current ?? model.CurrentAppearance);
        RestorePlacement();
        // Coming back to either window is what tells the subscription card to look again. The
        // subscription is changed in places this app is not: a checkout finishes in a browser, and
        // a purchase, a cancellation or a failed renewal can happen on another device entirely, so
        // what the card last read can be out of date without anything here having happened. The
        // view decides whether the question applies; the windows only say when.
        Activated += OnActivated;
        _owner.Activated += OnActivated;
    }

    /// <summary>Shows this window in front, on <paramref name="category"/> and within Accounts on
    /// <paramref name="account"/>'s page with <paramref name="notice"/> said over it.</summary>
    internal void Show(string category, string? account, (string Title, string Message)? notice)
    {
        _view?.Navigate(category, account, notice);
        WindowChrome.BringToForeground(this);
    }

    /// <summary>Opens the window in front, with the focus inside it.</summary>
    internal void Present() => WindowChrome.Present(this);

    /// <summary>Repaints this window when the app's appearance changes under it.</summary>
    internal void AppearanceApplied(Appearance appearance)
    {
        if (Content is FrameworkElement root)
        {
            root.RequestedTheme = MainWindow.Theme(appearance);
        }
    }

    private void OnActivated(object sender, WindowActivatedEventArgs args) =>
        _view?.OnHostActivated(args.WindowActivationState);

    // The owner link is Win32's: the window is created without one, and the Windows App SDK offers
    // none to set afterwards.
    private void OwnedBy(Window owner) =>
        SetWindowLongPtr(
            WinRT.Interop.WindowNative.GetWindowHandle(this),
            GwlpHwndParent,
            WinRT.Interop.WindowNative.GetWindowHandle(owner));

    private void LimitSize()
    {
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            var scaled = WindowChrome.ToDpi(this, new SizeInt32(MinLogicalWidth, MinLogicalHeight));
            presenter.PreferredMinimumWidth = scaled.Width;
            presenter.PreferredMinimumHeight = scaled.Height;
        }
    }

    // Where the window was left, when a display still shows its title bar; otherwise centred over
    // the shell, which is also where it opens the first time. A screenshot run pins its own frame.
    private void RestorePlacement()
    {
        if (ShowcaseMode.IsOn)
        {
            _owner.ShowcaseSizeChild(this);
            Track();
            return;
        }
        if (WindowStateStore.Read(PlacementName) is { } saved)
        {
            var bounds = new RectInt32(saved.X, saved.Y, saved.Width, saved.Height);
            var titleBar = new PointInt32(bounds.X + (bounds.Width / 2), bounds.Y + 20);
            if (DisplayArea.GetFromPoint(titleBar, DisplayAreaFallback.None) is not null)
            {
                AppWindow.MoveAndResize(bounds);
            }
            else
            {
                AppWindow.Resize(new SizeInt32(saved.Width, saved.Height));
                CentreOverOwner();
            }
            if (saved.Maximized && AppWindow.Presenter is OverlappedPresenter presenter)
            {
                presenter.Maximize();
            }
        }
        else
        {
            FitDisplay();
            CentreOverOwner();
        }
        Track();
    }

    // The first open on a display too small for the default size takes most of it instead.
    private void FitDisplay()
    {
        var work = DisplayArea.GetFromWindowId(_owner.AppWindow.Id, DisplayAreaFallback.Primary).WorkArea;
        var size = AppWindow.Size;
        var fitted = new SizeInt32(
            Math.Min(size.Width, (int)(work.Width * MaxShareOfDisplay)),
            Math.Min(size.Height, (int)(work.Height * MaxShareOfDisplay)));
        if (fitted.Width != size.Width || fitted.Height != size.Height)
        {
            AppWindow.Resize(fitted);
        }
    }

    private void CentreOverOwner()
    {
        var around = _owner.AppWindow;
        var size = AppWindow.Size;
        var work = DisplayArea.GetFromWindowId(around.Id, DisplayAreaFallback.Primary).WorkArea;
        var x = around.Position.X + ((around.Size.Width - size.Width) / 2);
        var y = around.Position.Y + ((around.Size.Height - size.Height) / 2);
        AppWindow.Move(new PointInt32(
            Math.Clamp(x, work.X, Math.Max(work.X, work.X + work.Width - size.Width)),
            Math.Clamp(y, work.Y, Math.Max(work.Y, work.Y + work.Height - size.Height))));
    }

    private void Track()
    {
        _restoredBounds = new RectInt32(AppWindow.Position.X, AppWindow.Position.Y, AppWindow.Size.Width, AppWindow.Size.Height);
        _maximized = AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Maximized };
    }

    // Bounds are kept only while restored, so the stored rectangle is always the un-maximised one;
    // a minimised window's position is not a place.
    private void OnAppWindowChanged(AppWindow sender, AppWindowChangedEventArgs args)
    {
        if (sender.Presenter is not OverlappedPresenter presenter)
        {
            return;
        }
        switch (presenter.State)
        {
            case OverlappedPresenterState.Restored:
                _restoredBounds = new RectInt32(sender.Position.X, sender.Position.Y, sender.Size.Width, sender.Size.Height);
                _maximized = false;
                break;
            case OverlappedPresenterState.Maximized:
                _maximized = true;
                break;
        }
    }

    // Closed by the person while Settings → Automatic replies holds the message's editor: the close
    // waits for what was typed to reach the form, which a WebView2 whose window is gone can no
    // longer be asked.
    protected override async Task LeaveAsync()
    {
        if (_view is { HoldsReplyEditor: true } view)
        {
            // Bounded: an editor whose page stopped answering must not keep the window open.
            await Task.WhenAny(view.FlushReplyEditorAsync(), Task.Delay(TimeSpan.FromSeconds(3)));
        }
    }

    // The view ends its subscriptions to the model, the placement is stored, and the handlers this
    // open put on the windows come off, so a window put away calls into no view.
    protected override void OnParked()
    {
        Activated -= OnActivated;
        _owner.Activated -= OnActivated;
        if (!ShowcaseMode.IsOn)
        {
            WindowStateStore.Write(
                new WindowPlacement(_restoredBounds.X, _restoredBounds.Y, _restoredBounds.Width, _restoredBounds.Height, _maximized),
                PlacementName);
        }
        _owner.ForgetSettingsWindow(this);
        if (_view is { } view)
        {
            view.RaiseClosed();
            ReleaseProbe.Watch(view, "settings window");
        }
        _view = null;
    }

    private const int GwlpHwndParent = -8;

    [DllImport("user32.dll", EntryPoint = "SetWindowLongPtrW")]
    private static extern nint SetWindowLongPtr(nint hwnd, int index, nint value);
}
