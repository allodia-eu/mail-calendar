// Every page, app or system setting this client hands to the OS opens through here: a browser
// sign-in, a meeting's Join, a link in a message, Windows' default-apps page.
//
// A debug build launched with MAILCAL_NO_EXTERNAL_OPEN=1 opens nothing and answers as though the
// OS had opened it, so a run of the UI suites, which complete a browser sign-in with the requests
// the page would make rather than through the page, leaves no browser tabs behind. The log says
// that a launch was held back and never what it was: a URL can carry a sign-in's state and the
// account it is for (docs/logging.md). A help page is the exception: which one says nothing of anybody.

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

internal static class ExternalLauncher
{
    /// <summary>Opens <paramref name="page"/> of the help in the person's browser: this app's only WebView2
    /// is the locked-down reading island (docs/rendering-security.md), which is not a browser.</summary>
    public static async Task OpenHelp(HelpPage page)
    {
        Log.Info($"opening the help page {page}");
        await Open(new Uri(MailcalBindingsMethods.HelpPageUrl(page)));
    }

    /// <summary>Opens <paramref name="uri"/> in whatever the OS assigns to it; whether it did.</summary>
    public static async Task<bool> Open(Uri uri)
    {
#if DEBUG
        if (Environment.GetEnvironmentVariable("MAILCAL_NO_EXTERNAL_OPEN")?.Trim() == "1")
        {
            Log.Info($"launch hook: MAILCAL_NO_EXTERNAL_OPEN -> a {uri.Scheme} launch was not handed to the OS");
            return true;
        }
#endif
        return await Windows.System.Launcher.LaunchUriAsync(uri);
    }
}
