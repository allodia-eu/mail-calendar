// Settings → Rules' page as the core's RulesPage draws it (docs/mail-rules.md rules 1 to 11): the
// account picker, the selected account's state or its rules with exactly the controls each row
// offers, New rule, and a lasting outcome as a line. Every control is the record's, drawn through
// the control components and held quietly while work is quick (docs/waiting.md rule 8); a control
// the record leaves out is not drawn.

using System.Linq;
using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Dialogs;

public sealed partial class SettingsDialog
{
    private void DrawRulesPage(StackPanel body, RulesPage page, RulesWords words)
    {
        if (page.State is RulesListState.NoAccounts)
        {
            body.Children.Add(RulesNote(L10n.RulesNoAccounts(), "RulesNoAccounts"));
            return;
        }
        body.Children.Add(ControlComponents.ComboBox(
            L10n.RulesAccount(),
            page.Accounts.Select(words.Account).ToArray(),
            Array.FindIndex(page.Accounts, account => account.AccountId == page.Selected),
            page.Picker,
            "RulesAccount",
            at => _model.ChangeRules(new RulesIntent.SelectAccount(page.Accounts[at].AccountId)),
            _rulesHold));
        if (page.Outcome is { Transient: false } outcome)
        {
            body.Children.Add(RulesOutcomeLines(outcome, words, "RulesOutcome"));
        }
        switch (page.State)
        {
            case RulesListState.Loading:
                body.Children.Add(RulesLoading());
                break;
            case RulesListState.NotConnected:
                body.Children.Add(RulesNote(L10n.RulesNotConnected(), "RulesNotConnected"));
                break;
            case RulesListState.NotOffered:
                body.Children.Add(RulesNote(L10n.RulesNotOffered(), "RulesNotOffered"));
                break;
            case RulesListState.Failed failed:
                body.Children.Add(Group(L10n.RulesReadFailed(), words.Failure(failed.Failure), RulesFailedControls(page)));
                break;
            case RulesListState.Listed:
                RulesList(body, page, words);
                break;
        }
    }

    private static StackPanel RulesLoading()
    {
        var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        line.Children.Add(new ProgressRing { IsActive = true, Width = 16, Height = 16 });
        line.Children.Add(new TextBlock { Text = L10n.RulesLoading() });
        AutomationProperties.SetAutomationId(line, "RulesLoading");
        return line;
    }

    /// <summary>Try again, and the remedy the page offers beside it where Try again cannot help.</summary>
    private StackPanel RulesFailedControls(RulesPage page)
    {
        var panel = new StackPanel { Spacing = 8 };
        if (page.Remedy == RulesRemedy.SignInAgain && page.Selected is { } account)
        {
            panel.Children.Add(RulesNote(L10n.RulesSignInAgainHint(), "RulesSignInAgainHint"));
            // The account page's own sign-in, which replaces one still out, so a press is never
            // refused; where it waits is the line beneath, with its Cancel.
            panel.Children.Add(ControlComponents.Button(
                L10n.RulesSignInAgain(), new ControlState(true, false), "RulesSignInAgain", () => _model.SignIn(account, []),
                AccentButton()));
            if (_model.AccountsSnapshot().Accounts.FirstOrDefault(entry => entry.Id == account) is { } entry
                && BrowserWaiting(entry, RulesBrowser(page)) is { } waiting)
            {
                panel.Children.Add(waiting);
            }
        }
        panel.Children.Add(ControlComponents.Button(
            L10n.RulesTryAgain(), page.Refresh, "RulesTryAgain", () => _model.ChangeRules(new RulesIntent.Refresh()),
            page.Remedy is null ? AccentButton() : null, quiet: _rulesHold));
        return panel;
    }

    /// <summary>The selected account's rules, in the server's order, with Refresh and New rule.</summary>
    private void RulesList(StackPanel body, RulesPage page, RulesWords words)
    {
        if (page.Inactive)
        {
            body.Children.Add(RulesNote(L10n.RulesInactive(), "RulesInactive"));
        }
        var refresh = ControlComponents.Button(
            L10n.RulesRefresh(), page.Refresh, "RulesRefresh", () => _model.ChangeRules(new RulesIntent.Refresh()),
            quiet: _rulesHold);
        refresh.HorizontalAlignment = HorizontalAlignment.Right;
        body.Children.Add(refresh);
        var list = new StackPanel { Spacing = 0 };
        AutomationProperties.SetAutomationId(list, "RulesList");
        if (page.Rules.Length == 0)
        {
            list.Children.Add(RulesNote(L10n.RulesEmpty(), "RulesEmpty"));
        }
        for (var at = 0; at < page.Rules.Length; at++)
        {
            list.Children.Add(RuleRowView(page.Rules[at], at, words));
        }
        body.Children.Add(new Border
        {
            Child = list,
            BorderBrush = _brushes.Of(ThemePalette.ControlStroke),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(4),
            Padding = new Thickness(12, 4, 12, 4),
        });
        if (page.Add is { } add)
        {
            body.Children.Add(ControlComponents.Button(
                L10n.RulesNew(), add, "RulesNew", () => _model.ChangeRules(new RulesIntent.New()), quiet: _rulesHold));
        }
    }

