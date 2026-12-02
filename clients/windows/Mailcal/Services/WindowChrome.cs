// The chrome every window of this app shares: the brand icon, the monitor scale a default size
// opens at, and the foreground grab that makes a window the user just asked for the one in front.
//
// One copy, because there are three windows now, not one: the shell, and the reading and composer
// windows a desktop opens beside it (docs/reading-window.md). Each of these has already been
// forgotten once by a window added later, and each is visible when it is: a window with no icon
// shows the system default in the title bar, the taskbar and Alt-Tab, next to siblings carrying the
// brand; a raw physical-pixel default opens as a sliver on a 200%-scale display; and a window this
// app raises from outside its own foreground, which is every OAuth redirect and every second
// launch, is ignored unless it asks past the OS's foreground lock.
//
// Dress() exists so a new window cannot half-do it: the icon and the caption are not lines to
// remember beside the title and the size, they come with them.

using System;
using System.IO;
using System.Runtime.InteropServices;
using Allodia.Mailcal.Views;
using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Input;
using Windows.Foundation;
using Windows.Graphics;

namespace Allodia.Mailcal.Services;

/// <summary>What every window this app opens has in common.</summary>
internal static class WindowChrome
{
    /// <summary>
    /// Gives <paramref name="window"/> its caption, its content, its title, its opening size and the
    /// brand icon, and runs <paramref name="closed"/> once it has closed.
    /// </summary>
    /// <remarks>
    /// The content is wrapped in a <see cref="WindowShell"/>, which is both the caption this window
    /// draws for itself and the one element the appearance is painted on: <c>RequestedTheme</c> is
    /// set on an element, never on the application, so a window needs a root of its own to carry it.
    /// <para>
    /// The close handlers are registered here so they are also removed here. A handler left on the
    /// window's own <c>Closed</c> or on its <c>AppWindow</c> keeps the closed window alive, with
    /// everything it held, for as long as the app runs (docs/client-traps.md).
    /// <paramref name="closing"/> is for a window that holds its close while it finishes something.
    /// </para>
    /// <para>
    /// A window kept for reuse is dressed once, at its first open; later opens swap the view in
    /// (ReusableWindow).
    /// </para>
    /// </remarks>
    internal static void Dress(
        Window window,
        UIElement content,
        string title,
        SizeInt32 logical,
        Action closed,
        TypedEventHandler<AppWindow, AppWindowClosingEventArgs>? closing = null)
    {
        TestAgent.Track(window);
        if (closing is not null)
        {
            window.AppWindow.Closing += closing;
        }
        void OnClosed(object sender, WindowEventArgs args)
        {
            Withdraw(window);
            try
            {
                closed();
            }
            finally
            {
                window.Closed -= OnClosed;
                if (closing is not null)
                {
                    window.AppWindow.Closing -= closing;
                }
            }
        }
        window.Closed += OnClosed;

        var root = new WindowShell();
        root.Init(title, content);
        window.Content = root;
        // Window.Title is what the taskbar, Alt-Tab and UI Automation read. The caption is given the
        // same string, so the two cannot name one window two things.
        window.Title = title;
        window.AppWindow.Resize(ToDpi(window, logical));
        SetAppIcon(window.AppWindow);
        // Last: the caption is handed over only once the window has content to hand over.
        WindowCaption.Extend(window, root.DragRegion);
    }

    /// <summary>
    /// Takes a closing <paramref name="window"/> off the screen, and so out of the active state,
    /// before anything of it is torn down. Every window with a <c>TitleBar</c> in its caption calls
    /// it first thing in its <c>Closed</c> handler.
    /// </summary>
    /// <remarks>
    /// A window still active when it is destroyed is deactivated inside the destroy. The
    /// <c>TitleBar</c> control answers a deactivation by asking for its window's id, finds the
    /// content already detached, and drops its non-client input source, whose release destroys a
    /// window of its own from within the input layer's message handling. The input layer ends the
    /// process over that (docs/client-traps.md). Hidden first, the window is deactivated while
    /// everything is intact, and the destroy has no activation left to change.
    /// </remarks>
    internal static void Withdraw(Window window) => window.AppWindow.Hide();

    /// <summary>
    /// Puts the brand icon in <paramref name="window"/>'s title bar and taskbar button.
    /// </summary>
    /// <remarks>
    /// WinUI 3 does not surface the exe's embedded <c>ApplicationIcon</c> on a window by itself, so
    /// every window is given app.ico, laid down next to the exe (and under Images\ in the MSIX) by
    /// the csproj Content item. AppContext.BaseDirectory is the exe directory unpackaged and the
    /// package install root packaged, so the one path fits both.
    /// <para>
    /// Loaded once and shared, at the two sizes Windows draws a window's icon at:
    /// <c>SetIcon(path)</c> loads a copy for every window and never gives it back (three GDI
    /// objects and one USER object). Best-effort: a missing or unreadable file leaves the system
    /// default, which is cosmetic and never worth failing window creation over.
    /// </para>
    /// </remarks>
    internal static void SetAppIcon(AppWindow window)
    {
        if (BrandIcon.Value is not { } icon)
        {
            return;
        }
        window.SetTitleBarIcon(icon.Small);
        window.SetTaskbarIcon(icon.Large);
    }

    // Never destroyed: every window this app opens until it exits shows it.
    private static readonly Lazy<(IconId Small, IconId Large)?> BrandIcon = new(() =>
    {
        var path = Path.Combine(AppContext.BaseDirectory, "Images", "app.ico");
        var small = LoadImage(IntPtr.Zero, path, ImageIcon, GetSystemMetrics(SmCxSmIcon), GetSystemMetrics(SmCySmIcon), LrLoadFromFile);
        var large = LoadImage(IntPtr.Zero, path, ImageIcon, GetSystemMetrics(SmCxIcon), GetSystemMetrics(SmCyIcon), LrLoadFromFile);
        if (small == IntPtr.Zero || large == IntPtr.Zero)
        {
            Log.Warn("window: the app icon could not be loaded");
            return null;
        }
        return (Win32Interop.GetIconIdFromIcon(small), Win32Interop.GetIconIdFromIcon(large));
    });

