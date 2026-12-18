// The name a label is given (docs/labels.md rules 16 and 26): one dialog for Settings → Labels' New
// label and Rename and for the picker's New label…, its button held and the reason said while the
// core refuses what is typed. The answer is asked again on each keystroke and whenever the core
// publishes labels, since a name another label just took is refused from then on.

using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Dialogs;

internal static class LabelDialogs
{
    /// <summary>Asks for a label's name, starting from <paramref name="initial"/>; the name, or
    /// <c>null</c> when the dialog was cancelled or could not open.</summary>
    internal static async Task<string?> AskNameAsync(
        XamlRoot root, MailboxModel model, string title, string confirm, string initial,
        Func<string, (bool Ok, string Line)> check)
    {
        if (DialogHelper.IsShowing(root))
        {
            return null;
        }
        var box = new TextBox { Text = initial, Header = L10n.LabelsNewName(), AcceptsReturn = false };
        AutomationProperties.SetName(box, L10n.LabelsNewName());
        AutomationProperties.SetAutomationId(box, "LabelNameField");
        var line = new TextBlock
        {
            TextWrapping = TextWrapping.Wrap,
            // No colour of its own: a brush looked up here would be the app's theme, not the
            // dialog's (DialogHelper mirrors the window's).
            Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
        };
        AutomationProperties.SetAutomationId(line, "LabelNameLine");
        // Read out when it changes, so a screen reader hears why the button is held.
        AutomationProperties.SetLiveSetting(line, AutomationLiveSetting.Polite);
        var panel = new StackPanel { Spacing = 8, MinWidth = 320 };
        panel.Children.Add(box);
        panel.Children.Add(line);
        var dialog = new ContentDialog
        {
            XamlRoot = root,
            Title = title,
            Content = panel,
            PrimaryButtonText = confirm,
            CloseButtonText = L10n.ActionCancel(),
            DefaultButton = ContentDialogButton.Primary,
        };
        AutomationProperties.SetAutomationId(dialog, "LabelNameDialog");
        void Recheck()
        {
            var (ok, said) = check(box.Text);
            dialog.IsPrimaryButtonEnabled = ok;
            line.Text = said;
            line.Visibility = said.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        }
        box.TextChanged += (_, _) => Recheck();
        box.Loaded += (_, _) =>
        {
            box.Focus(FocusState.Programmatic);
            box.SelectAll();
        };
        model.LabelsChanged += Recheck;
        model.RowLabelsMayHaveMoved += Recheck;
        Recheck();
        try
        {
            var result = await DialogHelper.ShowAsync(dialog);
            return result == ContentDialogResult.Primary ? box.Text : null;
        }
        finally
        {
            model.LabelsChanged -= Recheck;
            model.RowLabelsMayHaveMoved -= Recheck;
        }
    }

    /// <summary>The picker's New label…: makes a label and puts it on <paramref name="rows"/>, or
    /// puts on the label that already has the name. What the change came to is said beside
    /// <paramref name="anchor"/> where it did not land.</summary>
    internal static async Task NewOnAsync(MailboxModel model, SelectedRow[] rows, string account, FrameworkElement anchor)
    {
        if (anchor.XamlRoot is not { } root)
        {
            return;
        }
        var words = new LabelsWords(LabelsCatalog.App());
        var name = await AskNameAsync(
            root, model, L10n.LabelsNew(), L10n.LabelsCreate(), string.Empty,
            typed => words.NewLabel(model.CheckNewLabel(account, typed)));
        if (name is null)
        {
            return;
        }
        switch (model.CheckNewLabel(account, name))
        {
            case NewLabel.Create create:
                SayOutcome(model, anchor, model.LabelsPage()?.Outcome?.Serial);
                model.NewLabelOn(rows, create.Name);
                break;
            case NewLabel.Existing existing:
                model.SetLabels(rows, [existing.Id], []);
                break;
        }
    }

    // The New label… waiting to say what its create came to: one at a time, the latest.
    private static Action? _unfollow;

    /// <summary>Once the core says what the create came to, says it beside
    /// <paramref name="anchor"/> unless it was made: the label then shows on the rows. The answer is
    /// the first outcome newer than <paramref name="before"/> that the picker asked for (an outcome
    /// of the page's is never the picker's). A name that puts on a label it already has leaves no
    /// outcome, so the follower is also let go when the anchor leaves the window, or when another
    /// New label… starts following.</summary>
    private static void SayOutcome(MailboxModel model, FrameworkElement anchor, ulong? before)
    {
        _unfollow?.Invoke();
        void Unfollow()
        {
            model.LabelsChanged -= Follow;
            anchor.Unloaded -= Left;
            if (_unfollow == Unfollow)
            {
                _unfollow = null;
            }
        }
        void Left(object sender, RoutedEventArgs e) => Unfollow();
        void Follow()
        {
            if (model.LabelsPage()?.Outcome is not { FromPicker: true } outcome
                || (before is { } seen && outcome.Serial <= seen))
            {
                return;
            }
            Unfollow();
            if (outcome.Result is LabelsResult.Done || anchor.XamlRoot is null)
            {
                return;
            }
            var said = new TextBlock
            {
                Text = new LabelsWords(LabelsCatalog.App()).Outcome(outcome),
                TextWrapping = TextWrapping.Wrap,
                MaxWidth = 320,
            };
            AutomationProperties.SetAutomationId(said, "LabelNewOutcome");
            AutomationProperties.SetLiveSetting(said, AutomationLiveSetting.Assertive);
            new Flyout { Content = said }.ShowAt(anchor);
        }
        model.LabelsChanged += Follow;
        anchor.Unloaded += Left;
        _unfollow = Unfollow;
    }
}