    /// <summary>One rule: its title with "Off" beside it, what it does, what the server says of it,
    /// its controls, and the question Delete asks.</summary>
    private StackPanel RuleRowView(RuleRow rule, int at, RulesWords words)
    {
        var row = new StackPanel { Spacing = 4, Padding = new Thickness(0, 8, 0, 8) };
        if (at > 0)
        {
            row.BorderBrush = _brushes.Of(ThemePalette.ControlStroke);
            row.BorderThickness = new Thickness(0, 1, 0, 0);
        }
        AutomationProperties.SetAutomationId(row, $"RuleRow_{at}");
        var id = $"Rule_{rule.Key}";
        var title = words.Title(rule.Name, rule.Summary);
        // Beside the title, so switching a rule does not change the row's height.
        var off = rule.Enabled ? null : L10n.RulesOff();
        row.Children.Add(rule.Toggle is { } toggle
            ? ControlComponents.TitleSwitch(
                title, off, rule.Enabled, toggle, RuleControlId(rule.Key, "Toggle"), id,
                () => _model.ChangeRules(new RulesIntent.Toggle(rule.Id)), _rulesHold)
            : ControlComponents.Titled(title, off, id));
        if (rule.Summary is { } summary)
        {
            var lines = new StackPanel { Spacing = 0 };
            var said = words.Summary(summary);
            for (var line = 0; line < said.Length; line++)
            {
                var text = new TextBlock { Text = said[line], TextWrapping = TextWrapping.Wrap, Opacity = 0.8 };
                AutomationProperties.SetAutomationId(text, $"{id}_Summary_{line}");
                lines.Children.Add(text);
            }
            row.Children.Add(lines);
        }
        if (rule.MadeElsewhere)
        {
            row.Children.Add(RulesNote(L10n.RulesMadeElsewhere(), id + "_MadeElsewhere"));
        }
        if (rule.InError)
        {
            row.Children.Add(RulesWarning(L10n.RulesInError(), id + "_InError"));
        }
        if (rule.ReadOnly)
        {
            row.Children.Add(RulesNote(L10n.RulesReadOnly(), id + "_ReadOnly"));
        }
        var confirm = new ConfirmPanel(
            words.DeleteTitle(rule.Name),
            L10n.RulesDeleteMessage(),
            L10n.RulesDeleteConfirm(),
            id + "_DeleteAsk",
            yes =>
            {
                _rulesDeleting = null;
                if (yes)
                {
                    _model.ChangeRules(new RulesIntent.Delete(rule.Id));
                }
            });
        if (RuleRowControls(rule, confirm) is { } controls)
        {
            row.Children.Add(controls);
        }
        // Held while another change runs, as Delete is; still asked when the page is drawn again.
        confirm.Enabled = rule.Delete is { Enabled: true };
        if (_rulesDeleting == rule.Key)
        {
            confirm.Show();
        }
        row.Children.Add(confirm.Element);
        return row;
    }

    /// <summary>The row's controls, each only where the record offers it; none, nothing.</summary>
    private Grid? RuleRowControls(RuleRow rule, ConfirmPanel confirm)
    {
        if (rule.Edit is null && rule.MoveUp is null && rule.MoveDown is null && rule.Delete is null)
        {
            return null;
        }
        var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        void Add(ControlState? control, string glyph, string name, string which, RulesIntent intent)
        {
            if (control is { } state)
            {
                line.Children.Add(ControlComponents.IconButton(
                    glyph, name, state, RuleControlId(rule.Key, which), () => _model.ChangeRules(intent), _rulesHold));
            }
        }
        Add(rule.Edit, "", L10n.RulesEdit(), "Edit", new RulesIntent.Edit(rule.Id));
        Add(rule.MoveUp, "", L10n.RulesMoveUp(), "Up", new RulesIntent.MoveUp(rule.Id));
        Add(rule.MoveDown, "", L10n.RulesMoveDown(), "Down", new RulesIntent.MoveDown(rule.Id));
        var controls = new Grid();
        controls.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        controls.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        controls.Children.Add(line);
        if (rule.Delete is { } delete)
        {
            // Asked first, beneath the row: a nested ContentDialog is not allowed here.
            var button = ControlComponents.IconButton("", L10n.RulesDelete(), delete, RuleControlId(rule.Key, "Delete"), () =>
            {
                _rulesDeleting = rule.Key;
                confirm.Show();
            }, _rulesHold);
            Grid.SetColumn(button, 1);
            controls.Children.Add(button);
        }
        return controls;
    }

    /// <summary>What a change came to, a line each, drawn as an error where it did not go as asked.</summary>
    private StackPanel RulesOutcomeLines(RulesOutcome outcome, RulesWords words, string automationId)
    {
        var failed = RulesWords.IsFailure(outcome);
        var lines = new StackPanel { Spacing = 2 };
        var said = words.Outcome(outcome);
        for (var at = 0; at < said.Length; at++)
        {
            var text = new TextBlock { Text = said[at], TextWrapping = TextWrapping.Wrap };
            AutomationProperties.SetAutomationId(text, $"{automationId}_{at}");
            if (failed)
            {
                text.Foreground = _brushes.Of(ThemePalette.Critical);
            }
            lines.Children.Add(text);
        }
        return lines;
    }

    /// <summary>A plain line of explanation under or between controls.</summary>
    private static TextBlock RulesNote(string text, string automationId)
    {
        var note = new TextBlock { Text = text, TextWrapping = TextWrapping.Wrap, Opacity = 0.7 };
        AutomationProperties.SetAutomationId(note, automationId);
        return note;
    }

    /// <summary>A warning under its glyph: a rule the server marks in error, an action that
    /// deletes mail for good. Said once, through the line's own text.</summary>
    private StackPanel RulesWarning(string text, string automationId)
    {
        var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        var glyph = new FontIcon { Glyph = "", FontSize = 14, Foreground = _brushes.Of(ThemePalette.Critical) };
        AutomationProperties.SetAccessibilityView(glyph, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        line.Children.Add(glyph);
        var said = new TextBlock { Text = text, TextWrapping = TextWrapping.Wrap, Foreground = _brushes.Of(ThemePalette.Critical) };
        AutomationProperties.SetAutomationId(said, automationId);
        line.Children.Add(said);
        return line;
    }
}
