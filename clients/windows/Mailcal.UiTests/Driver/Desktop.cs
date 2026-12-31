// What a window is to the desktop rather than to the app: which one is in front, whether it wears
// an icon, and the caption buttons the system draws beside the app's own caption. None of it is a
// XAML element, so the agent cannot see it.

using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Automation;
using System.Xml.Linq;

namespace Allodia.Mailcal.UiTests.Driver;

internal static class Desktop
{
    /// <summary>The title of whichever window holds the foreground.</summary>
    internal static string ForegroundTitle()
    {
        var text = new StringBuilder(512);
        GetWindowTextW(GetForegroundWindow(), text, text.Capacity);
        return text.ToString();
    }

    /// <summary>
    /// Whether <paramref name="hwnd"/> carries an icon of its own, small and big: WM_GETICON is what
    /// the title bar, the taskbar and Alt-Tab read. WinUI 3 puts none on a window by itself, so a
    /// window that forgets to ask for one wears the system's default beside its siblings.
    /// </summary>
    internal static bool HasIcon(long hwnd) =>
        SendMessageW((nint)hwnd, WmGetIcon, 0, 0) != 0 && SendMessageW((nint)hwnd, WmGetIcon, 1, 0) != 0;

    /// <summary>Tells <paramref name="hwnd"/> that the Windows session ends, as signing out does, and
    /// returns once its app has answered: Windows ends the process then, and this does not.</summary>
    internal static void EndSession(long hwnd)
    {
        SendMessageW((nint)hwnd, WmQueryEndSession, 0, EndSessionLogoff);
        SendMessageW((nint)hwnd, WmEndSession, 1, EndSessionLogoff);
    }

    /// <summary>
    /// The window's minimise, maximise and close buttons, keyed by AutomationId. The system draws
    /// them in a pane of the window's own, outside the XAML tree, so they are read through UI
    /// Automation, scoped to that pane: a search of the whole window would cross a message body's
    /// browser.
    /// </summary>
    internal static IReadOnlyDictionary<string, System.Windows.Rect> CaptionButtons(long hwnd)
    {
        var window = AutomationElement.FromHandle((nint)hwnd);
        var pane = window.FindFirst(TreeScope.Children,
                new PropertyCondition(AutomationElement.ClassNameProperty, "ReunionWindowingCaptionControls"))
            ?? throw new InvalidOperationException($"window {hwnd} has no system caption pane, so its caption buttons cannot be read");
        var buttons = new Dictionary<string, System.Windows.Rect>();
        foreach (var id in new[] { "Minimize", "Maximize", "Close" })
        {
            var button = pane.FindFirst(TreeScope.Descendants, new PropertyCondition(AutomationElement.AutomationIdProperty, id))
                ?? throw new InvalidOperationException(
                    $"the window carries no '{id}' caption button. Extending into the caption hides the system strip and leaves these three in place; a window that lost them cannot be closed with a pointer at all");
            buttons[id] = button.Current.BoundingRectangle;
        }
        return buttons;
    }

    /// <summary>The element under <paramref name="root"/> with AutomationId <paramref name="id"/>, of
    /// <paramref name="type"/> when one is given. The id comes first, quoted, so check-automation-ids
    /// reads it.</summary>
    internal static AutomationElement? ById(string id, AutomationElement root, ControlType? type = null) =>
        root.FindFirst(TreeScope.Descendants, type is null
            ? new PropertyCondition(AutomationElement.AutomationIdProperty, id)
            : new AndCondition(
                new PropertyCondition(AutomationElement.AutomationIdProperty, id),
                new PropertyCondition(AutomationElement.ControlTypeProperty, type)));

    internal static void Press(AutomationElement button) =>
        ((InvokePattern)button.GetCurrentPattern(InvokePattern.Pattern)).Invoke();

    /// <summary>How tall a caption is in this app, in the units XAML is written in, read from
    /// App.xaml where every window's caption reads it: a copy here would let the two disagree.</summary>
    internal static double CaptionHeightDip()
    {
        var path = Path.Combine(App.Repo, "clients", "windows", "Mailcal", "App.xaml");
        var value = XDocument.Load(path).Descendants()
            .FirstOrDefault(e => e.Name.LocalName == "Double" && e.Attributes().Any(a => a.Name.LocalName == "Key" && a.Value == "AppCaptionHeight"))
            ?? throw new InvalidOperationException($"{path} no longer defines AppCaptionHeight");
        return double.Parse(value.Value, System.Globalization.CultureInfo.InvariantCulture);
    }

    /// <summary>Whether this desktop is in dark mode, which is what an app that follows it draws.</summary>
    internal static bool Dark() =>
        Microsoft.Win32.Registry.GetValue(@"HKEY_CURRENT_USER\SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme", 1) is 0;

    /// <summary>The window's rectangle on screen, in physical pixels.</summary>
    internal static System.Drawing.Rectangle Bounds(long hwnd)
    {
        GetWindowRect((nint)hwnd, out var r);
        return System.Drawing.Rectangle.FromLTRB(r.Left, r.Top, r.Right, r.Bottom);
    }

