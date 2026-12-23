// The debug-only harness-account resolution, split out of MailboxModel.Accounts.cs to keep that
// file under the 500-line limit and to gather all MAILCAL_DEV_ACCOUNT logic in one place. Every
// member here is compiled out of a release build (the whole file is under #if DEBUG), so a shipped
// binary carries no canned credentials and no dev-store path.

using System.Threading.Tasks;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

#if DEBUG
public sealed partial class MailboxModel
{
    /// <summary>The accounts a dev launch injects, the store subdirectory they live in, and
    /// whether what earlier sessions stored in that namespace is connected beside them.</summary>
    private sealed record DevAccount(string[] Configs, string StoreSubdir, bool ReadsStored = true);

    /// <summary>
    /// The accounts to connect at startup, <paramref name="dev"/> being the harness mode this launch is
    /// in, or <c>null</c> for the stored real ones. For a harness dev account (<c>stalwart</c> /
    /// <c>stalwart-imap</c>) this ALSO switches the credential store to an isolated dev namespace
    /// (<see cref="CredentialStore.UseDevNamespace"/>), so an account added or removed through the
    /// setup form during a harness run persists in a throwaway store and never touches, or reorders the
    /// index of, the developer's real accounts. The canned harness account is injected fresh each
    /// launch (never persisted); anything added through the form is stored under its real id in the dev
    /// namespace, so it persists across dev relaunches and Remove deletes it, production behaviour,
    /// sandboxed. Throws when the stored ones cannot be listed, so the caller takes the engine store's
    /// subdirectory from <paramref name="dev"/> first: a launch that lost it would open the developer's
    /// real mail.
    /// </summary>
    private static string[] StartupConfigs(DevAccount? dev)
    {
        if (dev is null)
        {
            return CredentialStore.Configs();
        }
        CredentialStore.UseDevNamespace(dev.StoreSubdir);
        if (CredentialStoreSink.FakesUnlisted())
        {
            throw new CredentialStoreException("refused for the UI suite");
        }
        // Canned harness account first (always injected), then whatever a previous dev session left
        // in the isolated dev namespace: an account added through the form, and the entries the core
        // keeps there itself (the Allodia account a sign-in stores, the own AI endpoint's key), which
        // are not mail accounts at all, and which the core takes back out before anything reads
        // them as one. Reading the store here is what keeps both; Apple does the
        // same, and Android carries only the second because its store is not namespaced per dev
        // account. Re-adding the canned account itself through the form is the one case that would
        // duplicate it, a non-issue for a throwaway harness store, and cleared by wiping the dev
        // namespace.
        return dev.ReadsStored ? [.. dev.Configs, .. CredentialStore.Configs()] : dev.Configs;
    }

    /// <summary>
    /// The canned IMAP account config injected for <c>MAILCAL_DEV_ACCOUNT=stalwart-imap</c>. IMAP
    /// exercises the full mail-action surface (mark-read/flag, archive, delete, move) plus IDLE
    /// push, unlike the JMAP config. Hand-written rather than built through the shared config
    /// builder (as the JMAP config is): the harness dials the implicit-TLS IMAP by IP
    /// (<c>127.0.0.1:12993</c>) but must present <c>server_name = localhost</c>, the only SAN on
    /// Stalwart's self-signed cert, and the builder always derives <c>server_name</c> from the
    /// dialed host with no override (adding one purely for the harness would be the sort of
    /// test-server knob <c>AGENTS.md</c> forbids). The debug-only TLS policy adds that cert as a
    /// custom root from <c>MAILCAL_EXTRA_CA</c>, which <c>build-and-run.ps1</c> asserts is readable.
    /// </summary>
    /// <summary>
    /// The harness over IMAP, with the SMTP and CalDAV halves the invitation path needs.
    /// </summary>
    /// <remarks>
    /// <para>
    /// This mode used to be IMAP alone, which made it the one dev account that could not exercise
    /// the shape it most resembles: mail in a mailbox beside a calendar on a different server,
    /// which is what every IMAP+CalDAV provider is and what meeting invitations break on. With no
    /// SMTP the account cannot send a reply, and with no CalDAV it has nothing to answer *on*,
    /// so the invitation card correctly said the account could not answer, and no amount of
    /// testing here would ever have reached the code under test.
    /// </para>
    /// <para>
    /// Loopback throwaway credentials, debug builds only, in their own store and credential
    /// namespace, the same guarantees as the IMAP half above.
    /// </para>
    /// </remarks>
    private const string StalwartDevImapToml = """
        [imap]
        addr = "127.0.0.1:12993"
        server_name = "localhost"
        username = "alice@test.local"
        password = "harness-alice-pw"
        managesieve = "127.0.0.1:12190"

        [smtp]
        addr = "127.0.0.1:12587"
        server_name = "localhost"
        security = "starttls"

        [caldav]
        base_url = "http://127.0.0.1:28080"
        username = "alice@test.local"
        password = "harness-alice-pw"
        """;

