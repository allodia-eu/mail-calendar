// One of the three answer buttons, on the invitation card and in an event's detail.
//
// The core says which answer was already given (`ChosenAnswer`, docs/invitations.md); that button is
// drawn in the accent style with a check mark and says so to Narrator through its item status. It
// stays enabled: answering again with the same answer is how a note reaches the organiser. A plain
// Button rather than a ToggleButton, so that Invoke stays the way to press it.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Allodia.Mailcal.Views;

internal static class InvitationAnswerButton
{
    /// <summary>
    /// A button for one answer. <paramref name="title"/> is the verb, <paramref name="spoken"/> what
    /// it acts on; <paramref name="chosen"/> marks the answer already given.
    /// </summary>
    internal static Button Create(string title, string spoken, bool chosen)
    {
        var button = new Button { Content = chosen ? Checked(title) : title };
        if (chosen)
        {
            button.Style = (Style)Application.Current.Resources["AccentButtonStyle"];
            AutomationProperties.SetItemStatus(button, L10n.A11yInvitationAnswerChosen());
        }
        AutomationProperties.SetName(button, spoken);
        return button;
    }

    private static StackPanel Checked(string title)
    {
        var content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        content.Children.Add(new FontIcon { Glyph = "", FontSize = 14 });
        content.Children.Add(new TextBlock { Text = title });
        return content;
    }
}
