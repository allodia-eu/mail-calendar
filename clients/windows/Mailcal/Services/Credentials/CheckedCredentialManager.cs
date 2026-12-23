// Credential Manager can answer that a write or a delete was done when it was not, where several
// processes write at once, whichever app they are. A renewed sign-in would be lost without a word, and
// an entry that outlives its delete would be read again, so each change is read back. A read that is
// refused says nothing about the change, so it is made once more; refused again, the change counts as
// refused although it may have been made.

namespace Allodia.Mailcal.Services;

/// <summary><paramref name="inner"/>, whose writes and deletes are done when they return. One that throws
/// was not done, or was and could not be read back.</summary>
internal sealed class CheckedCredentialManager(ICredentialManager inner) : ICredentialManager
{
    public byte[]? Read(string target) => inner.Read(target);

    public void Write(string target, byte[] blob)
    {
        inner.Write(target, blob);
        if (ReadBack(target) is not { } stored || !stored.AsSpan().SequenceEqual(blob))
        {
            throw new CredentialStoreException("a credential was reported as stored and is not");
        }
    }

    public void Delete(string target)
    {
        inner.Delete(target);
        if (ReadBack(target) is not null)
        {
            throw new CredentialStoreException("a credential was reported as deleted and is still there");
        }
    }

    private byte[]? ReadBack(string target)
    {
        try
        {
            return inner.Read(target);
        }
        catch (CredentialStoreException)
        {
            return inner.Read(target);
        }
    }

    public IReadOnlyList<string> List(string prefix) => inner.List(prefix);
}
