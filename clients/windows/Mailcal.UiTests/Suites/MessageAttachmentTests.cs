// An attachment that is a message, a forwarded message or a `.eml` someone sent, opens as a message
// in a reading window of its own rather than in the system's handler (docs/reading-window.md).
//
// WHY THE SHOWCASE, THROUGH A FILE. The showcase seeds no message carrying a message, so the forward
// below goes in as a saved file (MessageFileTests) and its attachments open through the window's
// bytes: the nested door. The mailbox door, which fetches the part through an account, is verified
// by hand on the harness. The routing and the window ids are pinned in Mailcal.Tests.

using System.Text;
using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Collection(ShowcaseCollection.Name)]
[Trait("Dataset", "showcase")]
public sealed class MessageAttachmentTests(ShowcaseApp showcase)
{
    private const string Forward = "Fwd: Quarterly plans";
    private const string Plans = "Quarterly plans";
    private const string Saved = "Saved message";

    private void Case(string name, Action<App, AppWindow> body) =>
        showcase.Case(name, app =>
        {
            var directory = Directory.CreateTempSubdirectory("mailcal-message-attachment-");
            try
            {
                var file = Path.Combine(directory.FullName, "forward.eml");
                File.WriteAllText(file, Fixture(), new UTF8Encoding(false));
                app.HandOver($"\"{file}\"");
                var window = app.WaitWindow(Forward);
                app.Agent.Settle(quiet: TimeSpan.FromMilliseconds(300));
                body(app, window);
            }
            finally
            {
                SaveDialogs.CloseAll(app.ProcessId);
                directory.Delete(recursive: true);
            }
        }, app => app.CloseExtraWindows());

    // A forward carrying three attachments: a message sent as message/rfc822, with a file of its own;
    // a message sent as octet-stream and named .eml; and a picture named .eml, which is no message.
    private static string Fixture()
    {
        const string plans =
            "From: Sam <sam@test.local>\r\nDate: Tue, 01 Dec 2026 09:30:00 +0000\r\nSubject: Quarterly plans\r\n"
            + "Content-Type: multipart/mixed; boundary=\"q\"\r\n\r\n"
            + "--q\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nHere are the plans for next quarter.\r\n"
            + "--q\r\nContent-Type: text/plain; name=\"notes.txt\"\r\nContent-Disposition: attachment; filename=\"notes.txt\"\r\n\r\n"
            + "Notes for the plans.\r\n--q--\r\n";
        const string saved =
            "From: Lee <lee@test.local>\r\nDate: Wed, 02 Dec 2026 08:00:00 +0000\r\nSubject: Saved message\r\n\r\n"
            + "A message someone saved.\r\n";
        var picture = File.ReadAllBytes(Path.Combine(App.Repo, "clients", "windows", "Mailcal", "Images", "StoreLogo.png"));
        return "From: Kim <kim@test.local>\r\nTo: alice@test.local\r\nDate: Thu, 17 Dec 2026 10:00:00 +0000\r\n"
            + "Subject: Fwd: Quarterly plans\r\nContent-Type: multipart/mixed; boundary=\"m\"\r\n\r\n"
            + "--m\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nSee the attached messages.\r\n"
            + "--m\r\nContent-Type: message/rfc822\r\nContent-Disposition: attachment; filename=\"Quarterly plans.eml\"\r\n\r\n"
            + plans
            + "--m\r\nContent-Type: application/octet-stream; name=\"saved.eml\"\r\nContent-Disposition: attachment; filename=\"saved.eml\"\r\n"
            + "Content-Transfer-Encoding: base64\r\n\r\n" + Convert.ToBase64String(Encoding.UTF8.GetBytes(saved), Base64FormattingOptions.InsertLineBreaks) + "\r\n"
            + "--m\r\nContent-Type: image/png; name=\"picture.eml\"\r\nContent-Disposition: attachment; filename=\"picture.eml\"\r\n"
            + "Content-Transfer-Encoding: base64\r\n\r\n" + Convert.ToBase64String(picture, Base64FormattingOptions.InsertLineBreaks) + "\r\n"
            + "--m--\r\n";
    }

    // The attachment bar's button named `label` on the row of `fileName`: the bar draws a row per
    // file, its name and its buttons side by side.
    private static Element RowButton(App app, AppWindow window, string fileName, string label)
    {
        var name = app.Agent.Wait(new Filter { Window = window.Hwnd, Name = fileName }, App.Patience)
            ?? throw new InvalidOperationException($"the attachment bar lists no {fileName}");
        return app.Agent.FindAll(new Filter { Window = window.Hwnd, Type = "Button", Name = Catalog.English(label) })
            .OrderBy(button => Math.Abs(button.Y - name.Y))
            .First();
    }

    [OfflineFact]
    public void AForwardedMessageOpensInAWindowOfItsOwnAndAgainComesForward() => Case(nameof(AForwardedMessageOpensInAWindowOfItsOwnAndAgainComesForward), (app, forward) =>
    {
        app.Agent.Invoke(RowButton(app, forward, "Quarterly plans.eml", "action_open"));
        var plans = app.WaitWindow(Plans);
        Assert.Equal("ReadingWindow", plans.Kind);
        Assert.True(app.Agent.Find(new Filter { Window = plans.Hwnd, Id = "ReadingReply" }) is null, "a message from an attachment offers no Reply");

        // Its own attachment is decoded from the bytes its window holds.
        var directory = Directory.CreateTempSubdirectory("mailcal-message-attachment-save-");
        try
        {
            var destination = Path.Combine(directory.FullName, "notes.txt");
            app.Agent.Invoke(RowButton(app, plans, "notes.txt", "action_save"));
            SaveDialogs.Save(app.ProcessId, destination);
            Assert.Contains("Notes for the plans.", File.ReadAllText(destination), StringComparison.Ordinal);
        }
        finally
        {
            directory.Delete(recursive: true);
        }

        // A second Open reaches the window already up.
        Input.BringToFront(forward.Hwnd);
        app.Agent.Invoke(RowButton(app, forward, "Quarterly plans.eml", "action_open"));
        Assert.True(App.Eventually(() => Desktop.ForegroundTitle() == Plans, TimeSpan.FromSeconds(15)),
            $"the attached message's window comes forward, not '{Desktop.ForegroundTitle()}'");
        Assert.Equal(1, app.ExtraWindows().Count(w => w.Title == Plans));
    });

    [OfflineFact]
    public void AnEmlSentAsBytesOpensAsAMessage() => Case(nameof(AnEmlSentAsBytesOpensAsAMessage), (app, forward) =>
    {
        app.Agent.Invoke(RowButton(app, forward, "saved.eml", "action_open"));
        var saved = app.WaitWindow(Saved);
        Assert.NotNull(app.Agent.Wait(new Filter { Window = saved.Hwnd, TextLike = "A message someone saved." }, App.Patience));
    });

    [OfflineFact]
    public void APictureNamedEmlIsRefusedInTheAttachmentBar() => Case(nameof(APictureNamedEmlIsRefusedInTheAttachmentBar), (app, forward) =>
    {
        var before = app.ExtraWindows().Count;
        app.Agent.Invoke(RowButton(app, forward, "picture.eml", "action_open"));
        Assert.NotNull(app.Agent.Wait(
            new Filter { Window = forward.Hwnd, Name = Catalog.English("message_file_not_a_message") },
            App.Patience));
        Assert.True(app.ExtraWindows().Count == before, "no window opens for a refused attachment");
    });
}
