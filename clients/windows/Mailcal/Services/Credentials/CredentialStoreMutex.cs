// The store lock as a named mutex. A lock inside the process is not enough: the Store package and
// the direct one can be installed together and share these credentials (docs/windows-channels.md).

using System.Runtime.Versioning;
using System.Security.AccessControl;
using System.Security.Principal;

namespace Allodia.Mailcal.Services;

/// <summary>One lock per user and target prefix, over every process that opens it.</summary>
[SupportedOSPlatform("windows")]
internal sealed class CredentialStoreMutex : ICredentialStoreLock
{
    private static readonly TimeSpan DefaultWait = TimeSpan.FromSeconds(10);

    private readonly Mutex _mutex;
    private readonly TimeSpan _wait;

    internal CredentialStoreMutex(string prefix, TimeSpan? wait = null)
    {
        _wait = wait ?? DefaultWait;
        try
        {
            using var identity = WindowsIdentity.GetCurrent();
            var user = identity.User ?? throw new CredentialStoreException("the signed-in user has no identifier");
            // By default a mutex an elevated run creates refuses the same user's normal one.
            var access = new MutexSecurity();
            access.AddAccessRule(new MutexAccessRule(user, MutexRights.FullControl, AccessControlType.Allow));
            _mutex = MutexAcl.Create(initiallyOwned: false, $@"Global\{prefix}credentials:{user.Value}", out _, access);
        }
        catch (Exception error) when (error is UnauthorizedAccessException or IOException or WaitHandleCannotBeOpenedException)
        {
            throw new CredentialStoreException($"the store lock could not be opened ({error.GetType().Name})");
        }
    }

    public IDisposable Enter()
    {
        try
        {
            if (!_mutex.WaitOne(_wait))
            {
                throw new CredentialStoreException($"another run of the app has held the store for {_wait.TotalSeconds:0} seconds");
            }
        }
        catch (AbandonedMutexException)
        {
            // Its owner was killed, and it is ours now. The reading rules cover what that left.
        }
        return new Held(_mutex);
    }

    private sealed class Held(Mutex mutex) : IDisposable
    {
        public void Dispose() => mutex.ReleaseMutex();
    }
}
