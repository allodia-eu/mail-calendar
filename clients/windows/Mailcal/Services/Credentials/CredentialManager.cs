// What the credential store asks of the system: Credential Manager's calls and the lock around
// them, as interfaces, so Mailcal.Tests can stop, tear or refuse any one of them.
// docs/credential-record.md, section 3, is the contract of every file in this folder.

namespace Allodia.Mailcal.Services;

/// <summary>Credential Manager, one credential at a time. Every method throws
/// <see cref="CredentialStoreException"/> when the system refused; "there is none" is an answer,
/// never a refusal.</summary>
internal interface ICredentialManager
{
    /// <summary>The blob stored under <paramref name="target"/>, or null when there is none.</summary>
    byte[]? Read(string target);

    /// <summary>Stores <paramref name="blob"/> under <paramref name="target"/>, replacing what is there.</summary>
    void Write(string target, byte[] blob);

    /// <summary>Deletes <paramref name="target"/>. Deleting what is absent is a success.</summary>
    void Delete(string target);

    /// <summary>The target names that begin with <paramref name="prefix"/>.</summary>
    IReadOnlyList<string> List(string prefix);
}

/// <summary>The store lock: one operation at a time, across threads and processes.</summary>
internal interface ICredentialStoreLock
{
    /// <summary>Waits for the lock and holds it until the answer is disposed, on the same thread.</summary>
    IDisposable Enter();
}

/// <summary>An operation of the credential store did not happen. The message names no account and
/// no target: a target ends in an address and a host.</summary>
internal class CredentialStoreException(string message) : Exception(message);

/// <summary>An account's old entry could not be deleted, so it stays the account's value unless the
/// slots hold <paramref name="holdsReplacement"/>, the new one, as its copy.</summary>
internal sealed class OldEntryStaysException(string message, bool holdsReplacement) : CredentialStoreException(message)
{
    internal bool HoldsReplacement { get; } = holdsReplacement;
}
