// The stored accounts over Credential Manager: which copy of an account is its value, and how one
// is written, migrated and erased so that a process killed at any point leaves a whole one.
// Listing and the two indexes are CredentialVault.Index.cs.

using System.Security.Cryptography;
using System.Text;

namespace Allodia.Mailcal.Services;

/// <summary>Which of the two releases a store acts as; docs/credential-record.md, section 4.</summary>
internal enum CredentialRelease
{
    /// <summary>Reads slots, and writes one only where an account already is in one.</summary>
    Reading,
    /// <summary>Moves every account into slots.</summary>
    Writing,
}

/// <summary>What the core's conversion made of a record: the account's document, or why there is none.</summary>
internal readonly record struct ConvertedRecord(string? Config, bool IsNewer);

/// <summary>What the store asks of the core. <see cref="ToRecord"/> takes the account's document and the
/// record stored now, and throws <see cref="CredentialStoreException"/> to refuse the write. The next two
/// know the core's own entries, which are not mail accounts, by their id and by their document, and the
/// last whether the core can read a document at all.</summary>
internal sealed record CredentialConversions(
    Func<string, byte[]?, byte[]> ToRecord,
    Func<byte[], ConvertedRecord> ToConfig,
    Func<string, string> LogHandle,
    Func<string, bool> IsReservedId,
    Func<string, bool> IsReservedConfig,
    Func<string, bool> IsReadable);

/// <summary>No mail account can be opened, because a newer release of the app stored one.</summary>
internal sealed class NewerAccountsException() : CredentialStoreException("a newer release stored these accounts");