    /// <summary>
    /// Makes <paramref name="window"/> the window in front, restoring it first if it is minimised.
    /// </summary>
    /// <remarks>
    /// Two steps before the activation itself. A minimised window is restored, because a window the
    /// reader asked for is asked for on screen: that is the path a second double-click on a message
    /// whose window is minimised takes.
    /// <para>
    /// And after an out-of-process activation (the Microsoft OAuth redirect arrives through the
    /// browser) this process does not hold foreground rights at all, so a bare <c>Activate()</c> is
    /// ignored. Attaching briefly to the current foreground window's input queue is the standard way
    /// past the OS's foreground-stealing lock.
    /// </para>
    /// </remarks>
    internal static void BringToForeground(Window window)
    {
        var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(window);
        if (IsIconic(hwnd))
        {
            ShowWindow(hwnd, SwRestore);
        }
        var foreground = GetForegroundWindow();
        if (foreground != hwnd)
        {
            var foreThread = GetWindowThreadProcessId(foreground, out _);
            var thisThread = GetCurrentThreadId();
            var attached = foreThread != thisThread && AttachThreadInput(thisThread, foreThread, true);
            SetForegroundWindow(hwnd);
            BringWindowToTop(hwnd);
            if (attached)
            {
                AttachThreadInput(thisThread, foreThread, false);
            }
        }
        window.Activate();
    }

    /// <summary>
    /// Brings <paramref name="window"/> to the front and puts focus inside it once its content has
    /// loaded.
    /// </summary>
    /// <remarks>
    /// The front is taken once, and this does not watch it afterwards. Nothing of the app's own
    /// takes it back, because a window is shown only after the input that asked for it has been
    /// delivered (MainWindow.ReadingWindows.cs); a second grab here would be hedging against that
    /// and would be indistinguishable from a real regression in the log. The one thing that does
    /// take it back belongs to the shell, which knows which window it opened and when a browser is
    /// attaching under it.
    /// <para>
    /// Focus waits for <c>Loaded</c>, which is the first moment the tree has anything to focus.
    /// </para>
    /// <para>
    /// ⚠️ Nothing here may touch <c>FocusManager</c>'s static moves. They act on the element that
    /// holds focus NOW, which is in the mailbox, so a call meant to put focus in this window
    /// focused the mailbox instead and activated it: measured at 64 opens out of 64, a mailbox
    /// activation 7 to 22 ms after the window appeared, which is what put the window behind it.
    /// A window that needs focus somewhere specific asks that element, never the focus manager.
    /// </para>
    /// </remarks>
    internal static void Present(Window window)
    {
        BringToForeground(window);
        if (window.Content is not FrameworkElement root)
        {
            return;
        }
        if (root.IsLoaded)
        {
            FocusInto(root);
            return;
        }
        void OnLoaded(object sender, RoutedEventArgs e)
        {
            root.Loaded -= OnLoaded;
            FocusInto(root);
        }
        root.Loaded += OnLoaded;
    }

    // Focus THIS window's first focusable element, named explicitly. The element-scoped calls only:
    // see Present's remarks for what the static move does instead.
    private static void FocusInto(FrameworkElement root)
    {
        try
        {
            if (FocusManager.FindFirstFocusableElement(root) is { } first)
            {
                _ = FocusManager.TryFocusAsync(first, FocusState.Programmatic);
            }
        }
        catch (Exception ex)
        {
            // Best-effort: the window is already in front, and the cost of failing here is the
            // reader pressing Tab once. Never worth taking the app down for.
            Log.Warn($"window: could not focus into it ({ex.GetType().Name})");
        }
    }

    /// <summary>
    /// <paramref name="logical"/> multiplied by <paramref name="window"/>'s monitor scale
    /// (DPI / 96), so a default size is the intended size on any display.
    /// </summary>
    internal static SizeInt32 ToDpi(Window window, SizeInt32 logical)
    {
        // DpiOf never answers zero, so this can never scale by it.
        var scale = DpiOf(window) / 96.0;
        return new SizeInt32((int)(logical.Width * scale), (int)(logical.Height * scale));
    }

    /// <summary>
    /// The scale of the display <paramref name="window"/> is on, in dots per inch, or 96 (100%)
    /// when the system declines to say.
    /// </summary>
    /// <remarks>
    /// Per window rather than for the primary display, which is the only form that answers
    /// correctly on a mixed-DPI desktop.
    /// </remarks>
    internal static uint DpiOf(Window window)
    {
        var dpi = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(window));
        return dpi == 0 ? 96u : dpi;
    }

    private const int SwRestore = 9;
    private const int SmCxIcon = 11;
    private const int SmCyIcon = 12;
    private const int SmCxSmIcon = 49;
    private const int SmCySmIcon = 50;
    private const uint ImageIcon = 1;
    private const uint LrLoadFromFile = 0x10;

    [DllImport("user32.dll")] private static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr LoadImage(IntPtr instance, string name, uint type, int cx, int cy, uint load);
    [DllImport("user32.dll")] private static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] private static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")] private static extern bool ShowWindow(IntPtr hwnd, int cmdShow);
    [DllImport("user32.dll")] private static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] private static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] private static extern bool BringWindowToTop(IntPtr hwnd);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint processId);
    [DllImport("user32.dll")] private static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool attach);
    [DllImport("kernel32.dll")] private static extern uint GetCurrentThreadId();
}
