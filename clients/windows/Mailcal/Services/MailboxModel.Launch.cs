// The launch view of MailboxModel (docs/boot-sequence.md, "Hosting the constructor: the launch
// view"): what the window shows while the stored accounts are read and ConnectAsync waits on the
// core's constructor, and when either has failed. LaunchState decides; this file owns the delay and
// what the XAML binds.

using Microsoft.UI.Xaml;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    private readonly LaunchState _launch = new();
    private CancellationTokenSource? _launchDelay;

    /// <summary>
    /// Show the progress ring and "Opening your mailbox…": only once the constructor has outlasted
    /// the core's launch-status delay, so a normal open never raises and removes it.
    /// </summary>
    public Visibility LaunchVisibility => _launch.ShowsStatus ? Visibility.Visible : Visibility.Collapsed;

    /// <summary>Why the launch stopped, with a Retry under it, in place of every other surface.</summary>
    public Visibility LaunchFailureVisibility => _launch.Failure is null ? Visibility.Collapsed : Visibility.Visible;

    /// <summary>The reason <see cref="LaunchFailureVisibility"/> shows.</summary>
    public string LaunchFailure => _launch.Failure ?? string.Empty;

    /// <summary>What to do when Retry does not help, under the reason.</summary>
    public Visibility LaunchWayOutVisibility => _launch.ShowsWayOut ? Visibility.Visible : Visibility.Collapsed;

    /// <summary>The step of <see cref="LaunchWayOutVisibility"/>, which is outside the app: nothing on this
    /// view deletes anything. Every credential's name starts with the app's id.</summary>
    public static string LaunchWayOut => L10n.StatusAccountsUnreadableStepWindows(CredentialStore.Prefix);

    /// <summary>False while the launch runs and once it has failed. Settings is not offered until then:
    /// its Add account is account setup by another way in.</summary>
    internal bool HasLaunched => !_launch.HoldsWindow;

    /// <summary>Starts the launch again, from reading the stored accounts.</summary>
    public void RetryLaunch() => _ = OpenStoredAccountsAsync();

    /// <summary>
    /// Reads the stored accounts and connects them, behind the launch view. The read is off the UI
    /// thread: it takes the credential store's lock, which another run of the app can hold.
    /// </summary>
    private async Task OpenStoredAccountsAsync()
    {
        if (!BeginLaunch())
        {
            return;
        }
        _connecting = true;
        string[] configs = [];
        string? storeSubdir = null;
#if DEBUG
        // A debug launch may override the accounts to target the local Stalwart harness instead of
        // the stored (personal) accounts; both the engine store AND the credential store are then
        // isolated in a dev namespace, so a form-add during a harness run never touches real
        // accounts. Null storeSubdir ⇒ a normal stored-accounts launch. See StartupConfigs.
        var dev = ResolveDevAccount();
        storeSubdir = dev?.StoreSubdir;
#endif
        try
        {
#if DEBUG
            configs = await Task.Run(() => StartupConfigs(dev));
#else
            configs = await Task.Run(CredentialStore.Configs);
#endif
        }
        catch (Exception error)
        {
            // Not an empty store: accounts are there and could not be listed, or not one was given up.
            // So no core is opened over none of them (docs/boot-sequence.md, "Hosting the constructor",
            // rule 4).
            Log.Error($"the stored accounts could not be read, so none was opened ({CoreError.Describe(error)})");
            _ui.TryEnqueue(() =>
            {
                if (error is NewerAccountsException)
                {
                    FailLaunch(L10n.StatusAccountsNewer());
                }
                else
                {
                    FailLaunch(L10n.StatusAccountsUnreadable(), isUnreadable: true);
                }
            });
            return;
        }
        _ui.TryEnqueue(() =>
        {
            // First run (no MAIL account stored) shows the full-screen form; set this before
            // connecting, so that a first-run connect (account-less engine) ends on the form.
            //
            // The core keeps entries of its own in this same store under reserved ids (the Allodia
            // grant, the own AI endpoint's key), so the length of this array is not the number of mail
            // accounts. Somebody who signs in on the first-run screen, or saves an endpoint, and quits
            // before adding a mailbox would otherwise be met at the next launch by an empty inbox and
            // no way back to setup. The core routes those entries out before anything reads them as a
            // mailbox; this asks it the same question.
            NeedsSetup = CredentialStore.HoldsNoMailAccount(configs);
            Log.Info(configs.Length == 0
                ? "no stored account, bringing up an account-less app for setup"
                : $"{configs.Length} stored account(s), connecting");
            _ = ConnectAsync(configs, storeSubdir);
        });
    }

    // On the UI thread, before the stored accounts are read. Until EndLaunch the window is a blank page.
    // False while a launch is running, which a second press of Retry must not start again.
    private bool BeginLaunch()
    {
        if (!_launch.Begin())
        {
            return false;
        }
        _launchDelay = new CancellationTokenSource();
        _ = RevealLaunchStatusAsync(_launchDelay.Token);
        RaiseLaunch();
        return true;
    }

    private async Task RevealLaunchStatusAsync(CancellationToken token)
    {
        try
        {
            await Task.Delay((int)MailcalBindingsMethods.LaunchStatusAfterMs(), token).ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            return;
        }
        _ui.TryEnqueue(() =>
        {
            _launch.DelayElapsed();
            Raise(nameof(LaunchVisibility));
        });
    }

    // On the UI thread, once the constructor has returned: the launch view gives way to whichever
    // surface the state now calls for.
    private void EndLaunch()
    {
        StopLaunchDelay();
        _launch.Opened();
        RaiseLaunch();
    }

    // On the UI thread, when there is no app to show: `reason` and a Retry have the window.
    private void FailLaunch(string reason, bool isUnreadable = false)
    {
        _connecting = false;
        StopLaunchDelay();
        _launch.Failed(reason, isUnreadable);
        RaiseLaunch();
    }

    private void StopLaunchDelay()
    {
        _launchDelay?.Cancel();
        _launchDelay?.Dispose();
        _launchDelay = null;
    }

    private void RaiseLaunch()
    {
        Raise(nameof(LaunchVisibility));
        Raise(nameof(LaunchFailure));
        Raise(nameof(LaunchFailureVisibility));
        Raise(nameof(LaunchWayOutVisibility));
        Raise(nameof(SetupVisibility));
        Raise(nameof(MainVisibility));
    }
}
