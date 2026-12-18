// A saved message opened from outside the app (docs/os-integration.md, "Opening a message file"):
// read-only, in a reading window of its own, one window per file, and a refused file opening none.
//
// WHY HERE AND NOT IN Mailcal.Tests. The window is a second top-level window drawing the reading
// view, and what it must not offer is decided by bindings a plain net10.0 assembly cannot see. The
// routing, the window id and the refusal's words are pinned in Mailcal.Tests/MessageFilesTests.cs.
//
// WHY THE SHOWCASE. Reading a file needs the core and no account, so the deterministic dataset CI
// runs proves it. The file goes in as Open With hands it to the unpackaged build: a second process
// with the path on its command line, redirected into the running one (Program.OnActivated). The
// packaged build's file activation is verified by hand.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(ShowcaseCollection.Name)]
[Trait("Dataset", "showcase")]
public sealed class MessageFileTests(ShowcaseApp showcase)
{
    // A harness seed: a plain body and one attachment, report.csv.
    private const string Subject = "Message with a text attachment";

    private static readonly string Seed = Path.Combine(App.Repo, "docker", "stalwart", "seed", "mail", "04-attachment.eml");

    private void Case(string name, Action<App> body) =>
        showcase.Case(name, body, app =>
        {
            app.CloseDialogs();
            app.CloseExtraWindows();
        });

    private static AppWindow Open(App app, string path)
    {
        app.HandOver($"\"{path}\"");
        var window = app.WaitWindow(Subject);
        app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(300));
        return window;
    }

    [OfflineFact]
    public void AMessageFileOpensReadOnlyInAWindowOfItsOwn() => Case(nameof(AMessageFileOpensReadOnlyInAWindowOfItsOwn), app =>
    {
        var window = Open(app, Seed);
        Assert.Equal("ReadingWindow", window.Kind);
        var under = new Filter { Window = window.Hwnd };

        // The header and the attachment bar, as for a mailbox message.
        Assert.NotNull(app.Agent.Wait(under with { Name = "report.csv" }, App.Patience));
        Assert.NotNull(app.Agent.Find(under with { Id = "AttachmentScroll" }));

        // Nothing that needs an account (docs/reading-actions.md, "A message from a file").
        foreach (var id in new[] { "ReadingReply", "ReadingReplyAll", "ReadingForward", "ReadingArchive", "ReadingDelete" })
        {
            Assert.True(app.Agent.Find(under with { Id = id }) is null, $"a message from a file offers no #{id}");
        }

        // The overflow keeps Print alone.
        app.Agent.Invoke(app.Agent.Find(under with { Id = "ReadingOverflow" })
            ?? throw new InvalidOperationException("the window has no overflow menu"));
        var print = app.Agent.Wait(Filter.ById("ReadingPrint"), TimeSpan.FromSeconds(10))
            ?? throw new InvalidOperationException("the overflow offered no Print item");
        Assert.True(App.Eventually(() => app.Agent.Read(print).Element.Enabled, TimeSpan.FromSeconds(10)), "Print is offered");
        Assert.True(app.Agent.Find(Filter.ById("ReadingExportEml")) is null, "no Save as .eml: the file is already in hand");
        Assert.True(app.Agent.Find(Filter.ById("ReadingCreateRule")) is null, "no Create rule: no account is behind it");
        Input.BringToFront(window.Hwnd);
        Input.Press(Input.Escape);
        app.Agent.WaitGone(Filter.ById("ReadingPrint"), TimeSpan.FromSeconds(5));
    });

    [OfflineFact]
    public void AnAttachmentIsSavedFromTheFileItself() => Case(nameof(AnAttachmentIsSavedFromTheFileItself), app =>
    {
        // The window's key is no mailbox message's, so a save routed the mailbox's way finds nothing
        // to decode and writes nothing.
        var window = Open(app, Seed);
        var save = app.Agent.Wait(new Filter { Window = window.Hwnd, Type = "Button", Name = Catalog.English("action_save") }, App.Patience)
            ?? throw new InvalidOperationException("the attachment bar offers no Save");
        var directory = Directory.CreateTempSubdirectory("mailcal-message-file-save-");
        try
        {
            var destination = Path.Combine(directory.FullName, "report.csv");
            app.Agent.Invoke(save);
            SaveDialogs.Save(app.ProcessId, destination);
            Assert.Equal("quarter,revenue\n1,100\n2,150\n", File.ReadAllText(destination));
        }
        finally
        {
            SaveDialogs.CloseAll(app.ProcessId);
            directory.Delete(recursive: true);
        }
    });

    [OfflineFact]
    public void TheSameFileTwiceBringsItsWindowForward() => Case(nameof(TheSameFileTwiceBringsItsWindowForward), app =>
    {
        Open(app, Seed);
        app.ShowMailbox();
        app.HandOver($"\"{Seed}\"");
        Assert.True(App.Eventually(() => Desktop.ForegroundTitle() == Subject, TimeSpan.FromSeconds(15)),
            $"the file's window comes forward, not '{Desktop.ForegroundTitle()}'");
        Assert.True(app.ExtraWindows().Count == 1, "and no second window opened on it");
    });

    [OfflineFact]
    public void AFileThatIsNotAMessageIsRefusedAndOpensNoWindow() => Case(nameof(AFileThatIsNotAMessageIsRefusedAndOpensNoWindow), app =>
    {
        // A picture renamed .eml: the extension says message, the bytes do not, and the core reads
        // the bytes.
        var directory = Directory.CreateTempSubdirectory("mailcal-message-file-");
        try
        {
            var renamed = Path.Combine(directory.FullName, "picture.eml");
            File.Copy(Path.Combine(App.Repo, "clients", "windows", "Mailcal", "Images", "StoreLogo.png"), renamed);
            app.HandOver($"\"{renamed}\"");
            app.Dialog(new Filter { Name = Catalog.English("message_file_not_a_message") });
            Assert.True(app.ExtraWindows().Count == 0, "no window opens for a refused file");
        }
        finally
        {
            directory.Delete(recursive: true);
        }
    });
}
