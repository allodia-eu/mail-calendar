// Raising the "your name" step once an account connects (docs/sending.md). Its own partial so
// MainWindow.xaml.cs stays clear of the 500-line limit.

using System.Threading.Tasks;
using Allodia.Mailcal.Dialogs;
using Allodia.Mailcal.Services;
using Allodia.Mailcal.Settings;

namespace Allodia.Mailcal;

public sealed partial class MainWindow
{
    /// <summary>
    /// Asks what to call the sender of <paramref name="account"/>'s mail, seeded with what its
    /// provider already calls this person, and stores the answer.
    /// </summary>
    /// <remarks>
    /// The request is cleared first, so a second property change cannot raise a second dialog
    /// over the first: WinUI throws on that, and <see cref="DialogHelper"/> would swallow the
    /// show and leave the account unasked with nothing on screen to say so.
    ///
    /// Nothing is shown where the provider already holds a name: the core adopts it, so the
    /// dialog would arrive with a pre-filled answer and nothing to decide.
    ///
    /// Both reads are provider round trips, awaited off the UI thread. A provider that is
    /// slow, unreachable, or short the scope its settings API needs answers empty, which is the
    /// ordinary IMAP case and means <em>ask</em>.
    /// </remarks>
    private async Task AskSenderNameThenNextAsync(string account)
    {
        try
        {
            await AskSenderNameAsync(account);
        }
        finally
        {
            // The next account the setup added, or what a sign-in withheld.
            Model.SenderNameAnswered();
        }
    }

    /// <summary>Opens the account's page in Settings saying which uses the provider did not
    /// allow.</summary>
    private async Task SayWithheldAsync(WithheldUses withheld)
    {
        await DialogHelper.WhenIdleAsync(Content.XamlRoot);
        var uses = string.Join(", ", withheld.Uses.Select(SettingsView.UseName));
        OpenSettings(
            "accounts", withheld.AccountId, (L10n.SetupWithheldTitle(), L10n.SetupWithheldDetail(uses)));
    }

    private async Task AskSenderNameAsync(string account)
    {
        Model.SenderNamePrompt = null;
        if (!await Model.NeedsSenderNameAsync(account))
        {
            return;
        }
        var suggestion = await Model.SuggestedSenderNameAsync(account);
        // The add-account dialog that connected this account may still be on its way out.
        await DialogHelper.WhenIdleAsync(Content.XamlRoot);
        var name = await SenderNameDialog.AskAsync(Content.XamlRoot, suggestion);
        if (name is null)
        {
            // Skipped: the account keeps sending as a bare address, which is a state the app has
            // to be correct in.
            return;
        }
        Model.SetAccountSenderNameChoice(account, name);
    }
}
