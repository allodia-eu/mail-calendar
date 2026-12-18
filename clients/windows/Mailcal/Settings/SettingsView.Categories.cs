// The Settings view's categories: which exist, in which order, and the row each is drawn as
// (docs/settings.md).

using System.Linq;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    // The category rows, in display order, tag (used to dispatch) + localised label.
    //
    // Allodia is first and is dropped whole in a build carrying no registration: a row that opens
    // an empty panel reads as a broken panel rather than as a build without a route, and it is what
    // every build from source would show. The category and the group inside it share one string,
    // because the product's own name belongs in one place.
    private (string Tag, string Label)[] Categories() =>
        MailcalBindingsMethods.AllodiaSignInAvailable()
            ? new[] { ("allodia", L10n.SettingsAllodiaHeading()) }.Concat(MailCategories()).ToArray()
            : MailCategories();

    private (string Tag, string Label)[] MailCategories() => new (string, string)?[]
    {
        ("general", L10n.SettingsCategoryGeneral()),
        ("calendar", L10n.SettingsCategoryCalendar()),
        ("videoconferencing", L10n.SettingsCategoryVideoconferencing()),
        ("reading", L10n.SettingsCategoryReading()),
        ("composing", L10n.SettingsCategoryComposing()),
        // Its own category, not a sub-screen of Composing: a signature is a standalone entity reused
        // across accounts, and "Settings → Signatures" is the path people already look for
        // (docs/settings.md, Signatures).
        ("signatures", L10n.SettingsCategorySignatures()),
        // Only while the writing assistant is offered: the core's page is null otherwise, and so
        // the category is absent (docs/ai.md rule 4).
        _model.WritingStylePage() is null ? null : (WritingStyleTag, L10n.SettingsCategoryWritingStyle()),
        // Present whatever the accounts: one that offers no rules says so on the page
        // (docs/mail-rules.md rule 1).
        // Present whatever the accounts, before Rules: a rule can apply a label (docs/settings.md).
        (LabelsTag, L10n.SettingsCategoryLabels()),
        (RulesTag, L10n.SettingsCategoryRules()),
        // Present whatever the accounts: one that offers no automatic reply says so on the page
        // (docs/automatic-replies.md rule 1).
        (AutomaticRepliesTag, L10n.SettingsCategoryAutomaticReplies()),
        ("notifications", L10n.SettingsCategoryNotifications()),
        // Only in a build that offers analytics: the category holds nothing else
        // (docs/analytics.md).
        MailcalBindingsMethods.AnalyticsAvailable() ? ("privacy", L10n.SettingsCategoryPrivacy()) : null,
        ("accounts", L10n.SettingsCategoryAccounts()),
        ("advanced", L10n.SettingsCategoryAdvanced()),
        ("diagnostics", L10n.SettingsCategoryDiagnostics()),
        ("about", L10n.SettingsCategoryAbout()),
    }.OfType<(string, string)>().ToArray();

    // A settings or notices signal while `category` is open: true when that category follows one,
    // having redrawn what moved. Each reads only what it draws, because this runs on every such
    // signal. Accounts follows in OnAccountsChanged, and the rest are drawn once.
    private bool FollowSettingsSignal(string? category)
    {
        Action? follow = category switch
        {
            // Composing's send account, Calendar's default list and Videoconferencing's meeting
            // accounts follow a default or an account; Videoconferencing also says a refused
            // Jitsi server.
            "composing" => RefreshSendAccount,
            "videoconferencing" => RefreshMeetingAccounts,
            "calendar" => RefreshDefaultCalendars,
            // The assistant server binding or refusing its endpoint, and a reset starting or ending.
            "advanced" => RefreshAdvanced,
            // The new-mail switch follows the core's choice.
            "notifications" => RefreshNotifications,
            // A browser sign-in started from the page's Sign in again: its waiting line and Cancel.
            RulesTag => FollowRules,
            LabelsTag => FollowLabels,
            AutomaticRepliesTag => FollowAutomaticReplies,
            _ => null,
        };
        follow?.Invoke();
        return follow is not null;
    }

    // The glyph each category's row carries, from Segoe Fluent Icons (docs/icons.md).
    private static string CategoryGlyph(string tag) => tag switch
    {
        "allodia" => "",
        "calendar" => "",
        "videoconferencing" => "",
        "reading" => "",
        "composing" => "",
        "signatures" => "",
        WritingStyleTag => "",
        LabelsTag => "",
        RulesTag => "",
        AutomaticRepliesTag => "",
        "notifications" => "",
        "privacy" => "",
        "accounts" => "",
        "advanced" => "",
        "diagnostics" => "",
        "about" => "",
        _ => "",
    };

    // The row's id is its tag, so a test finds a category in whatever language the app is in.
    private static NavigationViewItem CategoryItem(string tag, string label)
    {
        var item = new NavigationViewItem
        {
            Content = label,
            Tag = tag,
            Icon = new FontIcon { Glyph = CategoryGlyph(tag) },
        };
        AutomationProperties.SetAutomationId(item, $"SettingsCategory_{tag}");
        return item;
    }

    // The pane: expanded at the window's default size, icons only when it is narrow, no Settings
    // gear of its own (this is Settings) and no search.
    private static NavigationView NewNavigation() => new()
    {
        PaneDisplayMode = NavigationViewPaneDisplayMode.Auto,
        ExpandedModeThresholdWidth = 840,
        CompactModeThresholdWidth = 600,
        OpenPaneLength = 260,
        IsSettingsVisible = false,
        IsBackButtonVisible = NavigationViewBackButtonVisible.Collapsed,
        IsBackEnabled = true,
    };

    private string? CurrentCategory() => (_nav.SelectedItem as NavigationViewItem)?.Tag as string;

    // Moves the pane to another category, as a person's click does.
    private void SelectCategory(string tag)
    {
        var item = _nav.MenuItems.OfType<NavigationViewItem>().FirstOrDefault(row => (string)row.Tag == tag);
        if (item is not null)
        {
            _nav.SelectedItem = item;
        }
    }
}
