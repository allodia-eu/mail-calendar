// Settings → Videoconferencing's Zoom section (docs/conferencing.md rule 17), as the core's
// ZoomSection decides it: what this host still picks from it. Whether the browser line and its
// Cancel are drawn, what a sign-in or disconnect that did not work says, and what a redraw
// compares. WinUI-free and L10n-free, so each rule is reachable from Mailcal.Tests.

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

/// <summary>The words a failure is said in, from the catalog in the app and plain in a test: a
/// refused sign-in as an account's page says it, and a disconnect the store refused, naming the
/// address.</summary>
internal sealed record ZoomFailureWords(
    Func<AccountChangeRefusal, string> Refused,
    Func<string, string> DisconnectFailed);

internal static class ZoomSectionRules
{
    /// <summary>The sign-in whose waiting line and Cancel the section draws: one that waits on the
    /// browser. Null at every other step, while Connect Zoom runs instead.</summary>
    internal static BrowserSignIn? Waiting(ZoomSection section) =>
        BrowserSignInRules.WaitingLine(section.Browser) is null ? null : section.Browser;

    /// <summary>Why the last sign-in or disconnect did not work; null when there is nothing to
    /// say.</summary>
    internal static string? Said(ZoomFailure? failure, ZoomFailureWords words) => failure switch
    {
        ZoomFailure.SignIn signIn => words.Refused(signIn.Refusal),
        ZoomFailure.Disconnect disconnect => words.DisconnectFailed(disconnect.Address),
        _ => null,
    };

    /// <summary>What a redraw compares: every account and its Disconnect, Connect Zoom, the
    /// sign-in out and the failure. Null draws no section.</summary>
    internal static string Fingerprint(ZoomSection? section)
    {
        if (section is null)
        {
            return "-";
        }
        var accounts = string.Join(
            ";",
            section.Accounts.Select(account => $"{account.Account}={account.Address}:{State(account.Disconnect)}"));
        var connect = section.Connect is { } control ? State(control) : "-";
        return $"{accounts}|{connect}|{BrowserSignInRules.Fingerprint(section.Browser)}|{section.Failure}";
    }

    private static string State(ControlState control) => $"{control.Enabled}/{control.Running}";
}
