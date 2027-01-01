// The accounts a dev namespace keeps in Credential Manager, planted in the format without slots,
// which every release of the app reads (docs/credential-record.md): an index credential holding the
// ordered ids as JSON, and one credential per account holding its config. A launch moves what the core
// can read into slots, so what the app stored is read from there. Only what a suite needs, and only in
// a `dev` namespace, so the developer's own accounts are out of its reach.

using System.Buffers.Binary;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Allodia.Mailcal.UiTests.Driver;

internal static class StoredAccounts
{
    private const uint CredTypeGeneric = 1;
    private const uint CredPersistLocalMachine = 2;
    private const int MostChunks = 64;
    private const int ErrorNotFound = 1168;

    // A slot's chunk (docs/credential-record.md, section 3): its header, and where the header says how
    // recent the slot is.
    private const int SlotHeaderBytes = 84;
    private const int SlotSequenceOffset = 8;

    // What a suite stores by hand to be no account of anyone's, and an account of the harness: one of its
    // people, on a server of this machine.
    private static readonly Regex Seeded = new(
        @"^(ui-suite-.*|[^@]+@test\.local@([a-z]+:)?(127\.0\.0\.1|localhost)(:\d+)?)$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

    private static readonly Regex Entry = new(
        @"^(account:(?<id>.+?)(:\d{1,2})?|record:[ab]:\d+:(?<id>.+))$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

    /// <summary>The ids stored in <paramref name="space"/> that no suite put there: a sign-in made by hand,
    /// which a launch would present to a server outside this machine.</summary>
    internal static IReadOnlyList<string> Strangers(string space)
    {
        var stem = Target(space, string.Empty);
        return [.. Targets(stem)
            .Select(target => target[stem.Length..])
            .Where(name => Entry.IsMatch(name) && !IsSeeded(name))
            .Select(name => Entry.Match(name).Groups["id"].Value)
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .Order(StringComparer.Ordinal)];
    }

    // An id can end as a chunk's number does, so an old entry is read both ways.
    private static bool IsSeeded(string name) =>
        Seeded.IsMatch(Entry.Match(name).Groups["id"].Value)
        || (name.StartsWith("account:", StringComparison.OrdinalIgnoreCase) && Seeded.IsMatch(name["account:".Length..]));

    /// <summary>Adds <paramref name="id"/> holding <paramref name="config"/> to the end of
    /// <paramref name="space"/>'s index.</summary>
    internal static void Plant(string space, string id, string config)
    {
        var ids = Index(space);
        Write(Target(space, $"account:{id}"), config);
        if (!ids.Contains(id))
        {
            ids.Add(id);
            Write(Target(space, "account-index"), JsonSerializer.Serialize(ids));
        }
    }

    /// <summary>Adds <paramref name="id"/> as a value in the slot layout after this one, as a newer
    /// release would store it.</summary>
    internal static void PlantNewer(string space, string id) => Write(Target(space, $"record:a:0:{id}"), "CRS2");

    /// <summary>Adds <paramref name="id"/> as a value of which only the start of slot b is left.</summary>
    internal static void PlantDamaged(string space, string id) => Write(Target(space, $"record:b:0:{id}"), "CRS1");

    /// <summary>Whether anything is stored for <paramref name="id"/>.</summary>
    internal static bool Holds(string space, string id) => Stored(space, id) is not null;

    /// <summary>What is stored for <paramref name="id"/>, when it fits in one credential, or <c>null</c>:
    /// the config <see cref="Plant"/> wrote, or the record a launch made of it.</summary>
    internal static string? Stored(string space, string id) =>
        Read(Target(space, $"account:{id}"))
        ?? new[] { 'a', 'b' }
            .Select(slot => ReadBytes(Target(space, $"record:{slot}:0:{id}")))
            .OfType<byte[]>()
            .Where(blob => blob.Length > SlotHeaderBytes)
            .OrderByDescending(blob => BinaryPrimitives.ReadUInt64BigEndian(blob.AsSpan(SlotSequenceOffset)))
            .Select(blob => Encoding.UTF8.GetString(blob.AsSpan(SlotHeaderBytes)))
            .FirstOrDefault();

    /// <summary>Takes <paramref name="id"/> out of <paramref name="space"/> again, from the slots the app
    /// may have moved it to as well. Safe when it is not there.</summary>
    internal static void Remove(string space, string id)
    {
        CredDeleteW(Target(space, $"account:{id}"), CredTypeGeneric, 0);
        for (var chunk = MostChunks - 1; chunk >= 0; chunk--)
        {
            CredDeleteW(Target(space, $"account:{id}:{chunk}"), CredTypeGeneric, 0);
            CredDeleteW(Target(space, $"record:a:{chunk}:{id}"), CredTypeGeneric, 0);
            CredDeleteW(Target(space, $"record:b:{chunk}:{id}"), CredTypeGeneric, 0);
        }
        var ids = Index(space);
        if (ids.Remove(id))
        {
            Write(Target(space, "account-index"), JsonSerializer.Serialize(ids));
        }
    }

    private static string Target(string space, string name)
    {
        if (!space.StartsWith("dev", StringComparison.Ordinal))
        {
            throw new ArgumentException($"only a dev namespace is staged, not {space}", nameof(space));
        }
        return $"{Brand.AppId}:{space}:{name}";
    }

    private static List<string> Index(string space) =>
        Read(Target(space, "account-index")) is { } json
            ? JsonSerializer.Deserialize<List<string>>(json) ?? []
            : [];

    private static List<string> Targets(string stem)
    {
        if (!CredEnumerateW(stem + "*", 0, out var count, out var list))
        {
            var error = Marshal.GetLastWin32Error();
            return error == ErrorNotFound ? [] : throw new InvalidOperationException($"the credentials under {stem} could not be listed ({error})");
        }
        try
        {
            return [.. Enumerable.Range(0, (int)count)
                .Select(at => Marshal.PtrToStructure<Credential>(Marshal.ReadIntPtr(list, at * IntPtr.Size)).TargetName)
                .Select(name => Marshal.PtrToStringUni(name) ?? string.Empty)
                .Where(target => target.StartsWith(stem, StringComparison.OrdinalIgnoreCase))];
        }
        finally
        {
            CredFree(list);
        }
    }

    private static string? Read(string target) => ReadBytes(target) is { } bytes ? Encoding.UTF8.GetString(bytes) : null;

    private static byte[]? ReadBytes(string target)
    {
        if (!CredReadW(target, CredTypeGeneric, 0, out var handle))
        {
            return null;
        }
        try
        {
            var credential = Marshal.PtrToStructure<Credential>(handle);
            var bytes = new byte[credential.CredentialBlobSize];
            Marshal.Copy(credential.CredentialBlob, bytes, 0, bytes.Length);
            return bytes;
        }
        finally
        {
            CredFree(handle);
        }
    }

    private static void Write(string target, string value)
    {
        var bytes = Encoding.UTF8.GetBytes(value);
        var blob = Marshal.AllocHGlobal(bytes.Length);
        var name = Marshal.StringToHGlobalUni(target);
        var user = Marshal.StringToHGlobalUni("ui-suite");
        try
        {
            Marshal.Copy(bytes, 0, blob, bytes.Length);
            var credential = new Credential
            {
                Type = CredTypeGeneric,
                TargetName = name,
                CredentialBlobSize = (uint)bytes.Length,
                CredentialBlob = blob,
                Persist = CredPersistLocalMachine,
                UserName = user,
            };
            if (!CredWriteW(ref credential, 0))
            {
                throw new InvalidOperationException($"CredWrite failed for {target} ({Marshal.GetLastWin32Error()})");
            }
        }
        finally
        {
            Marshal.FreeHGlobal(blob);
            Marshal.FreeHGlobal(name);
            Marshal.FreeHGlobal(user);
        }
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct Credential
    {
        public uint Flags;
        public uint Type;
        public IntPtr TargetName;
        public IntPtr Comment;
        public long LastWritten;
        public uint CredentialBlobSize;
        public IntPtr CredentialBlob;
        public uint Persist;
        public uint AttributeCount;
        public IntPtr Attributes;
        public IntPtr TargetAlias;
        public IntPtr UserName;
    }

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CredEnumerateW(string filter, uint flags, out uint count, out IntPtr credentials);

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CredReadW(string target, uint type, uint flags, out IntPtr credential);

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CredWriteW(ref Credential credential, uint flags);

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CredDeleteW(string target, uint type, uint flags);

    [DllImport("advapi32.dll")]
    private static extern void CredFree(IntPtr buffer);
}
