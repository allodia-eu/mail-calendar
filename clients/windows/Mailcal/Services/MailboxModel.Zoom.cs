// Zoom accounts connected for video meetings alone (docs/conferencing.md rule 17), as Settings →
// Videoconferencing offers them. Connect Zoom is a browser sign-in the core holds as it holds an
// account's (MailboxModel.BrowserSignIn.cs drives it): this host binds a loopback port first, since
// the core needs its address to start the sign-in, and Zoom returns to that port's /zoom path.

using System.Net;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    /// <summary>Connects a Zoom account through the browser. Supersedes a sign-in still out.</summary>
    internal void ConnectZoom()
    {
        if (_app is null)
        {
            return;
        }
        // A loopback belongs to the sign-in it was bound for, which this one supersedes.
        StopListening();
        string redirect;
        try
        {
            redirect = (_signInLoopback = NewGoogleLoopback()).RedirectUri;
        }
        catch (HttpListenerException ex)
        {
            // Sent with nowhere to return to, which the core refuses and the section says.
            Log.Error($"zoom: no loopback port could be opened for the browser to return to ({ex.ErrorCode})");
            redirect = string.Empty;
        }
        Log.Info("zoom: sign-in started");
        DispatchMeetingService(new MeetingServiceIntent.ConnectZoom(redirect));
    }

    /// <summary>Cancels the Zoom sign-in <paramref name="browser"/>, from its section's
    /// Cancel.</summary>
    internal void CancelZoomSignIn(BrowserSignIn browser) =>
        DispatchMeetingService(new MeetingServiceIntent.CancelSignIn(browser.Attempt));

    /// <summary>Disconnects <paramref name="account"/>; the core erases its grant off this thread
    /// and its button runs meanwhile.</summary>
    internal void DisconnectZoom(ZoomAccount account)
    {
        Log.Info("zoom: disconnect");
        DispatchMeetingService(new MeetingServiceIntent.Disconnect(account.Account));
    }

    private void DispatchMeetingService(MeetingServiceIntent intent) =>
        _app?.Dispatch(new Intent.MeetingServices(intent));
}
