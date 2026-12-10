// Closing a WebView2 once nothing of it is in flight.
//
// A WebView2 closed while anything it started is unfinished can end the process: its creation, a
// navigation asked for and not yet begun or still loading, or a call awaiting its answer
// (ExecuteScriptAsync, AddScriptToExecuteOnDocumentCreatedAsync). Each answers by a message the
// WebView2 posted to itself (WM_USER+1), which arrives after the close, and its window procedure
// reads freed memory: an access violation inside EmbeddedBrowserWebView with no frame of ours. Nor
// may the close run inside one of its own event handlers, which go on using the view once the
// handler returns. A window destroyed with its WebView2 takes those messages with it, so only a
// window kept for reuse meets this (Services/ReusableWindow.cs, docs/client-traps.md).

using System;
using System.Threading.Tasks;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml.Controls;
using Windows.Foundation;

namespace Allodia.Mailcal.Services;

/// <summary>
/// Closes one WebView2 when its creation, its navigations and its calls have finished. Every
/// navigation and asynchronous call the app makes into the view goes through <see cref="Navigate"/>
/// and <see cref="Call{T}"/>, so the close can see it (Services/WebViewWork.cs counts them).
/// </summary>
internal sealed class WebViewRelease
{
    // A page that never answers must not keep a closed view's browser process alive.
    private static readonly TimeSpan Bound = TimeSpan.FromSeconds(5);

    private readonly WebView2 _view;
    private readonly WebViewWork _work = new();
    private readonly TaskCompletionSource _done = new();

    /// <summary>Starts counting <paramref name="view"/>'s loads. Build it before the first one.</summary>
    internal WebViewRelease(WebView2 view)
    {
        _view = view;
        view.NavigationStarting += (_, _) => _work.Started();
        view.NavigationCompleted += (_, _) =>
        {
            _work.Completed();
            Settle();
        };
    }

    /// <summary>Starts a navigation (a <c>NavigateToString</c>), counted from this call rather
    /// than from its NavigationStarting.</summary>
    internal void Navigate(Action navigate)
    {
        _work.Asked();
        try
        {
            navigate();
        }
        catch
        {
            _work.Refused();
            throw;
        }
    }

    /// <summary>Awaits <paramref name="operation"/>, a call into the view's CoreWebView2, holding
    /// any close until it has answered.</summary>
    internal async Task<T> Call<T>(IAsyncOperation<T> operation)
    {
        _work.CallStarted();
        try
        {
            return await operation;
        }
        finally
        {
            _work.CallEnded();
            Settle();
        }
    }

    /// <summary>
    /// Closes the view as soon as <paramref name="creation"/> (its <c>EnsureCoreWebView2Async</c>,
    /// if one was started) and everything else in flight have finished, and within a few seconds
    /// whatever happens.
    /// </summary>
    internal async void Close(Task? creation)
    {
        _work.Want();
        if (creation is { IsCompleted: false })
        {
            // Counted like a call, and awaited with WhenAny, so a creation that failed is waited
            // for and not rethrown here.
            _work.CallStarted();
            await Task.WhenAny(creation, Task.Delay(Bound));
            _work.CallEnded();
        }
        Settle();
        if (await Task.WhenAny(_done.Task, Task.Delay(Bound)) != _done.Task)
        {
            Log.Warn("web view: closed with work still in flight after waiting for it");
            CloseNow();
        }
    }

    // Never closes from the caller's stack, which may be one of the view's own event handlers: the
    // close is queued, and asks again when it runs.
    private void Settle()
    {
        if (!_work.MayClose)
        {
            return;
        }
        _view.DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () =>
        {
            if (_work.MayClose)
            {
                CloseNow();
            }
        });
    }

    private void CloseNow()
    {
        if (!_work.Close())
        {
            return;
        }
        _done.TrySetResult();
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
