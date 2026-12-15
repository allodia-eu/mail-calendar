// Settings → Videoconferencing's Zoom section (docs/settings.md Videoconferencing,
// docs/conferencing.md rule 17), drawn from the page's ZoomSection and not at all while that is
// null: each Zoom account connected for meetings alone with its Disconnect, then Connect Zoom where
// the build carries a Zoom client id. While the browser holds the sign-in, a line says so with its
// Cancel; what a sign-in or disconnect that did not work came to is said beneath. Disconnect asks
// nothing first, since connecting again is one sign-in. MailboxModel.Zoom.cs sends each press, and
// MailboxModel.BrowserSignIn.cs opens the browser and hands back its redirect.

using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    // The section, refilled when what it draws has changed.
    private StackPanel? _zoom;
    private string? _zoomDrawn;

    /// <summary>Draws the Zoom section again from <paramref name="section"/> when what it shows
    /// has changed.</summary>
    private void RefreshZoom(ZoomSection? section)
    {
        if (_zoom is not { } host)
        {
            return;
        }
        var drawn = ZoomSectionRules.Fingerprint(section);
        if (drawn == _zoomDrawn)
        {
            return;
        }
        _zoomDrawn = drawn;
        host.Children.Clear();
        if (section is null)
        {
            return;
        }
        var cards = new List<UIElement>();
        cards.AddRange(section.Accounts.Select(ZoomAccountRow));
        if (ZoomActions(section) is { Children.Count: > 0 } actions)
        {
            cards.Add(Choice(actions));
        }
        host.Children.Add(Section(L10n.SettingsZoomHeading(), L10n.SettingsZoomHint(), cards));
    }

    /// <summary>One account: its address and its Disconnect, named with the address for assistive
    /// technology.</summary>
    private UIElement ZoomAccountRow(ZoomAccount account)
    {
        var disconnect = ControlComponents.Button(
            L10n.SettingsZoomDisconnect(),
            account.Disconnect,
            $"ZoomDisconnect_{account.Account}",
            () => _model.DisconnectZoom(account));
        foreach (var button in disconnect.Children.OfType<Button>())
        {
            AutomationProperties.SetName(button, L10n.SettingsZoomDisconnectLabel(account.Address));
        }
        var card = Card("", account.Address, null, disconnect);
        AutomationProperties.SetAutomationId(card, $"ZoomAccount_{account.Account}");
        return card;
    }

    /// <summary>Connect Zoom, the browser's line with its Cancel while the sign-in waits there, and
    /// what the last sign-in or disconnect came to.</summary>
    private StackPanel ZoomActions(ZoomSection section)
    {
        var panel = new StackPanel { Spacing = 8 };
        if (section.Connect is { } connect)
        {
            panel.Children.Add(ControlComponents.Button(
                L10n.SettingsZoomConnect(), connect, "ZoomConnect", _model.ConnectZoom, AccentButton()));
        }
        if (ZoomSectionRules.Waiting(section) is { } browser)
        {
            var waiting = new TextBlock { Text = L10n.SettingsZoomWaiting(), TextWrapping = TextWrapping.Wrap };
            AutomationProperties.SetAutomationId(waiting, "ZoomSignInWaiting");
            AutomationProperties.SetLiveSetting(waiting, AutomationLiveSetting.Polite);
            panel.Children.Add(waiting);
            panel.Children.Add(ControlComponents.Button(
                L10n.ActionCancel(), browser.Cancel, "ZoomSignInCancel", () => _model.CancelZoomSignIn(browser)));
        }
        var words = new ZoomFailureWords(AccountUseText.Refused, L10n.SettingsZoomDisconnectFailed);
        if (ZoomSectionRules.Said(section.Failure, words) is { } said)
        {
            var failure = new TextBlock
            {
                Text = said,
                TextWrapping = TextWrapping.Wrap,
                Foreground = _brushes.Of(ThemePalette.Critical),
            };
            AutomationProperties.SetAutomationId(failure, "ZoomFailure");
            AutomationProperties.SetLiveSetting(failure, AutomationLiveSetting.Assertive);
            panel.Children.Add(failure);
        }
        return panel;
    }
}
