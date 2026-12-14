// The pure logic behind the email-first detection flow, factored out of the WinUI view so it can
// be unit-tested without a renderer, the Windows twin of Android's/Apple's DetectedConnectForm
// and the route/prefill helpers. Two things here are load-bearing: how a detection result maps to
// a routed, prefilled form (which tab, which host fields), and that an untrusted result cannot be
// connected until the user approves it (the cross-platform untrusted-settings gate).

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

/// <summary>Which setup tab a detection result routes to.</summary>
internal enum DetectTab
{
    Imap,
    Jmap,
    Microsoft,
    Google,
    /// <summary>An account used for its calendar and contacts alone, over CalDAV and CardDAV.</summary>
    Dav,
    /// <summary>A Nextcloud server's calendar and contacts, signed in to from its address alone.
    /// Only the manual form offers it; detection routes a Nextcloud server to <see cref="Dav"/>.</summary>
    Nextcloud,
}

/// <summary>
/// A routed, prefilled setup form derived from a detection result: whether to drop to the manual
/// tabs, which tab to show, the fields to prefill, whether the settings need explicit approval
/// (untrusted), and, for a manual fallback, why.
/// </summary>
internal sealed record DetectRoute(
    bool IsManual,
    DetectTab Tab,
    string Email,
    string ImapHost,
    string SmtpHost,
    string JmapServer,
    string CaldavUrl,
    bool NeedsApproval,
    MissReason? Reason,
    // How the detected IMAP/SMTP connections are secured, carried to connect so the engine dials
    // implicit TLS or STARTTLS to match. The manual/JMAP/Microsoft routes leave the implicit-TLS
    // default (the manual form offers implicit TLS only today).
    ConnectionSecurity ImapSecurity = ConnectionSecurity.ImplicitTls,
    ConnectionSecurity SmtpSecurity = ConnectionSecurity.ImplicitTls,
    // The issuer the provider's own autoconfig named, when it named one. Carried so the setup
    // form's pre-flight asks that server first rather than probing well-known paths for one the
    // provider has already pointed at (docs/mail-oauth.md rule 4).
    string? OauthIssuer = null,
    // What the found card offers the account for, and the calendar and address-book servers found
    // beside the route (docs/account-autodetect.md rule 8). Empty for a route the core offers no
    // choice on, and for the manual form.
    UseOffer? Uses = null,
    // The servers detection found, as the core words them for the found card, which names them
    // rather than offering them to edit. Empty on every route but IMAP.
    IReadOnlyList<DetectedServerRow>? Servers = null,
    // The calendar and contacts card's server is Nextcloud, whose own sign-in the card leads with
    // (docs/nextcloud-sign-in.md rule 2).
    bool NextcloudSignIn = false,
    // The calendar and contacts card is for servers found beside a JMAP account just added, whose
    // mail server is that account (`dav_setup_beside`).
    bool BesideAccount = false);

/// <summary>The line a calendar and contacts card opens with.</summary>
internal enum DavCardNote
{
    /// <summary>The manual form: what the account type is for.</summary>
    Manual,
    /// <summary>Detection found a calendar and contacts server and no mail server.</summary>
    Found,
    /// <summary>The servers found beside a JMAP account: what they add to it.</summary>
    Beside,
}

/// <summary>Pure routing + connect-gating for the detection flow (no WinUI types, so it's testable).</summary>
internal static class AccountDetectForm
{
    /// <summary>
    /// Maps a detection run onto a routed, prefilled form, with the uses its card offers. A domain
    /// with a calendar or address book and no mail server routes to the calendar-and-contacts card,
    /// signed in with <paramref name="email"/>.
    /// </summary>
    internal static DetectRoute Route(DetectedSetup setup, string email)
    {
        if (setup.CalendarAndContacts)
        {
            return new DetectRoute(
                IsManual: false, Tab: DetectTab.Dav, Email: email.Trim(),
                ImapHost: string.Empty, SmtpHost: string.Empty, JmapServer: string.Empty,
                CaldavUrl: setup.CaldavUrl ?? string.Empty, NeedsApproval: false, Reason: null,
                Uses: UseOffer.Of(setup), NextcloudSignIn: setup.NextcloudSignIn, BesideAccount: setup.BesideAccount);
        }
        return Route(setup.Recommendation) with { Uses = UseOffer.Of(setup) };
    }

    /// <summary>The line the calendar and contacts section opens with: the found card's, said as
    /// what it adds when it is for the servers beside a JMAP account, or the manual form's.</summary>
    internal static DavCardNote DavNote(bool detected, bool besideAccount) =>
        !detected ? DavCardNote.Manual : besideAccount ? DavCardNote.Beside : DavCardNote.Found;

