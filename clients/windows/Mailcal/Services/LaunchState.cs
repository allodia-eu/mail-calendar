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

    /// <summary>The constructor is running, so no other top-level surface may show.</summary>
    public bool Opening { get; private set; }

    /// <summary>Show the progress indicator and "Opening your mailbox…".</summary>
    public bool ShowsStatus => Opening && _delayElapsed;

    /// <summary>Why the launch stopped before it had an app, in the person's language, or null.</summary>
    public string? Failure { get; private set; }

    /// <summary>The launch has the window, so neither account setup nor the mailbox may show.</summary>
    public bool HoldsWindow => Opening || Failure is not null;

    /// <summary>
    /// Whether accounts are stored and no mail account among them could be read, which leaves nothing to
    /// open. An account that could not be read is an empty document in <paramref name="configs"/>, and
    /// <paramref name="isReserved"/> knows the entries that are not mail accounts.
    /// </summary>
    public static bool NoneReadable(IReadOnlyCollection<string> configs, Func<string, bool> isReserved) =>
        configs.Contains(string.Empty) && configs.All(config => config.Length == 0 || isReserved(config));

    /// <summary>The launch starts, or is tried again.</summary>
    public void Begin()
    {
        Opening = true;
        Failure = null;
        _delayElapsed = false;
    }

    /// <summary>The launch-status delay ran out. It changes nothing once the constructor has returned.</summary>
    public void DelayElapsed() => _delayElapsed = true;

    /// <summary>The constructor returned an app.</summary>
    public void Opened() => Opening = false;

    /// <summary>The launch stopped for <paramref name="reason"/>. Never account setup instead: it would
    /// read as every account having gone.</summary>
    public void Failed(string reason)
    {
        Opening = false;
        Failure = reason;
    }
}
