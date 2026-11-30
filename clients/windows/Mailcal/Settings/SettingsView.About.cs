// Settings → About: which release this is, where to ask for help, and whose work it is built on.
// The content is the core's (AboutInfo) so every client says the same thing, a support answer
// that names a version has to name the same version everywhere; only the labels are the catalog's.
//
// Its twins are Linux's settings/about.rs, Android's SettingsAbout.kt and Apple's About detail.
//
// A separate partial to keep SettingsView.cs under the 500-line limit.

using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    private UIElement BuildAbout()
    {
        var about = MailcalBindingsMethods.AboutInfo(AboutPlatform.Windows);
        var panel = PagePanel();

        panel.Children.Add(Section(null, Card("\uE946", L10n.AppTitle(), L10n.AboutVersion(about.Version))));

        // Directly under the version, because it is the question the version prompts. Absent on the
        // unpackaged dev loop, which has no package to replace (SettingsView.Updates.cs).
        if (BuildUpdates() is { } updates)
        {
            panel.Children.Add(updates);
        }

        var open = new Button { Content = L10n.AboutSupportAction() };
        // The forum opens in the user's browser: this app's only WebView2 is the locked-down
        // reading island (docs/rendering-security.md), which is not a browser.
        open.Click += async (_, _) =>
            await Services.ExternalLauncher.Open(new System.Uri(about.SupportUrl));
        var supportCard = Card("\uE897", L10n.AboutSupportHeading(), null, open);
        var supportText = new StackPanel();
        supportText.Children.Add(Description(L10n.AboutSupportDescription()));
        supportText.Children.Add(new TextBlock { Text = about.SupportUrl, IsTextSelectionEnabled = true });
        supportCard.Description = supportText;
        panel.Children.Add(Section(null, supportCard));

        var attributions = new StackPanel { Spacing = 10 };
        foreach (var item in about.Attributions)
        {
            var entry = new StackPanel();
            entry.Children.Add(new TextBlock { Text = item.Name, IsTextSelectionEnabled = true });
            entry.Children.Add(new TextBlock
            {
                Text = item.License,
                Opacity = 0.7,
                IsTextSelectionEnabled = true,
            });
            attributions.Children.Add(entry);
        }
        panel.Children.Add(Section(
            null, Group("\uE8F1", L10n.AboutAttributionsHeading(), L10n.AboutAttributionsDescription(), attributions)));

        return panel;
    }
}