    /// <summary>
    /// Sizes <paramref name="hwnd"/> to <paramref name="width"/> by <paramref name="height"/>, in the
    /// units XAML is written in, restored first if it was maximised; disposing puts it back as it
    /// was. The app keeps its bounds for the next launch, so a case that shrinks it puts it back.
    /// </summary>
    /// <remarks>
    /// What is put back is the window's placement, its restored rectangle and whether it was
    /// maximised, and not its bounds: a maximised window's bounds are the screen, and moving the
    /// restored window to them would make the screen its restored size, which the app then keeps.
    /// </remarks>
    internal static IDisposable Resized(long hwnd, double width, double height)
    {
        var handle = (nint)hwnd;
        var saved = Placement(handle);
        var scale = GetDpiForWindow(handle) / 96.0;
        ShowWindow(handle, ShowRestore);
        var restored = Bounds(hwnd);
        MoveWindow(handle, restored.X, restored.Y, (int)(width * scale), (int)(height * scale), true);
        return new Restore(() => SetWindowPlacement(handle, ref saved));
    }

    /// <summary>Moves <paramref name="hwnd"/> up where it reaches below the work area. A launch with
    /// no stored placement is put a step lower than the one before it, so some end behind the
    /// taskbar, and a case that reads the bottom of the window off the screen reads that.</summary>
    internal static void BringIntoWorkArea(long hwnd)
    {
        var handle = (nint)hwnd;
        var bounds = Bounds(hwnd);
        var monitor = new NativeMonitor { Size = (uint)Marshal.SizeOf<NativeMonitor>() };
        if (IsZoomed(handle) || !GetMonitorInfoW(MonitorFromWindow(handle, NearestMonitor), ref monitor) || bounds.Bottom <= monitor.Work.Bottom)
        {
            return;
        }
        MoveWindow(handle, bounds.X, Math.Max(monitor.Work.Top, monitor.Work.Bottom - bounds.Height), bounds.Width, bounds.Height, true);
    }

    /// <summary>Maximises <paramref name="hwnd"/>; disposing puts back the placement it had.</summary>
    internal static IDisposable Maximised(long hwnd)
    {
        var handle = (nint)hwnd;
        var saved = Placement(handle);
        ShowWindow(handle, ShowMaximise);
        return new Restore(() => SetWindowPlacement(handle, ref saved));
    }

    private static NativePlacement Placement(nint hwnd)
    {
        var placement = new NativePlacement { Length = (uint)Marshal.SizeOf<NativePlacement>() };
        if (!GetWindowPlacement(hwnd, ref placement))
        {
            throw new InvalidOperationException($"window {hwnd} gave no placement, so a resize could not be put back");
        }
        return placement;
    }

    private sealed class Restore(Action restore) : IDisposable
    {
        public void Dispose() => restore();
    }

    private const int ShowRestore = 9;
    private const int ShowMaximise = 3;
    private const uint NearestMonitor = 2;

    [DllImport("user32.dll")] private static extern bool MoveWindow(nint hwnd, int x, int y, int width, int height, bool repaint);
    [DllImport("user32.dll")] private static extern bool ShowWindow(nint hwnd, int command);
    [DllImport("user32.dll")] private static extern bool IsZoomed(nint hwnd);
    [DllImport("user32.dll")] private static extern nint MonitorFromWindow(nint hwnd, uint fallback);
    [DllImport("user32.dll")] private static extern bool GetMonitorInfoW(nint monitor, ref NativeMonitor info);
    [DllImport("user32.dll")] private static extern bool GetWindowPlacement(nint hwnd, ref NativePlacement placement);
    [DllImport("user32.dll")] private static extern bool SetWindowPlacement(nint hwnd, ref NativePlacement placement);
    [DllImport("user32.dll")] private static extern uint GetDpiForWindow(nint hwnd);

    private const uint WmGetIcon = 0x007F;
    private const uint WmQueryEndSession = 0x0011;
    private const uint WmEndSession = 0x0016;
    private const nint EndSessionLogoff = int.MinValue;

    [StructLayout(LayoutKind.Sequential)]
    private struct NativeRect
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativePoint
    {
        public int X;
        public int Y;
    }

    // MONITORINFO: the whole monitor, and what the taskbar leaves of it.
    [StructLayout(LayoutKind.Sequential)]
    private struct NativeMonitor
    {
        public uint Size;
        public NativeRect Whole;
        public NativeRect Work;
        public uint Flags;
    }

    // WINDOWPLACEMENT: the show state, and the restored rectangle in workspace coordinates.
    [StructLayout(LayoutKind.Sequential)]
    private struct NativePlacement
    {
        public uint Length;
        public uint Flags;
        public uint ShowCmd;
        public NativePoint MinPosition;
        public NativePoint MaxPosition;
        public NativeRect NormalPosition;
    }

    [DllImport("user32.dll")] private static extern bool GetWindowRect(nint hwnd, out NativeRect rect);

    [DllImport("user32.dll")] private static extern nint GetForegroundWindow();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetWindowTextW(nint hwnd, StringBuilder text, int count);
    [DllImport("user32.dll")] private static extern nint SendMessageW(nint hwnd, uint message, nint wParam, nint lParam);
}
