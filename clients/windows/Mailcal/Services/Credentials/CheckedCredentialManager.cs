// Credential Manager can answer that a write or a delete was done when it was not, where several
// processes write at once, whichever app they are. A renewed sign-in would be lost without a word, and
// an entry that outlives its delete would be read again, so each change is read back.

namespace Allodia.Mailcal.Services;

/// <summary><paramref name="inner"/>, whose writes and deletes are done when they return.</summary>
internal sealed class CheckedCredentialManager(ICredentialManager inner) : ICredentialManager
{
    public byte[]? Read(string target) => inner.Read(target);

    public void Write(string target, byte[] blob)
    {
        inner.Write(target, blob);
        if (inner.Read(target) is not { } stored || !stored.AsSpan().SequenceEqual(blob))
        {
            throw new CredentialStoreException("a credential was reported as stored and is not");
        }
    }

    public void Delete(string target)
    {
        inner.Delete(target);
        if (inner.Read(target) is not null)
        {
            throw new CredentialStoreException("a credential was reported as deleted and is still there");
        }
    }

    public IReadOnlyList<string> List(string prefix) => inner.List(prefix);
}
