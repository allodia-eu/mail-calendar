// Settings → Labels' page as the core's LabelsPage draws it (docs/labels.md rules 13 to 20): the
// account picker, the selected account's state or its labels with exactly the controls each row
// offers, New label, what waits for the account and where names are kept. Every control is the
// record's, drawn through the control components and held quietly while work is quick
// (docs/waiting.md rule 8).

using System.Linq;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    private void DrawLabelsPage(StackPanel body, LabelsPage page, LabelsWords words)
    {
        if (page.State is LabelsListState.NoAccounts)
        {
            body.Children.Add(RulesNote(L10n.LabelsNoAccounts(), "LabelsNoAccounts"));
            return;
        }
        body.Children.Add(LabelledCard("\uE910", ControlComponents.ComboBox(
            L10n.LabelsAccount(),
            page.Accounts.Select(words.Account).ToArray(),
            Array.FindIndex(page.Accounts, account => account.AccountId == page.Selected),
            page.Picker,
            "LabelsAccount",
            at => _model.ChangeLabels(new LabelsIntent.SelectAccount(page.Accounts[at].AccountId)),
            _labelsHold)));
        if (page.Outcome is { Transient: false } outcome)
        {
            var line = new TextBlock { Text = words.Outcome(outcome), TextWrapping = TextWrapping.Wrap };
            AutomationProperties.SetAutomationId(line, "LabelsOutcome");
            if (LabelsWords.IsFailure(outcome))
            {
                line.Foreground = _brushes.Of(ThemePalette.Critical);
            }
            body.Children.Add(line);
        }
        switch (page.State)
        {
            case LabelsListState.Loading:
                var loading = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
                loading.Children.Add(new ProgressRing { IsActive = true, Width = 16, Height = 16 });
                loading.Children.Add(new TextBlock { Text = L10n.LabelsLoading() });
                AutomationProperties.SetAutomationId(loading, "LabelsLoading");
                body.Children.Add(loading);
                break;
            case LabelsListState.NotConnected:
                body.Children.Add(RulesNote(L10n.LabelsNotConnected(), "LabelsNotConnected"));
                break;
            case LabelsListState.NotOffered:
                body.Children.Add(RulesNote(L10n.LabelsNotOffered(), "LabelsNotOffered"));
                break;
            case LabelsListState.Failed:
                body.Children.Add(RulesNote(L10n.LabelsReadFailed(), "LabelsReadFailed"));
                body.Children.Add(ControlComponents.Button(
                    L10n.LabelsTryAgain(), page.Refresh, "LabelsTryAgain",
                    () => _model.ChangeLabels(new LabelsIntent.Refresh()), AccentButton(), quiet: _labelsHold));
                break;
            case LabelsListState.Listed:
                LabelsList(body, page, words);
                break;
        }
    }

    /// <summary>The selected account's labels, those waiting to be made, New label and Refresh.</summary>
    private void LabelsList(StackPanel body, LabelsPage page, LabelsWords words)
    {
        if (page.Kept == LabelsKept.Device)
        {
            body.Children.Add(RulesNote(L10n.LabelsKeptOnDevice(), "LabelsKeptOnDevice"));
        }
        var list = new StackPanel { Spacing = CardSpacing };
        AutomationProperties.SetAutomationId(list, "LabelsList");
        if (page.Labels.Length == 0 && page.Creating.Length == 0)
        {
            list.Children.Add(RulesNote(L10n.LabelsEmpty(), "LabelsEmpty"));
        }
        foreach (var row in page.Labels)
        {
            list.Children.Add(Choice(LabelRowView(row, page, words)));
        }
        for (var at = 0; at < page.Creating.Length; at++)
        {
            var waiting = new StackPanel { Spacing = 2 };
            waiting.Children.Add(new TextBlock { Text = page.Creating[at] });
            waiting.Children.Add(RulesNote(L10n.LabelsWaiting(), $"LabelCreating_{at}_Waiting"));
            AutomationProperties.SetAutomationId(waiting, $"LabelCreating_{at}");
            list.Children.Add(Choice(waiting));
        }
        body.Children.Add(list);
        var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        if (page.Add is { } add && page.Selected is { } account)
        {
            actions.Children.Add(ControlComponents.Button(L10n.LabelsNew(), add, "LabelsNew", async () =>
            {
                if (await AskLabelNameAsync(L10n.LabelsNew(), L10n.LabelsCreate(), string.Empty, account, null) is { } name)
                {
                    _model.ChangeLabels(new LabelsIntent.Create(name, null));
                }
            }, quiet: _labelsHold));
        }
        actions.Children.Add(ControlComponents.Button(
            L10n.LabelsRefresh(), page.Refresh, "LabelsRefresh", () => _model.ChangeLabels(new LabelsIntent.Refresh()),
            quiet: _labelsHold));
        body.Children.Add(actions);
    }

    /// <summary>One label: its swatch and name, "Waiting for the account" while a change to it
    /// waits, and Rename, Colour and Delete where the row offers them.</summary>
    private Grid LabelRowView(LabelRow row, LabelsPage page, LabelsWords words)
    {
        var look = row.Look;
        var id = $"Label_{look.Id}";
        var grid = new Grid { ColumnSpacing = 12 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        AutomationProperties.SetAutomationId(grid, id);
        grid.Children.Add(Dot(look.Light, look.Dark, 14));
        var name = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
        var title = new TextBlock { Text = look.Name, TextTrimming = TextTrimming.CharacterEllipsis };
        AutomationProperties.SetAutomationId(title, id + "_Name");
        name.Children.Add(title);
        if (row.Waiting)
        {
            name.Children.Add(RulesNote(L10n.LabelsWaiting(), id + "_Waiting"));
        }
        Grid.SetColumn(name, 1);
        grid.Children.Add(name);
        var controls = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        if (row.Rename is { } rename && page.Selected is { } account)
        {
            controls.Children.Add(ControlComponents.IconButton("\uE8AC", L10n.LabelsRename(), rename, id + "_Rename", async () =>
            {
                if (await AskLabelNameAsync(L10n.LabelsRename(), L10n.LabelsRename(), look.Name, account, look.Id) is { } named)
                {
                    _model.ChangeLabels(new LabelsIntent.Rename(look.Id, named));
                }
            }, _labelsHold));
        }
        if (row.Recolour is { } recolour)
        {
            Button? anchor = null;
            var colour = ControlComponents.IconButton("\uE790", L10n.LabelsColour(), recolour, id + "_Colour", () =>
            {
                if (anchor is not null)
                {
                    LabelColours(look, page.Colours, words).ShowAt(anchor);
                }
            }, _labelsHold);
            anchor = (Button)colour.Children[0];
            controls.Children.Add(colour);
        }
        if (row.Delete is { } delete)
        {
            var (question, message) = words.Delete(look.Name, page.DeleteNote);
            var confirm = new ConfirmDialog(_questions, question, message, L10n.LabelsDelete(), id + "_DeleteAsk", yes =>
            {
                _labelsDeleting = null;
                if (yes)
                {
                    _model.ChangeLabels(new LabelsIntent.Delete(look.Id));
                }
            });
            controls.Children.Add(ControlComponents.IconButton("\uE74D", L10n.LabelsDelete(), delete, id + "_Delete", () =>
            {
                _labelsDeleting = look.Id;
                confirm.Show();
            }, _labelsHold));
            confirm.Enabled = delete.Enabled;
            if (_labelsDeleting == look.Id)
            {
                confirm.Show();
            }
        }
        Grid.SetColumn(controls, 2);
        grid.Children.Add(controls);
        return grid;
    }

    /// <summary>The colours the account takes, each said by its place among them and never by its
    /// value, the label's own marked as selected; then No colour.</summary>
    private Flyout LabelColours(LabelLook look, LabelPaletteColour[] colours, LabelsWords words)
    {
        var flyout = new Flyout();
        var grid = new VariableSizedWrapGrid { Orientation = Orientation.Horizontal, MaximumRowsOrColumns = 10, ItemWidth = 40, ItemHeight = 40 };
        AutomationProperties.SetAutomationId(grid, "LabelColours");
        var selected = LabelsPageRules.ColourAt(colours, look.Colour);
        void Pick(string? colour)
        {
            flyout.Hide();
            if (LabelsPageRules.Recolours(look.Colour, colour))
            {
                _model.ChangeLabels(new LabelsIntent.Recolour(look.Id, colour));
            }
        }
        for (var at = 0; at < colours.Length; at++)
        {
            var colour = colours[at].Colour;
            var swatch = new ToggleButton
            {
                Content = Dot(colours[at].Light, colours[at].Dark, 20),
                IsChecked = at == selected,
                Width = 36,
                Height = 36,
                Padding = new Thickness(0),
            };
            var said = words.Colour(at, colours.Length);
            AutomationProperties.SetName(swatch, said);
            AutomationProperties.SetAutomationId(swatch, $"LabelColour_{at}");
            ToolTipService.SetToolTip(swatch, said);
            // Checked and Unchecked rather than Click, so a toggle through UI Automation, as
            // assistive technology makes one, picks too; added once the box shows its state.
            swatch.Checked += (_, _) => Pick(colour);
            swatch.Unchecked += (_, _) => Pick(colour);
            grid.Children.Add(swatch);
        }
        var panel = new StackPanel { Spacing = 8 };
        panel.Children.Add(grid);
        var none = new ToggleButton { Content = L10n.LabelsColourNone(), IsChecked = look.Colour is null };
        AutomationProperties.SetAutomationId(none, "LabelColourNone");
        none.Checked += (_, _) => Pick(null);
        none.Unchecked += (_, _) => Pick(null);
        panel.Children.Add(none);
        flyout.Content = panel;
        return flyout;
    }

    /// <summary>A swatch as a dot in the page's theme, now and after a change, for the eye only:
    /// the row or button beside it is named.</summary>
    private Ellipse Dot(Swatch light, Swatch dark, double size)
    {
        var dot = new Ellipse
        {
            Width = size,
            Height = size,
            Fill = _brushes.Of(isDark => CalendarColors.Parse((isDark ? dark : light).Background)),
            Stroke = _brushes.Of(isDark => CalendarColors.Parse((isDark ? dark : light).Border)),
            StrokeThickness = 1,
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetAccessibilityView(dot, AccessibilityView.Raw);
        return dot;
    }
}
