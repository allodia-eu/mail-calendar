// The end of the Windows session, as this app's window hears of it. Windows ends the process once
// every window has answered WM_ENDSESSION, and closes none of them first, so what a window does in
// its Closed handler does not happen then. WinUI raises no event for it. An installer that closes a
// running app sends the same message.

using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;

namespace Allodia.Mailcal.Services;

internal static class SessionEnd
{
    private const uint WmEndSession = 0x0016;
    private const uint WmNcDestroy = 0x0082;

    // Kept for as long as the window: native code holds the only other reference to a callback.
    private static readonly Dictionary<nint, SubclassProc> Watched = [];

    /// <summary>Runs <paramref name="ending"/> on <paramref name="window"/>'s thread when the session
    /// ends, before the process does. Call on that thread, once for a window.</summary>
    internal static void Watch(Window window, Action ending)
    {
        var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(window);
        nint Heard(nint target, uint message, nint wParam, nint lParam, nuint id, nuint data)
        {
            // Zero is a session that goes on after all: somebody cancelled the sign-out.
            if (message == WmEndSession && wParam != 0)
            {
                Log.Info("the Windows session is ending");
                ending();
            }
            else if (message == WmNcDestroy)
            {
                RemoveWindowSubclass(target, Watched[target], 0);
                Watched.Remove(target);
            }
            return DefSubclassProc(target, message, wParam, lParam);
        }
        Watched[hwnd] = Heard;
        if (!SetWindowSubclass(hwnd, Watched[hwnd], 0, 0))
        {
            Watched.Remove(hwnd);
            Log.Warn("the end of the Windows session cannot be heard; what is unsaved then is lost");
        }
    }

    private delegate nint SubclassProc(nint hwnd, uint message, nint wParam, nint lParam, nuint id, nuint data);

    [DllImport("comctl32.dll")] private static extern bool SetWindowSubclass(nint hwnd, SubclassProc proc, nuint id, nuint data);
    [DllImport("comctl32.dll")] private static extern bool RemoveWindowSubclass(nint hwnd, SubclassProc proc, nuint id);
    [DllImport("comctl32.dll")] private static extern nint DefSubclassProc(nint hwnd, uint message, nint wParam, nint lParam);
}
