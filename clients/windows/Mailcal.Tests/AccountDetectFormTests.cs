// The email-first detection routing + connect-gating, as arithmetic, the WinUI-free half of the
// flow (AccountDetectForm), the Windows twin of Android's AccountSetupDetectTest and Apple's
// AccountSetupDetectTests. Two things are load-bearing: how a detection result maps to a routed,
// prefilled tab, and that an untrusted result cannot be connected until the user approves it.

using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class AccountDetectFormTests
{
    private static DetectedServerRow Row(string protocol, string host, ushort port) =>
        new(protocol, host, port, "SSL/TLS", "alice@example.com");

    private static SetupRecommendation Imap(
        bool trusted, bool withSmtp = true, string? caldavUrl = null,
        ConnectionSecurity security = ConnectionSecurity.ImplicitTls) =>
        new SetupRecommendation.Imap(
            "alice@example.com", "imap.example.com", withSmtp ? "smtp.example.com" : null,
            security, security,
            Row("IMAP", "imap.example.com", 993),
            withSmtp ? Row("SMTP", "smtp.example.com", 465) : null,
            caldavUrl,
            // No issuer: nothing here is testing what a provider named for itself.
            null,
            trusted, "https://autoconfig.example.com/mail/config-v1.1.xml");

    [Fact]
    public void Jmap_routes_to_a_prefilled_jmap_tab()
    {
        var route = AccountDetectForm.Route(new SetupRecommendation.Jmap(
            "alice@example.com", "https://example.com", true, "https://example.com/.well-known/jmap"));
        Assert.False(route.IsManual);
        Assert.Equal(DetectTab.Jmap, route.Tab);
        Assert.Equal("alice@example.com", route.Email);
        Assert.Equal("https://example.com", route.JmapServer);
        Assert.False(route.NeedsApproval);
    }

    [Fact]
    public void Imap_routes_to_a_prefilled_imap_tab_with_the_hosts()
    {
        var route = AccountDetectForm.Route(Imap(trusted: true));
        Assert.Equal(DetectTab.Imap, route.Tab);
        Assert.Equal("imap.example.com", route.ImapHost);
        Assert.Equal("smtp.example.com", route.SmtpHost);
    }

    [Fact]
    public void A_domain_with_a_calendar_and_no_mail_server_routes_to_the_calendar_and_contacts_card()
    {
        var setup = new DetectedSetup(
            new SetupRecommendation.Manual(MissReason.NothingFound),
            CalendarAndContacts: true,
            CaldavUrl: "https://dav.example.com/caldav",
            CarddavUrl: null,
            Choices: [new SetupChoice(AccountCapability.Calendar, true, true)]);
        var route = AccountDetectForm.Route(setup, " alice@example.com ");
        Assert.False(route.IsManual);
        Assert.Equal(DetectTab.Dav, route.Tab);
        // The address typed is the login, as on Linux's card.
        Assert.Equal("alice@example.com", route.Email);
        Assert.Equal("https://dav.example.com/caldav", route.Uses?.CaldavUrl);
        Assert.Single(route.Uses!.Choices);
        Assert.False(route.NextcloudSignIn);
    }

    [Fact]
    public void A_calendar_and_contacts_card_at_Nextcloud_leads_with_its_sign_in()
    {
        var setup = new DetectedSetup(
            new SetupRecommendation.Manual(MissReason.NothingFound),
            CalendarAndContacts: true,
            CaldavUrl: "https://cloud.example.com/remote.php/dav/",
            CarddavUrl: "https://cloud.example.com/remote.php/dav/",
            Choices: [new SetupChoice(AccountCapability.Calendar, true, true)],
            NextcloudSignIn: true);
        Assert.True(AccountDetectForm.Route(setup, "alice@example.com").NextcloudSignIn);
    }

    [Fact]
    public void TheCardBesideAJmapAccountSaysWhatItAddsAndNoOtherCardDoes()
    {
        var found = new DetectedSetup(
            new SetupRecommendation.Manual(MissReason.NothingFound),
            CalendarAndContacts: true,
            CaldavUrl: "https://dav.example.com/caldav",
            CarddavUrl: null,
            Choices: [new SetupChoice(AccountCapability.Calendar, true, true)]);
        var route = AccountDetectForm.Route(found, "alice@example.com");
        Assert.False(route.BesideAccount);
        Assert.Equal(DavCardNote.Found, AccountDetectForm.DavNote(detected: true, route.BesideAccount));

        // dav_setup_beside's card: its mail server is the JMAP account just added, so "no mail
        // server" would be untrue there.
        route = AccountDetectForm.Route(found with { BesideAccount = true }, "alice@example.com");
        Assert.True(route.BesideAccount);
        Assert.Equal(DavCardNote.Beside, AccountDetectForm.DavNote(detected: true, route.BesideAccount));

        // The manual form says what the account type is for, whichever card it was opened from.
        Assert.Equal(DavCardNote.Manual, AccountDetectForm.DavNote(detected: false, besideAccount: true));
        Assert.Equal(DavCardNote.Manual, AccountDetectForm.DavNote(detected: false, besideAccount: false));
    }

    [Fact]
    public void A_detected_route_carries_the_choices_its_card_offers()
    {
        var setup = new DetectedSetup(
            Imap(trusted: true), false, "https://dav.example.com", "https://book.example.com",
            [new SetupChoice(AccountCapability.Mail, true, true), new SetupChoice(AccountCapability.Contacts, true, true)]);
        var route = AccountDetectForm.Route(setup, "alice@example.com");
        Assert.Equal(DetectTab.Imap, route.Tab);
        Assert.Equal("imap.example.com", route.ImapHost);
        Assert.Equal(2, route.Uses?.Choices.Count);
        Assert.Equal("https://book.example.com", route.Uses?.CarddavUrl);
    }

    [Fact]
    public void Calendar_and_contacts_connect_needs_a_login_and_password()
    {
        Assert.False(AccountDetectForm.CanConnect(DetectTab.Dav, false, false, "", "", "pw", ""));
        Assert.False(AccountDetectForm.CanConnect(DetectTab.Dav, false, false, "", "alice", "", ""));
        // No mail server is needed: the account has no mailbox.
        Assert.True(AccountDetectForm.CanConnect(DetectTab.Dav, false, false, "", "alice", "pw", ""));
    }

    [Fact]
    public void An_untrusted_result_needs_approval()
    {
        Assert.True(AccountDetectForm.Route(Imap(trusted: false)).NeedsApproval);
    }

    [Fact]
    public void Imap_carries_the_detected_connection_security()
    {
        // Implicit TLS passes through; a STARTTLS detection routes STARTTLS so the engine dials it.
        var implicitRoute = AccountDetectForm.Route(Imap(trusted: true));
        Assert.Equal(ConnectionSecurity.ImplicitTls, implicitRoute.ImapSecurity);
        Assert.Equal(ConnectionSecurity.ImplicitTls, implicitRoute.SmtpSecurity);

        var starttlsRoute = AccountDetectForm.Route(Imap(trusted: true, security: ConnectionSecurity.StartTls));
        Assert.Equal(ConnectionSecurity.StartTls, starttlsRoute.ImapSecurity);
        Assert.Equal(ConnectionSecurity.StartTls, starttlsRoute.SmtpSecurity);
    }

    [Fact]
    public void A_discovered_caldav_endpoint_prefills_the_calendar_field()
    {
        var route = AccountDetectForm.Route(Imap(trusted: true, caldavUrl: "https://caldav.soverin.net/calendars"));
        Assert.Equal("https://caldav.soverin.net/calendars", route.CaldavUrl);
    }

    [Fact]
    public void No_caldav_leaves_the_calendar_field_empty()
    {
        Assert.Equal(string.Empty, AccountDetectForm.Route(Imap(trusted: true)).CaldavUrl);
    }

    [Fact]
    public void Microsoft_routes_to_the_microsoft_tab()
    {
        var route = AccountDetectForm.Route(new SetupRecommendation.Microsoft("alice@example.com"));
        Assert.Equal(DetectTab.Microsoft, route.Tab);
        Assert.False(route.IsManual);
    }

    [Fact]
    public void A_manual_result_carries_its_reason()
    {
        var route = AccountDetectForm.Route(new SetupRecommendation.Manual(MissReason.OauthOnlyProvider));
        Assert.True(route.IsManual);
        Assert.Equal(MissReason.OauthOnlyProvider, route.Reason);
    }

    [Fact]
    public void Untrusted_settings_cannot_connect_without_approval()
    {
        // IMAP with a password, but the result is untrusted: Connect stays disabled until approved.
        Assert.False(AccountDetectForm.CanConnect(
            DetectTab.Imap, needsApproval: true, approved: false,
            "imap.example.com", "alice@example.com", "secret", ""));
        Assert.True(AccountDetectForm.CanConnect(
            DetectTab.Imap, needsApproval: true, approved: true,
            "imap.example.com", "alice@example.com", "secret", ""));
    }

    [Fact]
    public void A_refused_certificate_cannot_connect_until_it_is_accepted()
    {
        // The fields are complete and the settings are trusted, but the last connect was refused
        // for a certificate: Connect stays closed until that certificate is accepted
        // (docs/certificate-exceptions.md).
        Assert.False(AccountDetectForm.CanConnect(
            DetectTab.Imap, needsApproval: false, approved: false,
            "imap.example.com", "alice@example.com", "secret", "",
            certificateRefused: true, certificateAccepted: false));
        Assert.True(AccountDetectForm.CanConnect(
            DetectTab.Imap, needsApproval: false, approved: false,
            "imap.example.com", "alice@example.com", "secret", "",
            certificateRefused: true, certificateAccepted: true));
    }

    [Fact]
    public void Accepting_a_certificate_does_not_approve_untrusted_settings()
    {
        // The two gates are independent; answering one does not answer the other.
        Assert.False(AccountDetectForm.CanConnect(
            DetectTab.Imap, needsApproval: true, approved: false,
            "imap.example.com", "alice@example.com", "secret", "",
            certificateRefused: true, certificateAccepted: true));
    }

    [Fact]
    public void Only_a_standards_route_offers_to_accept_a_certificate()
    {
        // A JMAP account's stored config carries no exception, so a refusal there is reported and
        // not offered (docs/certificate-exceptions.md, Known gaps). A calendar-and-contacts
        // account's does: its server is as likely to be self-signed as a mailbox's.
        Assert.True(AccountDetectForm.OffersCertificateException(DetectTab.Imap));
        Assert.True(AccountDetectForm.OffersCertificateException(DetectTab.Dav));
        Assert.False(AccountDetectForm.OffersCertificateException(DetectTab.Jmap));
        Assert.False(AccountDetectForm.OffersCertificateException(DetectTab.Microsoft));
        Assert.False(AccountDetectForm.OffersCertificateException(DetectTab.Google));
    }

    [Fact]
    public void Imap_connect_needs_a_host_email_and_password()
    {
        Assert.False(AccountDetectForm.CanConnect(
            DetectTab.Imap, needsApproval: false, approved: false,
            "imap.example.com", "alice@example.com", "", ""));
        Assert.True(AccountDetectForm.CanConnect(
            DetectTab.Imap, needsApproval: false, approved: false,
            "imap.example.com", "alice@example.com", "secret", ""));
    }

    [Fact]
    public void Jmap_connect_needs_a_secret()
    {
        Assert.False(AccountDetectForm.CanConnect(
            DetectTab.Jmap, needsApproval: false, approved: false,
            "", "alice@example.com", "", ""));
        // One secret field: an API token gates Connect exactly as a password does.
        Assert.True(AccountDetectForm.CanConnect(
            DetectTab.Jmap, needsApproval: false, approved: false,
            "", "alice@example.com", "", "tok_123"));
    }

    [Fact]
    public void An_issuer_a_provider_named_for_itself_reaches_the_setup_form()
    {
        // Detection is where the autoconfig document is read; the setup form's pre-flight is where
        // the issuer is used. Dropped in between, the well-known probe runs for a provider that
        // already told us the answer, and a provider whose authorization server lives on another
        // domain is never offered sign-in at all.
        var route = AccountDetectForm.Route(new SetupRecommendation.Imap(
            "alice@example.com", "imap.example.com", null,
            ConnectionSecurity.ImplicitTls, ConnectionSecurity.ImplicitTls,
            Row("IMAP", "imap.example.com", 993), null, null,
            "https://login.example.com",
            true, "https://autoconfig.example.com/mail/config-v1.1.xml"));

        Assert.Equal("https://login.example.com", route.OauthIssuer);
    }

    [Fact]
    public void AServerLineBreaksOnlyBeforeTheSecurityNameWhichStaysWhole()
    {
        var server = AccountDetectForm.Route(Imap(trusted: true)).Servers![0];
        var drawn = AccountDetectForm.WrappingServerLine(server);

        // The same words as the line read aloud, held together where a break must not fall.
        Assert.Equal(AccountDetectForm.ServerLine(server), drawn.Replace("\u2060", "", StringComparison.Ordinal).Replace('\u00A0', ' '));
        // One ordinary space, so one place to break: "host:port ·" and the security name.
        Assert.Equal(["imap.example.com:993\u00A0·", "S\u2060S\u2060L\u2060/\u2060T\u2060L\u2060S"], drawn.Split(' '));
    }

    [Fact]
    public void TheFoundCardNamesTheServersDetectionFoundRatherThanOfferingThemToEdit()
    {
        var both = AccountDetectForm.Route(Imap(trusted: true));
        Assert.Equal(["IMAP", "SMTP"], both.Servers!.Select(s => s.Protocol));
        Assert.Equal("imap.example.com:993 · SSL/TLS", AccountDetectForm.ServerLine(both.Servers![0]));

        // No submission server found: the card names the one it has.
        var incomingOnly = AccountDetectForm.Route(Imap(trusted: true, withSmtp: false));
        Assert.Equal(["IMAP"], incomingOnly.Servers!.Select(s => s.Protocol));

        // The manual form types its servers, so it has none to name.
        Assert.Null(AccountDetectForm.Route(new SetupRecommendation.Manual(MissReason.NothingFound)).Servers);
    }

    [Fact]
    public void AnImapPasswordIsRequiredOnlyWhileItsFieldIsOnScreen()
    {
        // A server that refuses passwords draws no field, and the sign-in is the action there.
        Assert.False(AccountDetectForm.CanConnect(
            DetectTab.Imap, false, false, "imap.example.com", "a@example.com", "", ""));
        Assert.True(AccountDetectForm.CanConnect(
            DetectTab.Imap, false, false, "imap.example.com", "a@example.com", "", "",
            passwordShown: false));
    }
}
