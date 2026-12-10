// What one WebView2 has in flight, and whether a close asked for may run now. WebViewRelease.cs
// feeds it the view's events and says why a close must wait; this half is WinUI-free so that
// Mailcal.Tests can state the rule.

using System;

namespace Allodia.Mailcal.Services;

/// <summary>Counts one WebView2's navigations and calls, and holds its close until none is left.</summary>
internal sealed class WebViewWork
{
    // Asked for and not yet started: NavigationStarting is raised after NavigateToString returns.
    private int _asked;
    private int _loading;
    private int _calls;

    /// <summary>Whether a close has been asked for.</summary>
    internal bool Wanted { get; private set; }

    /// <summary>Whether the close has run.</summary>
    internal bool Closed { get; private set; }

    /// <summary>Whether a navigation or a call has not finished.</summary>
    internal bool Busy => _asked > 0 || _loading > 0 || _calls > 0;

    /// <summary>Whether the close may run now: asked for, not yet run, and nothing in flight.</summary>
    internal bool MayClose => Wanted && !Closed && !Busy;

    /// <summary>The app asked for a navigation.</summary>
    internal void Asked() => _asked++;

    /// <summary>The navigation asked for was refused before it started.</summary>
    internal void Refused() => _asked = Math.Max(0, _asked - 1);

    /// <summary>NavigationStarting: one asked for, or one the page started itself.</summary>
    internal void Started()
    {
        _asked = Math.Max(0, _asked - 1);
        _loading++;
    }

    /// <summary>NavigationCompleted, whether it loaded, failed or was cancelled.</summary>
    internal void Completed() => _loading = Math.Max(0, _loading - 1);

    internal void CallStarted() => _calls++;

    internal void CallEnded() => _calls = Math.Max(0, _calls - 1);

    internal void Want() => Wanted = true;

    /// <summary>Marks the close as run. False when it already had, so it runs once.</summary>
    internal bool Close()
    {
        if (Closed)
        {
            return false;
        }
        Closed = true;
        return true;
    }
}