    /// <summary>
    /// <c>stalwart-linked</c>: alice's mailbox used for mail alone, and alice's and bob's calendar
    /// and contacts as accounts without a mailbox, the same three Linux boots for that mode.
    /// </summary>
    private static readonly string[] StalwartDevLinkedTomls =
    [
        """
        capabilities = ["mail"]

        [imap]
        addr = "127.0.0.1:12993"
        server_name = "localhost"
        username = "alice@test.local"
        password = "harness-alice-pw"

        [smtp]
        addr = "127.0.0.1:12587"
        server_name = "localhost"
        security = "starttls"
        """,
        """
        [caldav]
        base_url = "http://127.0.0.1:28080"
        username = "alice@test.local"
        password = "harness-alice-pw"
        """,
        """
        [caldav]
        base_url = "http://127.0.0.1:28080"
        username = "bob@test.local"
        password = "harness-bob-pw"
        """,
    ];

    /// <summary>
    /// One harness JMAP account config, built through the shared config builder, the same FFI the
    /// real setup form uses (<c>AccountConfigToml</c>'s JMAP counterpart), so this canned fixture
    /// can't silently drift from the <c>[jmap]</c> schema. Loopback-only throwaway credentials,
    /// never a real account; the explicit <c>http://</c> is preserved for this local fixture. The
    /// inputs are constant and valid, so the builder never throws.
    /// </summary>
    private static string StalwartDevJmapToml(
        string email = "alice@test.local",
        string password = "harness-alice-pw") =>
        MailcalBindingsMethods.JmapAccountConfigToml(new JmapSetup(
            Email: email,
            ServerUrl: "http://127.0.0.1:28080",
            Password: password));

    /// <summary>
    /// Dev/verification only: when <c>MAILCAL_DEV_ACCOUNT</c> names a harness mode, boot against
    /// the local seeded Stalwart harness (<c>docker/stalwart</c>) by injecting a canned config,
    /// bypassing the setup form, so a developer, or an automated debug run, targets the throwaway
    /// loopback mailbox instead of personal accounts. <c>stalwart</c> connects over JMAP (plaintext
    /// <c>127.0.0.1:28080</c>, no push); <c>stalwart-multi</c> the same over TWO accounts;
    /// <c>stalwart-imap</c> over implicit-TLS IMAP, which adds mail actions and IDLE push. Each gets
    /// its own engine store AND its own credential namespace, so none mixes with real accounts nor
    /// with the others. Returns <c>null</c> for <c>personal</c>/unset, so the stored accounts are
    /// used. Every connection is made by the Rust core, so no platform HTTP policy applies.
    /// Compiled only into debug builds.
    /// </summary>
    /// <summary>Whether this run is connected to the local Stalwart harness rather than to stored
    /// accounts, the condition under which a send outside <c>test.local</c> is refused
    /// (<see cref="HarnessRecipientGate"/>). Always false in a release build, where the dev-account
    /// switch is compiled out entirely.</summary>
    internal static bool IsHarnessDevAccount
    {
#if DEBUG
        get => (Environment.GetEnvironmentVariable("MAILCAL_DEV_ACCOUNT")?.Trim().ToLowerInvariant()
            ?? string.Empty).StartsWith("stalwart", StringComparison.Ordinal);
#else
        get => false;
#endif
    }

