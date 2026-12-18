// The open message's labels (docs/labels.md): every one it carries in the header, each searching
// for itself when pressed, and Labels… first in the overflow where its account offers labels. A
// message opened from a file belongs to no account, so it shows and offers none.

using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

public sealed partial class ReadingView
{
    /// <summary>What the overflow offers by the open message's account: Labels… and Create rule.
    /// Called from <c>Render</c> and again when the answer may have arrived after it.</summary>
    private void UpdateAccountItems()
    {
        UpdateCreateRuleItem();
        var opened = Opened;
        LabelsItem.Visibility = opened is not null && !IsFromFile && _model?.LabelsOffered(opened.Account) == true
            ? Visibility.Visible
            : Visibility.Collapsed;
        var labels = opened is not null && !IsFromFile && BodySnapshot is { } body && body.Key == opened.Key
            ? new RowLabels(opened.Account, body.Labels, 0)
            : RowLabels.None;
        // Drawn again only when they moved: Render runs on every snapshot, and a chip drawn anew
        // would take the keyboard focus from the one that held it.
        if (!labels.Equals(HeaderLabels.Labels))
        {
            HeaderLabels.Labels = labels;
        }
    }

    /// <summary>Opens the picker on the open message, under the overflow it was chosen from.</summary>
    private void OnLabels(object sender, RoutedEventArgs e)
    {
        if (Opened is { } opened && _model is { } model)
        {
            LabelPickerFlyout.Show(model, [new SelectedRow.Message(opened.Account, opened.Key)], ReadingOverflow);
        }
    }
}