    /// <summary>Maps a detection result onto a routed, prefilled form.</summary>
    internal static DetectRoute Route(SetupRecommendation recommendation) => recommendation switch
    {
        SetupRecommendation.Jmap jmap => new DetectRoute(
            IsManual: false, Tab: DetectTab.Jmap, Email: jmap.Email,
            ImapHost: string.Empty, SmtpHost: string.Empty, JmapServer: jmap.ServerUrl,
            CaldavUrl: string.Empty, NeedsApproval: !jmap.IsTrusted, Reason: null),

        // A discovered CalDAV endpoint prefills the calendar field (opt-out, the user can clear it);
        // calendar reuses the IMAP credentials at connect.
        SetupRecommendation.Imap imap => new DetectRoute(
            IsManual: false, Tab: DetectTab.Imap, Email: imap.Email,
            ImapHost: imap.ImapHost, SmtpHost: imap.SmtpHost ?? string.Empty, JmapServer: string.Empty,
            CaldavUrl: imap.CaldavUrl ?? string.Empty, NeedsApproval: !imap.IsTrusted, Reason: null,
            ImapSecurity: imap.ImapSecurity, SmtpSecurity: imap.SmtpSecurity,
            OauthIssuer: imap.OauthIssuer,
            Servers: imap.Outgoing is { } outgoing ? [imap.Incoming, outgoing] : [imap.Incoming]),

        SetupRecommendation.Microsoft microsoft => new DetectRoute(
            IsManual: false, Tab: DetectTab.Microsoft, Email: microsoft.Email,
            ImapHost: string.Empty, SmtpHost: string.Empty, JmapServer: string.Empty,
            CaldavUrl: string.Empty, NeedsApproval: false, Reason: null),

        // Like Microsoft, Google is a browser sign-in with nothing to prefill and no untrusted
        // gate; the Early Access confirmation is a separate, view-only gate on the sign-in button.
        SetupRecommendation.Google google => new DetectRoute(
            IsManual: false, Tab: DetectTab.Google, Email: google.Email,
            ImapHost: string.Empty, SmtpHost: string.Empty, JmapServer: string.Empty,
            CaldavUrl: string.Empty, NeedsApproval: false, Reason: null),

        SetupRecommendation.Manual manual => Manual(manual.Reason),

        _ => Manual(MissReason.NothingFound),
    };

    /// <summary>The tab an account type the core's manual form offers (<c>manual_setup_kinds</c>) is
    /// drawn as.</summary>
    internal static DetectTab Tab(ManualSetupKind kind) => kind switch
    {
        ManualSetupKind.Jmap => DetectTab.Jmap,
        ManualSetupKind.Microsoft => DetectTab.Microsoft,
        ManualSetupKind.Google => DetectTab.Google,
        ManualSetupKind.Nextcloud => DetectTab.Nextcloud,
        ManualSetupKind.Dav => DetectTab.Dav,
        _ => DetectTab.Imap,
    };

    /// <summary>One detected server as the found card names it: host, port and security.</summary>
    internal static string ServerLine(DetectedServerRow row) => $"{row.Hostname}:{row.Port} · {row.Security}";

    /// <summary>
    /// <see cref="ServerLine"/> as the card draws it in a line that wraps: two pieces, "host:port ·"
    /// and the security name, with the space between them the only place to break. A narrow card
    /// moves the security name to the next line whole rather than breaking "SSL/TLS" at the slash
    /// or cutting it off at the card's edge.
    /// </summary>
    internal static string WrappingServerLine(DetectedServerRow row) =>
        $"{row.Hostname}:{row.Port}{NoBreakSpace}· {Unbroken(row.Security)}";

    private const char NoBreakSpace = '\u00A0';

    // A word joiner between every two characters: no line break falls inside the text.
    private static string Unbroken(string text) => string.Join('\u2060', text.EnumerateRunes());

    /// <summary>
    /// Whether Connect is allowed for a detected result: the field requirements for the tab, plus
    /// the untrusted-approval gate (when the settings need approval, the user must have approved)
    /// and, when a connect was refused for a certificate, that certificate's acceptance
    /// (docs/certificate-exceptions.md). An IMAP password is required only while the field is on
    /// screen: on a server that refuses passwords it is not, and the sign-in is the action there.
    /// </summary>
    internal static bool CanConnect(
        DetectTab tab,
        bool needsApproval,
        bool approved,
        string imapHost,
        string email,
        string password,
        string jmapSecret,
        bool certificateRefused = false,
        bool certificateAccepted = false,
        bool passwordShown = true)
    {
        if (needsApproval && !approved)
        {
            return false;
        }
        if (certificateRefused && !certificateAccepted)
        {
            return false;
        }
        return tab switch
        {
            DetectTab.Jmap => JmapSetupForm.CanConnect(email, jmapSecret),
            DetectTab.Imap => !string.IsNullOrWhiteSpace(imapHost)
                && !string.IsNullOrWhiteSpace(email)
                && (!passwordShown || !string.IsNullOrEmpty(password)),
            // Which servers it needs is checked on Connect, where the empty one can be pointed at.
            DetectTab.Dav => !string.IsNullOrWhiteSpace(email) && !string.IsNullOrEmpty(password),
            _ => false,
        };
    }

    /// <summary>
    /// Whether this tab can act on a refused certificate at all. Only a standards account's stored
    /// config carries an exception, a calendar-and-contacts one included, so a refusal on any other
    /// route is reported and not offered: taking an answer and ignoring it is worse than not
    /// asking (docs/certificate-exceptions.md, Known gaps).
    /// </summary>
    internal static bool OffersCertificateException(DetectTab tab) => tab is DetectTab.Imap or DetectTab.Dav;

    private static DetectRoute Manual(MissReason reason) => new DetectRoute(
        IsManual: true, Tab: DetectTab.Imap, Email: string.Empty,
        ImapHost: string.Empty, SmtpHost: string.Empty, JmapServer: string.Empty,
        CaldavUrl: string.Empty, NeedsApproval: false, Reason: reason);
}
