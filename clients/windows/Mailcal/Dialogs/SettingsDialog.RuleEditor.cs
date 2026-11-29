// The rule editor (docs/mail-rules.md rules 12 to 21), drawn from the core's RuleEditor in place of
// the Rules page while the core holds one open. Each edit is sent as a RuleEditorChange the moment
// it is made, and the record read back is drawn: in place while only what was typed, the refusals,
// the problems and the controls moved, so a field is never rewritten under the caret, and drawn
// again whole, keeping the focus, when a row or a kind changed. Save and Cancel are the core's
// controls, in the bar above the detail; the editor closes when the core says it has.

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
    private RuleEditorView OpenRuleEditor(RuleEditor record)
    {
        var view = new RuleEditorView(this, record);
        // The editor opens at its top, wherever the page was scrolled to.
        _detailScroller?.ChangeView(null, 0, null, disableAnimation: true);
        view.Follow(record);
        view.FocusFirstField();
        return view;
    }

    /// <summary>The open editor, which follows every read of the core's until the core closes it.</summary>
    private sealed partial class RuleEditorView
    {
        private readonly SettingsDialog _dialog;
        private readonly StackPanel _body;
        private readonly TextBlock _title = new() { FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center };
        private readonly StackPanel _buttons = new() { Orientation = Orientation.Horizontal, Spacing = 8 };
        private readonly ConfirmPanel _asks;
        private readonly StackPanel _preview = new() { Spacing = 0 };
        private readonly StackPanel _notices = new() { Spacing = 4 };
        private readonly StackPanel _form = new() { Spacing = 12 };
        private readonly QuietHold _hold = new();
        private readonly RulesOutcomeSerials _said;
        private RuleEditor? _drawn;
        private (ControlState Save, ControlState Cancel, RuleSaveQuestion? Asks)? _drawnControls;

        internal RuleEditorView(SettingsDialog dialog, RuleEditor record)
        {
            _dialog = dialog;
            _said = new RulesOutcomeSerials(record.Outcome?.Serial);
            _asks = new ConfirmPanel(
                L10n.RulesDeletePermanentlyConfirmTitle(),
                L10n.RulesActionDeleteWarning(),
                L10n.RulesDeletePermanentlyConfirm(),
                "RuleSaveAsks",
                yes =>
                {
                    if (yes)
                    {
                        Send(new RulesIntent.Save(true));
                    }
                });
            var bar = new Grid { ColumnSpacing = 8 };
            bar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            bar.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            AutomationProperties.SetAutomationId(_title, "RuleEditorTitle");
            AutomationProperties.SetHeadingLevel(_title, Microsoft.UI.Xaml.Automation.Peers.AutomationHeadingLevel.Level2);
            bar.Children.Add(_title);
            Grid.SetColumn(_buttons, 1);
            bar.Children.Add(_buttons);
            dialog._detailBar.Children.Clear();
            dialog._detailBar.Children.Add(bar);
            dialog._detailBar.Children.Add(_asks.Element);
            dialog._detailBar.Visibility = Visibility.Visible;

            _body = dialog._rulesBody!;
            _body.Children.Clear();
            var preview = new Border
            {
                Child = _preview,
                Background = dialog._brushes.Of(ThemePalette.CardBackground),
                BorderBrush = dialog._brushes.Of(ThemePalette.ControlStroke),
                BorderThickness = new Thickness(1),
                CornerRadius = new CornerRadius(4),
                Padding = new Thickness(12),
            };
            _body.Children.Add(preview);
            _body.Children.Add(_notices);
            _body.Children.Add(_form);
        }

        private void Send(RulesIntent intent) => _dialog._model.ChangeRules(intent);

        private void Change(RuleEditorChange change) => Send(new RulesIntent.Change(change));

        /// <summary>Brings the editor to a read of the core's record.</summary>
        internal void Follow(RuleEditor record)
        {
            _hold.Follow(record.Save.Running, _dialog.DispatcherQueue, () =>
            {
                // Drawn again held, through FollowRules, which waits while a list is open.
                if (_dialog._ruleEditor == this)
                {
                    _drawn = null;
                    _drawnControls = null;
                    _dialog.FollowRules();
                }
            });
            var words = RulesWordsNow();
            DrawControls(record);
            DrawPreview(record, words);
            DrawNotices(record, words);
            if (record.Outcome is { } outcome && _said.Fresh(outcome))
            {
                var said = string.Join("\n", words.Outcome(outcome));
                if (outcome.Transient)
                {
                    _dialog.ShowPassing(said);
                }
                else
                {
                    Announce(_notices, said);
                }
            }
            if (_drawn is not null && RulesPageRules.Same(RulesPageRules.Shape(_drawn), RulesPageRules.Shape(record)))
            {
                UpdateFields(record, words);
                _drawn = record;
                return;
            }
            if (OpenList(_form) is { } open)
            {
                _dialog.WaitForList(open);
                return;
            }
            Draw(record);
        }

        /// <summary>Draws the form again whole, with the focus back on the control that held it.</summary>
        private void Draw(RuleEditor record)
        {
            var focused = _dialog.FocusedId();
            _title.Text = record.IsNew ? L10n.RulesEditorNewTitle() : L10n.RulesEditorEditTitle();
            _form.Children.Clear();
            DrawForm(record, RulesWordsNow());
            _drawn = record;
            // The field an Add made takes the focus once the record holds it.
            if (_owedField is { } owed && _fields.ContainsKey(owed))
            {
                _owedField = null;
                FocusLater(owed);
            }
            else if (focused is not null && focused.StartsWith("Rule", StringComparison.Ordinal))
            {
                FocusLater(focused);
            }
        }

        // The field an Add asked for, owed the focus once the record holds it.
        private string? _owedField;

        /// <summary>The name field where the record offers one, else the first condition's first
        /// value, else the first field drawn.</summary>
        internal void FocusFirstField()
        {
            foreach (var id in new[] { "RuleName", "RuleCondition_0_Value_0", "RuleCondition_0_Header" })
            {
                if (FieldIds.Contains(id))
                {
                    FocusLater(id);
                    return;
                }
            }
        }

        private void FocusLater(string id) =>
            _dialog.DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () =>
            {
                var root = (DependencyObject)_dialog._detailBar.Parent ?? _body;
                if (Find(root, id) is { IsEnabled: true } control)
                {
                    control.Focus(FocusState.Programmatic);
                    // A field drawn again takes its caret at the end of what is typed, not before it.
                    if (control is TextBox box)
                    {
                        box.SelectionStart = box.Text.Length;
                    }
                }
            });

        /// <summary>Draws Save and Cancel from the core's, when they moved. Save keeps the focus
        /// across its save: Cancel, which is never held, holds it while Save cannot.</summary>
        private void DrawControls(RuleEditor record)
        {
            var now = (record.Save, record.Cancel, record.SaveAsks);
            if (_drawnControls == now)
            {
                return;
            }
            _drawnControls = now;
            var owed = _dialog.FocusedId() is "RuleSave" or "RuleCancel";
            _buttons.Children.Clear();
            _buttons.Children.Add(ControlComponents.Button(
                L10n.RulesCancel(), record.Cancel, "RuleCancel", () => Send(new RulesIntent.Cancel())));
            var asks = record.SaveAsks;
            _buttons.Children.Add(ControlComponents.Button(L10n.RulesSave(), record.Save, "RuleSave", () =>
            {
                // A rule that deletes mail for good is saved only once the person has said so.
                if (asks == RuleSaveQuestion.DeletesMail)
                {
                    _asks.Show();
                }
                else
                {
                    Send(new RulesIntent.Save(false));
                }
            }, AccentButton(), quiet: _hold));
            _asks.Enabled = record.Save.Enabled;
            if (owed)
            {
                FocusLater(record.Save.Enabled || record.Save.Running ? "RuleSave" : "RuleCancel");
            }
        }

        /// <summary>The rule as it stands, in the words a page row's summary uses.</summary>
        private void DrawPreview(RuleEditor record, RulesWords words)
        {
            _preview.Children.Clear();
            var lines = words.Summary(record.Preview);
            for (var at = 0; at < lines.Length; at++)
            {
                var line = new TextBlock { Text = lines[at], TextWrapping = TextWrapping.Wrap };
                AutomationProperties.SetAutomationId(line, $"RulePreview_{at}");
                _preview.Children.Add(line);
            }
        }

        /// <summary>What the last save came to, that the rules could not be read again, and what
        /// the account would not keep of the rule as a whole. Said here and never on the page too.</summary>
        private void DrawNotices(RuleEditor record, RulesWords words)
        {
            _notices.Children.Clear();
            if (record.Outcome is { Transient: false } outcome)
            {
                _notices.Children.Add(_dialog.RulesOutcomeLines(outcome, words, "RuleEditorOutcome"));
            }
            if (record.ReadFailure is { } failure)
            {
                _notices.Children.Add(Error(L10n.RulesEditorReadFailed(), "RuleEditorReadFailed"));
                _notices.Children.Add(Error(words.Failure(failure), "RuleEditorReadFailedWhy"));
            }
            var whole = record.Problems.Where(loss => RulesPageRules.OfWholeRule(loss.Part)).ToArray();
            if (whole.Length > 0)
            {
                _notices.Children.Add(Error(L10n.RulesProblemsHeading(), "RuleEditorProblems"));
                for (var at = 0; at < whole.Length; at++)
                {
                    _notices.Children.Add(Error(words.Loss(whole[at]), $"RuleEditorProblem_{at}"));
                }
            }
            _notices.Visibility = _notices.Children.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        }

        private TextBlock Error(string text, string automationId)
        {
            var line = new TextBlock { Text = text, TextWrapping = TextWrapping.Wrap, Foreground = _dialog._brushes.Of(ThemePalette.Critical) };
            AutomationProperties.SetAutomationId(line, automationId);
            return line;
        }
    }
}
