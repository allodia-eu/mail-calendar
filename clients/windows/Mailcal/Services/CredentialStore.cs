// Secure credential storage for Windows: every account's config (TOML, the password for IMAP, the
// refresh token for Microsoft 365) is kept in the Windows Credential Manager, the Windows
// counterpart of macOS's Keychain (KeychainHelper.swift) and Android's Keystore-sealed vault
// (SecureStore.kt).
//
// This file is the app's one store over the real system calls. What is written, and how a write
// survives a kill, is Credentials/CredentialVault.cs, under docs/credential-record.md.

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

/// <summary>Reads and writes the configured accounts in the Windows Credential Manager.</summary>
internal static class CredentialStore
{
    // The reading release and the writing one differ by this constant alone. It moves only once a
    // release that reads slots is the released version (docs/credential-record.md, section 4).
    private const CredentialRelease Release = CredentialRelease.Reading;

    // The production namespace, under which the developer's real accounts live. A debug harness run
    // swaps it once at startup (UseDevNamespace) so its adds, removes and token rotations land in an
    // isolated store. Every target and the lock's name derive from it.
    private const string ProdPrefix = Brand.AppId + ":";

    private static Lazy<CredentialVault> _vault = Under(ProdPrefix);

    /// <summary>What the name of every credential of this installation starts with.</summary>
    public static string Prefix { get; private set; } = ProdPrefix;

    /// <summary>
    /// Switches the store to an isolated, throwaway <em>dev</em> namespace for the rest of the
    /// process, keyed to the harness account's store subdir, so a <c>stalwart</c> (JMAP) run and a
    /// <c>stalwart-imap</c> run keep separate credentials, just as they keep separate engine stores.
    /// Call once at startup, before any read or write. Debug-only in practice, the only caller is
    /// under <c>#if DEBUG</c>.
    /// </summary>
    public static void UseDevNamespace(string tag)
    {
        Prefix = $"{ProdPrefix}{tag}:";
        _vault = Under(Prefix);
    }

    /// <summary>
    /// Every stored account's config TOML, in the order they were added (empty on first run). An
    /// account that cannot be read is an empty document, which the core leaves out and counts. Throws
    /// <see cref="CredentialStoreException"/> when the accounts could not be listed, or no mail account
    /// among them was given up, and <see cref="NewerAccountsException"/> when only a newer release of the
    /// app can read them. It can wait for another run of the app, so never on the UI thread.
    /// </summary>
    public static string[] Configs() => _vault.Value.Configs();

    /// <summary>Whether <paramref name="configs"/> hold no mail account: a first run, whatever the core
    /// keeps here for itself.</summary>
    public static bool HoldsNoMailAccount(string[] configs) =>
        CredentialVault.HoldsNoMailAccount(configs, MailcalBindingsMethods.IsReservedConfig);

    /// <summary>
    /// Stores <paramref name="config"/> for account <paramref name="id"/>, replacing what is stored for it.
    /// Returns whether it landed: the core decides what a refused write means, rolling an add back, or
    /// reporting a rotation it cannot recover from.
    /// </summary>
    public static bool Save(string id, string config) => Did("stored", id, () => _vault.Value.Save(id, config));

    /// <summary>
    /// Erases account <paramref name="id"/>. Returns whether nothing is stored for it any more; an id that
    /// was not there is a success, since that is already the desired end state. The account's runtime
    /// removal is the core's job (<c>AccountPageIntent.Remove</c>), which calls this itself.
    /// </summary>
    public static bool Remove(string id) => Did("erased", id, () => _vault.Value.Remove(id));

    private static bool Did(string what, string id, Action operation)
    {
        try
        {
            operation();
            return true;
        }
        catch (CredentialStoreException error)
        {
            Log.Error($"credential store: [{MailcalBindingsMethods.AccountLogHandle(id)}] could not be {what} ({error.Message})");
            return false;
        }
    }

    // Built at the first use, which is where opening the lock can fail and be said. A failure is not
    // kept, so the next operation tries again.
    private static Lazy<CredentialVault> Under(string prefix) => new(
        () => new CredentialVault(
            // The label is what the Credential Manager window shows, so it is the name the app calls
            // itself by rather than a second copy of it (docs/branding.md).
            new WindowsCredentialManager(L10n.AppTitle()),
            new CredentialStoreMutex(prefix),
            new CredentialConversions(
                ToRecord,
                ToConfig,
                MailcalBindingsMethods.AccountLogHandle,
                MailcalBindingsMethods.IsReservedId,
                MailcalBindingsMethods.IsReservedConfig,
                config => MailcalBindingsMethods.StoredAccountIsReadable(config) || MailcalBindingsMethods.IsReservedConfig(config)),
            Release,
            prefix),
        LazyThreadSafetyMode.PublicationOnly);

    private static byte[] ToRecord(string config, byte[]? current)
    {
        try
        {
            return MailcalBindingsMethods.CredentialRecordFromConfig(config, current);
        }
        catch (CredentialRecordException error)
        {
            throw new CredentialStoreException(error is CredentialRecordException.Newer
                ? "a newer release stored this account"
                : "the account's configuration cannot be stored");
        }
    }

    private static ConvertedRecord ToConfig(byte[] record) =>
        MailcalBindingsMethods.ConfigFromCredentialRecord(record) switch
        {
            StoredCredential.Config stored => new(stored.ConfigToml, IsNewer: false),
            StoredCredential.Newer => new(null, IsNewer: true),
            _ => default,
        };
}
