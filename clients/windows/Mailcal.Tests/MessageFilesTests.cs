// A message file opened from outside the app (docs/os-integration.md, "Opening a message file"):
// which window it belongs in, which launch carries one, and the words for a refused file.
//
// Each fails silently in the app. An id that differs between two opens of one file stacks a second
// window instead of bringing the first forward; a command line read as a file opens a refusal over
// an ordinary launch; a manifest that stops declaring the type leaves an app Windows never offers
// under Open With.
using System;
using System.IO;
using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class MessageFilesTests
{
    // A path rooted on this host: C:\ on Windows, / where the suite also runs, so each is fully
    // qualified wherever the tests run.
    private static readonly string Root = Path.GetPathRoot(Path.GetTempPath())!;

    private static string At(params string[] parts) => Path.Combine([Root, .. parts]);

    [Fact]
    public void The_same_file_reaches_the_same_window_however_it_is_spelled()
    {
        var id = MessageFiles.WindowIdFor(At("Users", "me", "Mail", "Saved.eml"));
        Assert.Equal(id, MessageFiles.WindowIdFor(At("users", "ME", "mail", "saved.EML")));
        Assert.Equal(id, MessageFiles.WindowIdFor(At("Users", "me", "Mail", "..", "Mail", "Saved.eml")));
        Assert.NotEqual(id, MessageFiles.WindowIdFor(At("Users", "me", "Mail", "Other.eml")));
    }

    /// <summary>
    /// A file's window and a mailbox message's never share a slot: the core holds one body per id,
    /// and a collision would show one message in the other's window.
    /// </summary>
    [Fact]
    public void A_file_window_id_is_never_a_mailbox_message_id()
    {
        Assert.StartsWith("file:", MessageFiles.WindowIdFor(At("Saved.eml")), StringComparison.Ordinal);
        Assert.DoesNotContain("file:", ReadingWindows.IdFor("account", "key"), StringComparison.Ordinal);
    }

    [Fact]
    public void Only_a_full_path_on_a_command_line_is_a_file()
    {
        var saved = At("Mail", "Saved.eml");
        Assert.Equal([saved], MessageFiles.FromArguments(["--calendar", saved, "mailto:bob@test.local"]));
        Assert.Empty(MessageFiles.FromArguments(["--calendar"]));
        Assert.Empty(MessageFiles.FromArguments(["----AppNotificationActivated:"]));
        Assert.Empty(MessageFiles.FromArguments(["Saved.eml"]));
        // The program's own path, which a command line may carry first.
        Assert.Empty(MessageFiles.FromArguments([At("Program Files", "App", "Mailcal.exe")]));
    }

    /// <summary>
    /// A redirected launch hands its arguments over as one string. A path with a space in it is
    /// quoted by the shell; one that is not is still one file when the whole line names it.
    /// </summary>
    [Fact]
    public void A_path_with_a_space_survives_a_redirected_launch()
    {
        var spaced = At("My Mail", "Saved one.eml");
        Assert.Equal([spaced], MessageFiles.FromArgumentLine($"\"{spaced}\""));
        var plain = At("A.eml");
        var quoted = At("My Mail", "B.eml");
        Assert.Equal([plain, quoted], MessageFiles.FromArgumentLine($"{plain} \"{quoted}\""));

        var directory = Directory.CreateTempSubdirectory("mailcal message file ");
        try
        {
            var file = Path.Combine(directory.FullName, "saved message.eml");
            File.WriteAllText(file, "From: a@test.local\r\n\r\nhi\r\n");
            Assert.Equal([file], MessageFiles.FromArgumentLine(file));
        }
        finally
        {
            directory.Delete(recursive: true);
        }
    }

    [Fact]
    public void A_launch_that_names_no_file_yields_none()
    {
        Assert.Empty(MessageFiles.FromArgumentLine(null));
        Assert.Empty(MessageFiles.FromArgumentLine("   "));
        Assert.Empty(MessageFiles.FromArgumentLine("--calendar"));
        Assert.Empty(MessageFiles.FromArgumentLine("mailto:bob@test.local?subject=Lunch on Friday"));
    }

    [Fact]
    public void Each_refusal_is_worded_from_the_core_reason()
    {
        string Words(Exception error) => MessageFiles.Refusal(error, "too large", "unreadable", "not a message");
        Assert.Equal("too large", Words(new MessageFileException.TooLarge()));
        Assert.Equal("unreadable", Words(new MessageFileException.Unreadable()));
        Assert.Equal("not a message", Words(new MessageFileException.NotAMessage()));
        // Anything else that stopped the read is, to the person who opened the file, a file that
        // could not be read.
        Assert.Equal("unreadable", Words(new InvalidOperationException()));
    }

    [Fact]
    public void Files_parked_before_the_core_opens_are_taken_once_in_order()
    {
        _ = MessageFileInbox.Take();
        MessageFileInbox.Add([@"C:\A.eml"]);
        MessageFileInbox.Add([@"C:\B.eml"]);
        Assert.Equal([@"C:\A.eml", @"C:\B.eml"], MessageFileInbox.Take());
        Assert.Empty(MessageFileInbox.Take());
    }

    /// <summary>
    /// What makes Windows offer the app for a saved message at all, as a file activation rather
    /// than a share: the manifest's file type association for <c>.eml</c>.
    /// </summary>
    [Fact]
    public void The_app_manifest_declares_the_message_file_type()
    {
        var manifest = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Package.appxmanifest"));
        Assert.Contains("<uap:Extension Category=\"windows.fileTypeAssociation\">", manifest, StringComparison.Ordinal);
        Assert.Contains(
            "<uap:FileType ContentType=\"message/rfc822\">.eml</uap:FileType>",
            manifest,
            StringComparison.Ordinal);
    }
}
