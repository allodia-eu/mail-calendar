// Settings → Reading → the message background in a dark app: the same preference as the reading
// view's sun/moon button (docs/reading-dark-mode.md). Its own partial to keep SettingsView.cs
// under the 500-line limit.

using Allodia.Mailcal.Controls;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    private UIElement DarkMessagesToggle()
    {
        var toggle = ControlComponents.BareSwitch(_model.DarkMessageBackground);
        AutomationProperties.SetAutomationId(toggle, "SettingsDarkMessages");
        AutomationProperties.SetName(toggle, L10n.SettingsDarkMessagesToggle());
        toggle.Toggled += (_, _) =>
        {
            if (!_rebuilding)
            {
                _model.SetDarkMessageBackground(toggle.IsOn);
            }
        };
        return Card(
            "\uE708", L10n.SettingsDarkMessagesToggle(), L10n.SettingsDarkMessagesDescription(), toggle);
    }
}
