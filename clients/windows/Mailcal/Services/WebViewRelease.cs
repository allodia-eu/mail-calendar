// Closing a WebView2 once nothing of it is in flight.
//
// A WebView2 closed while it is still being created or still loading a page, in a window that stays,
// can end the process: a message the WebView2 posted to itself (WM_USER+1) arrives after the close
// and its window procedure reads freed memory, an access violation inside EmbeddedBrowserWebView
// with no frame of ours. A window destroyed with its WebView2 takes that message with it, so only a
// window kept for reuse meets it (Services/ReusableWindow.cs, docs/client-traps.md).

using System;
using System.Threading.Tasks;
using Microsoft.UI.Xaml.Controls;

namespace Allodia.Mailcal.Services;

/// <summary>Closes one WebView2 when its creation and its loads have finished.</summary>
internal sealed class WebViewRelease
{
    // A page that never answers must not keep a closed view's browser process alive.
    private static readonly TimeSpan Bound = TimeSpan.FromSeconds(5);

    private readonly WebView2 _view;
    private int _loading;
    private bool _wanted;
    private bool _closed;

    /// <summary>Starts counting <paramref name="view"/>'s loads. Build it before the first one.</summary>
    internal WebViewRelease(WebView2 view)
    {
        _view = view;
        view.NavigationStarting += (_, _) => _loading++;
        view.NavigationCompleted += (_, _) =>
        {
            _loading = Math.Max(0, _loading - 1);
            CloseIfSettled();
        };
    }

    /// <summary>
    /// Closes the view as soon as <paramref name="creation"/> (its <c>EnsureCoreWebView2Async</c>,
    /// if one was started) and any load in progress have finished, and within a few seconds
    /// whatever happens.
    /// </summary>
    internal async void Close(Task? creation)
    {
        _wanted = true;
        if (creation is { IsCompleted: false })
        {
            // WhenAny, so a creation that failed is waited for and not rethrown here.
            await Task.WhenAny(creation, Task.Delay(Bound));
        }
        if (CloseIfSettled())
        {
            return;
        }
        await Task.Delay(Bound);
        CloseNow();
    }

    private bool CloseIfSettled()
    {
        if (!_wanted || _loading > 0)
        {
            return false;
        }
        CloseNow();
        return true;
    }

    private void CloseNow()
    {
        if (_closed)
        {
            return;
        }
        _closed = true;
        try
        {
            _view.Close();
        }
        catch (Exception ex)
        {
            // A view torn down before its WebView2 ever initialised has nothing to close.
            Log.Warn($"web view: could not close it ({ex.GetType().Name})");
        }
    }
}
