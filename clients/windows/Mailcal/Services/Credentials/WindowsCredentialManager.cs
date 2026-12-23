// The advapi32 Cred* calls, and nothing else.

using System.Runtime.InteropServices;

namespace Allodia.Mailcal.Services;

/// <summary>The signed-in user's Windows Credential Manager. <paramref name="userLabel"/> is the user name
/// its own window shows beside each credential.</summary>
internal sealed class WindowsCredentialManager(string userLabel) : ICredentialManager
{
    private const uint Generic = 1;
    private const uint PersistLocalMachine = 2;
    private const int NotFound = 1168;

    public byte[]? Read(string target)
    {
        if (!CredReadW(target, Generic, 0, out var handle))
        {
            return NoneOrThrow<byte[]>("CredRead");
        }
        try
        {
            var credential = Marshal.PtrToStructure<Credential>(handle);
            var blob = new byte[credential.CredentialBlobSize];
            if (blob.Length > 0)
            {
                Marshal.Copy(credential.CredentialBlob, blob, 0, blob.Length);
            }
            return blob;
        }
        finally
        {
            CredFree(handle);
        }
    }

    public void Write(string target, byte[] blob)
    {
        var bytes = Marshal.AllocHGlobal(blob.Length);
        var name = Marshal.StringToHGlobalUni(target);
        var user = Marshal.StringToHGlobalUni(userLabel);
        try
        {
            Marshal.Copy(blob, 0, bytes, blob.Length);
            var credential = new Credential
            {
                Type = Generic,
                TargetName = name,
                CredentialBlobSize = (uint)blob.Length,
                CredentialBlob = bytes,
                Persist = PersistLocalMachine,
                UserName = user,
            };
            if (!CredWriteW(ref credential, 0))
            {
                throw Refused("CredWrite", Marshal.GetLastPInvokeError());
            }
        }
        finally
        {
            Marshal.FreeHGlobal(bytes);
            Marshal.FreeHGlobal(name);
            Marshal.FreeHGlobal(user);
        }
    }

    public void Delete(string target)
    {
        if (!CredDeleteW(target, Generic, 0))
        {
            _ = NoneOrThrow<object>("CredDelete");
        }
    }

    public IReadOnlyList<string> List(string prefix)
    {
        if (!CredEnumerateW(prefix + "*", 0, out var count, out var list))
        {
            return NoneOrThrow<string[]>("CredEnumerate") ?? [];
        }
        try
        {
            var found = new List<string>((int)count);
            for (var index = 0; index < count; index++)
            {
                var credential = Marshal.PtrToStructure<Credential>(Marshal.ReadIntPtr(list, index * IntPtr.Size));
                if (credential.Type == Generic && Marshal.PtrToStringUni(credential.TargetName) is { } target
                    && target.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
                {
                    found.Add(target);
                }
            }
            return found;
        }
        finally
        {
            CredFree(list);
        }
    }

    // "There is none" is the one answer that is not a refusal.
    private static T? NoneOrThrow<T>(string call)
        where T : class
    {
        var error = Marshal.GetLastPInvokeError();
        return error == NotFound ? null : throw Refused(call, error);
    }

    private static CredentialStoreException Refused(string call, int error) => new($"{call} failed, error {error}");

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct Credential
    {
        public uint Flags;
        public uint Type;
        public IntPtr TargetName;
        public IntPtr Comment;
        public System.Runtime.InteropServices.ComTypes.FILETIME LastWritten;
        public uint CredentialBlobSize;
        public IntPtr CredentialBlob;
        public uint Persist;
        public uint AttributeCount;
        public IntPtr Attributes;
        public IntPtr TargetAlias;
        public IntPtr UserName;
    }

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CredReadW(string target, uint type, uint flags, out IntPtr credential);

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CredWriteW(ref Credential credential, uint flags);

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CredDeleteW(string target, uint type, uint flags);

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CredEnumerateW(string filter, uint flags, out uint count, out IntPtr credentials);

    [DllImport("advapi32.dll")]
    private static extern void CredFree(IntPtr buffer);
}
