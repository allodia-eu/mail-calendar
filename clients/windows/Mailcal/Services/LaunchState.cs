// What the main window shows while the core's constructor runs (docs/boot-sequence.md, "Hosting
// the constructor: the launch view"): a blank page until the core's launch-status delay has
// passed, then the opening status, and neither once the constructor has returned. A launch that
// stopped before it had an app keeps the window too, with the reason and a way to try again.
//
// Pure BCL on purpose: Mailcal.Tests links this file. The delay and the bindings are
// MailboxModel.Launch.cs.

namespace Allodia.Mailcal.Services;

/// <summary>Whether the window is waiting on the core's constructor, and whether it says so yet.</summary>
public sealed class LaunchState
{
    private bool _delayElapsed;
    private bool _retrying;
    private bool _isUnreadable;

    /// <summary>The constructor is running, so no other top-level surface may show.</summary>
    public bool Opening { get; private set; }

    /// <summary>Show the progress indicator and "Opening your mailbox…".</summary>
    public bool ShowsStatus => Opening && _delayElapsed;

    /// <summary>Why the launch stopped before it had an app, in the person's language, or null.</summary>
    public string? Failure { get; private set; }

    /// <summary>A launch started by Retry has failed too, so another may not help either. Until one
    /// succeeds.</summary>
    public bool RetryFailed { get; private set; }

    /// <summary>Say under the reason what a person can do when Retry does not help: for stored accounts
    /// that could not be read, and nothing else.</summary>
    public bool ShowsWayOut => Failure is not null && _isUnreadable && RetryFailed;

    /// <summary>The launch has the window, so neither account setup nor the mailbox may show.</summary>
    public bool HoldsWindow => Opening || Failure is not null;

    /// <summary>The launch starts, or is tried again. False, and nothing starts, while one is running: two
    /// cores must not open one store.</summary>
    public bool Begin()
    {
        if (Opening)
        {
            return false;
        }
        Opening = true;
        _retrying = Failure is not null;
        Failure = null;
        _delayElapsed = false;
        return true;
    }

    /// <summary>The launch-status delay ran out. It changes nothing once the constructor has returned.</summary>
    public void DelayElapsed() => _delayElapsed = true;

    /// <summary>The constructor returned an app.</summary>
    public void Opened()
    {
        Opening = false;
        RetryFailed = false;
    }

    /// <summary>The launch stopped for <paramref name="reason"/>. Never account setup instead: it would
    /// read as every account having gone. <paramref name="isUnreadable"/>: because the stored accounts
    /// could not be read.</summary>
    public void Failed(string reason, bool isUnreadable = false)
    {
        Opening = false;
        Failure = reason;
        _isUnreadable = isUnreadable;
        RetryFailed |= _retrying;
    }
}