    private static DevAccount? ResolveDevAccount()
    {
        var raw = Environment.GetEnvironmentVariable("MAILCAL_DEV_ACCOUNT")?.Trim().ToLowerInvariant();
        switch (raw)
        {
            case null or "" or "personal":
                return null;
            case "stalwart":
                Log.Info("MAILCAL_DEV_ACCOUNT=stalwart, connecting the local harness over JMAP");
                return new DevAccount([StalwartDevJmapToml()], AppPaths.DevStoreSubdir(raw)!);
            case "stalwart-multi":
                // Two harness accounts at once. It exists for CONTACTS: the engine merges people
                // across accounts on a shared address, and a single-account boot cannot show that,
                // the seeded `shared-*` card is filed in alice's book AND bob's precisely so this
                // mode renders it as one row marked "In 2 accounts".
                Log.Info("MAILCAL_DEV_ACCOUNT=stalwart-multi, connecting the local harness over JMAP as two accounts (alice + bob)");
                return new DevAccount(
                    [
                        StalwartDevJmapToml(),
                        StalwartDevJmapToml("bob@test.local", "harness-bob-pw"),
                    ],
                    AppPaths.DevStoreSubdir(raw)!);
            case "stalwart-imap":
                Log.Info("MAILCAL_DEV_ACCOUNT=stalwart-imap, connecting the local harness over IMAP (mail actions + IDLE)");
                return new DevAccount([StalwartDevImapToml], AppPaths.DevStoreSubdir(raw)!);
            case "stalwart-linked":
                // Alice's mailbox for mail alone, beside alice's and bob's calendar and contacts as
                // accounts of their own: what linking accounts is verified against
                // (docs/accounts.md rule 12). Alice's calendar server schedules as her address, so
                // it is suggested for her mailbox; bob's is offered and not suggested. The stored
                // namespace is not read, as on Linux: a link or a use changed here is stored under
                // a canned account's own id, and reading it back beside the canned copy would
                // connect that account twice. Every launch starts with nothing linked.
                Log.Info("MAILCAL_DEV_ACCOUNT=stalwart-linked, connecting alice's mailbox beside alice's and bob's calendar and contacts");
                return new DevAccount(StalwartDevLinkedTomls, AppPaths.DevStoreSubdir(raw)!, ReadsStored: false);
            case "first-run":
                // Injects nothing. The namespace starts empty, so the app opens on the screens a
                // person sees once; anything added through the form persists there and is wiped
                // with the directory.
                Log.Info("MAILCAL_DEV_ACCOUNT=first-run, an empty namespace: the first-account screen");
                return new DevAccount([], AppPaths.DevStoreSubdir(raw)!);
            default:
                // A dev mode this client does not know. Fall back to the stored accounts, but say so
                // loudly rather than silently connecting the developer's real accounts as if the
                // switch were ignored. 'demo' never reaches here: Start boots it before asking.
                Log.Warn($"MAILCAL_DEV_ACCOUNT='{raw}' is not supported on Windows; using stored accounts. Use 'demo' (the in-memory demo account), 'stalwart' (JMAP), 'stalwart-multi' (two JMAP accounts), 'stalwart-imap' (IMAP), 'stalwart-linked' (a mailbox beside two calendar and contacts accounts) or 'first-run' (an empty namespace) here.");
                return null;
        }
    }

    /// <summary>
    /// Gives each harness account the name the harness server already holds for it, which is what
    /// the step after a connect would have asked for (<c>docs/sending.md</c>).
    /// </summary>
    /// <remarks>
    /// The canned account is injected as a stored config and never goes through the setup form, so
    /// nothing ever asks, and every harness run would otherwise send as a bare address and show an
    /// empty field on its Settings card. This is the step's two calls without the dialog.
    /// <para>
    /// Only where the name is still empty, which <c>SuggestedSenderName</c> already decides: it
    /// answers the stored name when there is one, so a name typed during a dev session survives the
    /// next launch rather than being overwritten by the server's.
    /// </para>
    /// <para>
    /// Harness accounts only. On a launch against the developer's real accounts this does nothing:
    /// pulling a provider's copy into an account nobody asked about is exactly what
    /// <c>docs/sending.md</c> keeps out of the product, and a dev convenience may not smuggle it in.
    /// </para>
    /// </remarks>
    private static async Task SeedHarnessSenderNamesAsync(MailcalApp app)
    {
        if (!IsHarnessDevAccount)
        {
            return;
        }
        // Off the UI thread: SuggestedSenderName talks to the provider.
        await Task.Run(() =>
        {
            foreach (var account in app.SyncSettings().Accounts)
            {
                if (!string.IsNullOrEmpty(account.SenderName))
                {
                    continue;
                }
                var suggestion = app.SuggestedSenderName(account.AccountId);
                if (string.IsNullOrEmpty(suggestion))
                {
                    continue;
                }
                app.SetAccountSenderName(account.AccountId, suggestion);
                Log.Info("harness: seeded a sender name from the provider");
            }
        });
    }
}
#endif