/// <summary>Every account's stored credential, under one target prefix.</summary>
internal sealed partial class CredentialVault(
    ICredentialManager manager,
    ICredentialStoreLock storeLock,
    CredentialConversions core,
    CredentialRelease release,
    string prefix)
{
    // How often a migration starts over because the old entry changed under it. Only a release that
    // takes no lock can do that.
    private const int MigrationAttempts = 5;

    private readonly CredentialSlots _slots = new(new CheckedCredentialManager(manager));
    private readonly OldCredentialEntries _old = new(new CheckedCredentialManager(manager));

    private enum Place
    {
        Nothing,
        Slot,
        Damaged,
        Newer,
        /// <summary>The old entry is the value, whatever the slots hold.</summary>
        Old,
        /// <summary>The slots hold a copy of the old entry: a migration that has not finished.</summary>
        Copied,
    }

    /// <summary>Why an account's document is empty.</summary>
    private enum Unread
    {
        No,
        /// <summary>Credential Manager would not give it, and may the next time.</summary>
        Refused,
        Newer,
        /// <summary>What is stored is no account's document. A sign-in replaces it.</summary>
        Damaged,
    }

    private sealed record Account(Place Place, CredentialSlotsRead Slots, byte[]? Old);

    private string OldTarget(string id) => $"{prefix}account:{id}";

    private CredentialSlotNames SlotNames(string id) => new($"{prefix}record:", $":{id}");

    /// <summary>
    /// Every stored account's document, in the order they were added. One that is newer, damaged or
    /// unreadable is an empty document: the core leaves it out and says so, and what is stored stays.
    /// Throws when the accounts could not be listed, which is not the same as having none, and when no
    /// mail account could be read and one was refused, or is a newer release's: there is nothing to
    /// open, and account setup would be the wrong answer. Where they are damaged it is the right one.
    /// </summary>
    internal string[] Configs()
    {
        using var held = storeLock.Enter();
        var listing = List();
        if (listing.WithOldEntry.Count > 0)
        {
            IndexBeforeMigrating();
        }
        var ids = listing.Ids;
        var opened = ids.Select(OpenAtLaunch).ToArray();
        string[] configs = [.. opened.Select(account => account.Config)];
        if (HoldsNoMailAccount(configs, core.IsReservedConfig))
        {
            var why = ids.Zip(opened).Where(it => !core.IsReservedId(it.First)).Select(it => it.Second.Why).ToHashSet();
            if (why.Contains(Unread.Refused))
            {
                throw new CredentialStoreException("no stored mail account could be read");
            }
            if (why.Contains(Unread.Newer))
            {
                throw new NewerAccountsException();
            }
        }
        RepairIndexes();
        return configs;
    }

    /// <summary>
    /// Whether <paramref name="configs"/> hold no mail account, which is what a first run is. An empty
    /// document is an entry that could not be read, and with no mail account beside it
    /// <see cref="Configs"/> gives one only for an entry of the core's own.
    /// </summary>
    internal static bool HoldsNoMailAccount(IEnumerable<string> configs, Func<string, bool> isReservedConfig) =>
        configs.All(config => config.Length == 0 || isReservedConfig(config));

    /// <summary>Stores <paramref name="config"/> as account <paramref name="id"/>'s value, or throws with the
    /// earlier one whole, as far as <see cref="OldCredentialEntries.Write"/> can. Where Credential Manager
    /// refuses to read back what was written, it throws and either one may be the value.</summary>
    internal void Save(string id, string config)
    {
        using var held = storeLock.Enter();
        var account = Read(id);
        if (account is { Place: Place.Nothing, Slots.Current: { } erased })
        {
            _slots.FinishErase(SlotNames(id), erased);
            account = Read(id);
        }
        var isUnnamed = account.Place == Place.Old && !ReadOldIndex().Ids.Contains(id);
        if (isUnnamed)
        {
            // Named first: an account the index does not name and that a kill then damages would be taken
            // for an add that never finished.
            UpdateIndexes();
        }
        else if (account.Place == Place.Old)
        {
            IndexBeforeMigrating();
        }
        switch (account.Place)
        {
            case Place.Newer:
                throw new CredentialStoreException("a newer release stored this account");
            case Place.Copied:
            case Place.Old when release == CredentialRelease.Writing:
                SaveMigrating(id, account, config);
                break;
            case Place.Old:
            case Place.Nothing when release == CredentialRelease.Reading:
                _old.Write(OldTarget(id), Encoding.UTF8.GetBytes(config));
                break;
            default:
                SaveInSlot(id, account.Slots, config);
                break;
        }
        if (account.Place == Place.Nothing || isUnnamed)
        {
            UpdateIndexes();
        }
    }

    /// <summary>Erases account <paramref name="id"/>, or throws with its value whole. Where Credential
    /// Manager refuses to read back the delete, it throws and the value may be gone. Erasing what is absent is
    /// a success.</summary>
    internal void Remove(string id)
    {
        using var held = storeLock.Enter();
        var account = Read(id);
        switch (account.Place)
        {
            case Place.Newer:
                throw new CredentialStoreException("a newer release stored this account");
            case Place.Old:
                // The slots first: while the old entry is there it is the value, and once it is gone
                // nothing may be left for a reader to fall back on.
                _slots.DeleteBoth(SlotNames(id));
                DeleteOld(id);
                break;
            case Place.Copied:
                DeleteOld(id);
                _slots.Erase(SlotNames(id), account.Slots);
                break;
            default:
                _slots.Erase(SlotNames(id), account.Slots);
                DeleteOldRest(id);
                break;
        }
        UpdateIndexes();
    }

    private Account Read(string id)
    {
        var slots = _slots.Read(SlotNames(id));
        if (slots.State == CredentialSlotState.Newer)
        {
            return new(Place.Newer, slots, null);
        }
        if (_old.Read(OldTarget(id)) is { } old)
        {
            var copied = slots.Payload is not null
                && slots.Current!.Superseded.AsSpan().SequenceEqual(SHA256.HashData(old));
            return new(copied ? Place.Copied : Place.Old, slots, old);
        }
        return new(
            slots.State switch
            {
                CredentialSlotState.Stored => Place.Slot,
                CredentialSlotState.Damaged => Place.Damaged,
                _ => Place.Nothing,
            },
            slots,
            null);
    }

    // One account's document at launch, its migration finished or, in the writing release, made. An
    // account that does not migrate is read where it is and does not hold up the others.
    private (string Config, Unread Why) OpenAtLaunch(string id)
    {
        try
        {
            var account = Read(id);
            if (account.Place == Place.Copied || (account.Place == Place.Old && release == CredentialRelease.Writing))
            {
                try
                {
                    Migrate(id, account, replacement: null);
                }
                catch (CredentialStoreException error)
                {
                    Log.Warn($"credential store: [{core.LogHandle(id)}] stays in the old format for now ({error.Message})");
                }
                account = Read(id);
            }
            return Document(id, account);
        }
        catch (CredentialStoreException error)
        {
            Log.Error($"credential store: [{core.LogHandle(id)}] could not be read and is left out ({error.Message})");
            return (string.Empty, Unread.Refused);
        }
    }

    private (string Config, Unread Why) Document(string id, Account account)
    {
        var converted = account.Place == Place.Old ? new(Encoding.UTF8.GetString(account.Old!), IsNewer: false)
            : account.Slots.Payload is { } record ? core.ToConfig(record)
            : default;
        if (converted.Config is { } config && core.IsReadable(config))
        {
            return (config, Unread.No);
        }
        var isNewer = converted.IsNewer || account.Place == Place.Newer;
        var why = isNewer ? "a newer release stored it"
            : account.Place == Place.Damaged ? "what is stored is damaged"
            : "what is stored is not a credential";
        Log.Error($"credential store: [{core.LogHandle(id)}] is left out: {why}");
        return (string.Empty, isNewer ? Unread.Newer : Unread.Damaged);
    }

    private void SaveInSlot(string id, CredentialSlotsRead slots, string config) =>
        _slots.Write(SlotNames(id), core.ToRecord(config, slots.Payload), CredentialSlots.NoneSuperseded, slots);

    // The old entry goes before the new value is written: a release without slots would present the token
    // that value replaced. Where the entry cannot be deleted, it stays the value and takes the write.
    private void SaveMigrating(string id, Account account, string config)
    {
        bool stored;
        try
        {
            stored = Migrate(id, account, config);
        }
        catch (OldEntryStaysException error)
        {
            if (!error.HoldsReplacement)
            {
                Log.Warn($"credential store: [{core.LogHandle(id)}] stays in the old format for now ({error.Message})");
                _old.Write(OldTarget(id), Encoding.UTF8.GetBytes(config));
            }
            return;
        }
        if (!stored)
        {
            SaveInSlot(id, _slots.Read(SlotNames(id)), config);
        }
    }

    // Copies the old entry to the slots as it is, then deletes it. An entry the core cannot read is
    // not copied; `replacement`, when there is one, takes the copy's place, and the answer is whether
    // it did.
    private bool Migrate(string id, Account account, string? replacement)
    {
        for (var attempt = 0; attempt < MigrationAttempts; attempt++)
        {
            var holdsReplacement = false;
            if (account.Place == Place.Old)
            {
                var stored = account.Slots.Payload;
                byte[] record;
                try
                {
                    record = core.ToRecord(Encoding.UTF8.GetString(account.Old!), stored);
                }
                catch (CredentialStoreException) when (replacement is not null)
                {
                    record = core.ToRecord(replacement, stored);
                    holdsReplacement = true;
                }
                _slots.Write(SlotNames(id), record, SHA256.HashData(account.Old!), account.Slots);
            }
            if (_old.Read(OldTarget(id)) is { } again && again.AsSpan().SequenceEqual(account.Old))
            {
                try
                {
                    DeleteOld(id);
                }
                catch (CredentialStoreException error)
                {
                    throw new OldEntryStaysException(error.Message, holdsReplacement);
                }
                return holdsReplacement;
            }
            account = Read(id);
            if (account.Place is not (Place.Old or Place.Copied))
            {
                return holdsReplacement;
            }
        }
        throw new CredentialStoreException("the old entry kept changing");
    }

    // Chunk 0 is the commit. If it stays, so does every other chunk: what was left would be a
    // shortened entry that wins over the slots.
    private void DeleteOld(string id)
    {
        _old.DeleteFirst(OldTarget(id));
        DeleteOldRest(id);
    }

    private void DeleteOldRest(string id)
    {
        try
        {
            _old.DeleteRest(OldCredentialEntries.RestOf(OldTarget(id), OldChunks(OldNames(), ReadOldIndex().Ids)));
        }
        catch (CredentialStoreException error)
        {
            Log.Warn($"credential store: a deleted entry's last chunks could not be listed ({error.Message})");
        }
    }
}
