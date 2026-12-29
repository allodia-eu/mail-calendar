// Telling the core that App Installer has a newer version waiting, which it says in a notice
// (docs/updates.md). The app installs nothing and does not restart itself.

using System;
using System.Threading;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    private static readonly TimeSpan UpdateLook = TimeSpan.FromMinutes(5);

    // Held so that it is not collected, and with it the looking.
    private Timer? _updateTimer;

    /// <summary>Looks now and every few minutes, on a pool thread: it asks Windows, which may be
    /// slow. The core ignores a report that says nothing new.</summary>
    private void WatchForUpdate(MailcalApp app)
    {
        var channel = Updates.ChannelFor(AppIdentity.IsPackaged, AppIdentity.UpdateSource);
        if (channel != UpdateChannel.Hosted)
        {
            return;
        }
        _updateTimer?.Dispose();
        _updateTimer = new Timer(
            _ => app.Dispatch(new Intent.Notices(
                new NoticeIntent.ReportUpdate(Updates.Waiting(channel, AppIdentity.UpdateIsStaged)))),
            null, TimeSpan.Zero, UpdateLook);
    }
}
