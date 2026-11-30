// The notice at the top of Settings (docs/notices.md rule 2): the first one for every screen,
// above whichever category is open, drawn by this window's own NoticeBar. Which notice is
// NoticeRules.InSettings.

using Allodia.Mailcal.Views;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    private readonly NoticeBar _settingsNotice = new();

    /// <summary>The view's content: the notice above <paramref name="categories"/>, the navigation
    /// pane beside its page, which gives up the bar's height while one is drawn.</summary>
    private Grid WithSettingsNotice(NavigationView categories)
    {
        // A request for an account's page opens it here rather than in the window's own way.
        _settingsNotice.InitInSettings(_model, () => _accountPage, OpenAccountFromOtherCategory);
        _model.NoticesChanged += _settingsNotice.Draw;
        Closed += (_, _) => _model.NoticesChanged -= _settingsNotice.Draw;
        var root = new Grid();
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        Grid.SetRow(categories, 1);
        root.Children.Add(_settingsNotice);
        root.Children.Add(categories);
        return root;
    }
}
