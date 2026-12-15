// The rule editor's form (docs/mail-rules.md rules 12 to 17), in the order a person reads it: the
// name and the switch where the record carries them, then When, Except when and Then under their
// glyphs, and the stop switch under "More options" while it is off. A row draws what its record
// carries and sends one RuleEditorChange per edit; every pick it offers is one the record lists.
// What moves while the shape stays (a field's text, its refusal, a row's problems) is kept here
// and drawn in place.

using System.Linq;
using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    private sealed partial class RuleEditorView
    {
        private readonly Dictionary<string, (LiveText Live, TextBlock Refusal)> _fields = [];
        private readonly Dictionary<string, StackPanel> _rowProblems = [];
        private readonly Dictionary<int, TextBlock> _needsFolder = [];
        private TextBlock? _noAction;
        private bool _moreOpen;

        private IReadOnlyCollection<string> FieldIds => _fields.Keys;

        private void DrawForm(RuleEditor record, RulesWords words)
        {
            _fields.Clear();
            _rowProblems.Clear();
            _needsFolder.Clear();
            var fields = record.Fields with { Running = false };
            if (record.Name is { } name)
            {
                var field = Field("RuleName", L10n.RulesName(), name, record.NameRefusal, fields, words, text => Change(new RuleEditorChange.SetName(text)));
                _fields["RuleName"].Live.Box.PlaceholderText = L10n.RulesNamePlaceholder();
                _form.Children.Add(field);
            }
            if (record.Enabled is { } on)
            {
                _form.Children.Add(ControlComponents.Switch(
                    L10n.RulesEnabled(), on, fields, "RuleEnabled", value => Change(new RuleEditorChange.SetEnabled(value)), _hold));
            }

            UIElement? mode = record.MatchAny is { } any
                ? ControlComponents.MenuButton(
                    L10n.RulesConditionsHeading(),
                    any ? L10n.RulesMatchAny() : L10n.RulesMatchAll(),
                    [new MenuEntry(L10n.RulesMatchAll()), new MenuEntry(L10n.RulesMatchAny())],
                    fields, "RuleMode", at => Change(new RuleEditorChange.SetMatchAny(at == 1)), _hold)
                : null;
            _form.Children.Add(Section("", L10n.RulesConditionsHeading(), "RuleWhen", mode));
            if (record.Conditions.Length == 0)
            {
                _form.Children.Add(RulesNote(L10n.RulesNoConditions(), "RuleNoConditions"));
            }
            ConditionRows(RuleConditionList.Conditions, record.Conditions, record, fields, words);
            if (record.AddCondition is { } addCondition)
            {
                _form.Children.Add(Add(L10n.RulesAddCondition(), addCondition, "RuleAddCondition",
                    () => Change(new RuleEditorChange.AddCondition(RuleConditionList.Conditions))));
            }

            // An empty exception list is its Add button alone; the section appears once it holds one.
            if (record.Exceptions is { Length: > 0 } exceptions)
            {
                _form.Children.Add(Section("", L10n.RulesExceptionsHeading(), "RuleExcept", null));
                ConditionRows(RuleConditionList.Exceptions, exceptions, record, fields, words);
            }
            if (record.AddException is { } addException)
            {
                _form.Children.Add(Add(L10n.RulesAddException(), addException, "RuleAddException",
                    () => Change(new RuleEditorChange.AddCondition(RuleConditionList.Exceptions))));
            }

            _form.Children.Add(Section("", L10n.RulesActionsHeading(), "RuleThen", null));
            for (var at = 0; at < record.Actions.Length; at++)
            {
                // The label picker is not drawn here yet: Apply label is offered to no row, and a
                // row that already is one keeps its kind in its menu.
                var own = record.Actions[at].Kind;
                var actions = RulesPageRules.Menu(
                    record.Actions[at].Kinds.Where(kind => kind != RuleActionKind.ApplyLabel || own == RuleActionKind.ApplyLabel).ToArray(),
                    record.ExpertActionKinds);
                _form.Children.Add(ActionRow(at, record.Actions[at], actions, record, fields, words));
            }
            _noAction = Error(L10n.RulesNoAction(), "RuleNoAction");
            _noAction.Visibility = record.NoAction ? Visibility.Visible : Visibility.Collapsed;
            _form.Children.Add(_noAction);
            if (record.AddAction is { } addAction)
            {
                _form.Children.Add(Add(L10n.RulesAddAction(), addAction, "RuleAddAction", () => Change(new RuleEditorChange.AddAction())));
            }

            if (record.Stop is { } stop)
            {
                var toggle = ControlComponents.Switch(
                    L10n.RulesStop(), stop, fields, "RuleStop", value => Change(new RuleEditorChange.SetStop(value)), _hold);
                if (record.StopExpert)
                {
                    _form.Children.Add(MoreOptions(toggle));
                }
                else
                {
                    _form.Children.Add(toggle);
                }
            }
        }

        /// <summary>A collapsed "More options" section, opened by its own button; it stays open
        /// across the editor's redraws.</summary>
        private StackPanel MoreOptions(UIElement content)
        {
            var panel = new StackPanel { Spacing = 8 };
            var label = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            label.Children.Add(new TextBlock { Text = L10n.RulesMoreOptions() });
            var chevron = new FontIcon { Glyph = _moreOpen ? "" : "", FontSize = 12 };
            label.Children.Add(chevron);
            var button = new Button { Content = label };
            AutomationProperties.SetName(button, L10n.RulesMoreOptions());
            AutomationProperties.SetAutomationId(button, "RuleMoreOptions");
            content.Visibility = _moreOpen ? Visibility.Visible : Visibility.Collapsed;
            button.Click += (_, _) =>
            {
                _moreOpen = !_moreOpen;
                content.Visibility = _moreOpen ? Visibility.Visible : Visibility.Collapsed;
                chevron.Glyph = _moreOpen ? "" : "";
            };
            panel.Children.Add(button);
            panel.Children.Add(content);
            return panel;
        }

        /// <summary>A section's heading under its glyph, with its own choice at its end where it
        /// has one.</summary>
        private static Grid Section(string glyph, string text, string automationId, UIElement? choice)
        {
            var row = new Grid { ColumnSpacing = 8, Margin = new Thickness(0, 8, 0, 0) };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var icon = new FontIcon { Glyph = glyph, FontSize = 16, VerticalAlignment = VerticalAlignment.Center };
            AutomationProperties.SetAccessibilityView(icon, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
            row.Children.Add(icon);
            var heading = new TextBlock { Text = text, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center };
            AutomationProperties.SetHeadingLevel(heading, Microsoft.UI.Xaml.Automation.Peers.AutomationHeadingLevel.Level3);
            AutomationProperties.SetAutomationId(heading, automationId);
            Grid.SetColumn(heading, 1);
            row.Children.Add(heading);
            if (choice is FrameworkElement chosen)
            {
                Grid.SetColumn(chosen, 2);
                row.Children.Add(chosen);
            }
            return row;
        }

        /// <summary>"Add …": starts no work, so it is never drawn running.</summary>
        private StackPanel Add(string label, ControlState control, string automationId, Action add) =>
            ControlComponents.Button(label, control with { Running = false }, automationId, add, quiet: _hold);

        /// <summary>A field of the editor with its refusal beneath it, kept so a read of the same
        /// shape draws them in place.</summary>
        private StackPanel Field(
            string id, string label, string text, RuleValueRefusal? refusal, ControlState fields, RulesWords words,
            Action<string> type, string? remove = null, Action? removing = null)
        {
            var live = ControlComponents.LiveTextBox(label, label, text, fields, id, type, _hold);
            var said = Error(string.Empty, id + "_Refusal");
            _fields[id] = (live, said);
            ShowRefusal(said, refusal, words);
            var panel = new StackPanel { Spacing = 2 };
            if (remove is null || removing is null)
            {
                panel.Children.Add(live.Box);
            }
            else
            {
                var line = new Grid { ColumnSpacing = 4 };
                line.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                line.Children.Add(live.Box);
                var button = ControlComponents.IconButton("", remove, fields, id + "_Remove", removing, _hold);
                button.VerticalAlignment = VerticalAlignment.Bottom;
                Grid.SetColumn(button, 1);
                line.Children.Add(button);
                panel.Children.Add(line);
            }
            panel.Children.Add(said);
            return panel;
        }

        private static void ShowRefusal(TextBlock said, RuleValueRefusal? refusal, RulesWords words)
        {
            said.Text = refusal is { } why ? words.Refusal(why) : string.Empty;
            said.Visibility = refusal is null ? Visibility.Collapsed : Visibility.Visible;
        }

        /// <summary>Draws what moved while the form kept its shape: the texts typed elsewhere,
        /// the refusals, each row's problems, a folder still to choose and a rule without an action.</summary>
        private void UpdateFields(RuleEditor record, RulesWords words)
        {
            void Follow(string id, RuleValue? value)
            {
                if (value is not null && _fields.TryGetValue(id, out var field))
                {
                    field.Live.Follow(value.Text);
                    field.Live.Hold(record.Fields with { Running = false }, _hold);
                    ShowRefusal(field.Refusal, value.Refusal, words);
                }
            }
            if (record.Name is { } name)
            {
                Follow("RuleName", new RuleValue(name, record.NameRefusal));
            }
            foreach (var (list, rows) in new[] { (RuleConditionList.Conditions, record.Conditions), (RuleConditionList.Exceptions, record.Exceptions ?? []) })
            {
                for (var at = 0; at < rows.Length; at++)
                {
                    var prefix = ConditionId(list, at);
                    Follow(prefix + "_Header", rows[at].Header);
                    for (var value = 0; value < rows[at].Values.Length; value++)
                    {
                        Follow($"{prefix}_Value_{value}", rows[at].Values[value]);
                    }
                    DrawProblems(prefix, RulesPageRules.Of(record.Problems, ConditionPart(list, at)), words);
                }
            }
            for (var at = 0; at < record.Actions.Length; at++)
            {
                var row = record.Actions[at];
                for (var address = 0; address < row.Addresses.Length; address++)
                {
                    Follow($"RuleAction_{at}_Address_{address}", row.Addresses[address]);
                }
                if (_needsFolder.TryGetValue(at, out var needs))
                {
                    needs.Visibility = row.NeedsFolder ? Visibility.Visible : Visibility.Collapsed;
                }
                DrawProblems($"RuleAction_{at}", RulesPageRules.Of(record.Problems, new RulePart.Action((uint)at)), words);
            }
            if (_noAction is not null)
            {
                _noAction.Visibility = record.NoAction ? Visibility.Visible : Visibility.Collapsed;
            }
        }

        /// <summary>What the account would not keep of the row named <paramref name="prefix"/>, beside it.</summary>
        private void DrawProblems(string prefix, RuleLoss[] problems, RulesWords words)
        {
            if (!_rowProblems.TryGetValue(prefix, out var panel))
            {
                return;
            }
            panel.Children.Clear();
            for (var at = 0; at < problems.Length; at++)
            {
                panel.Children.Add(Error(words.LossReason(problems[at].Reason), $"{prefix}_Problem_{at}"));
            }
        }

        private static string ConditionId(RuleConditionList list, int at) =>
            list == RuleConditionList.Conditions ? $"RuleCondition_{at}" : $"RuleException_{at}";

        private static RulePart ConditionPart(RuleConditionList list, int at) =>
            list == RuleConditionList.Conditions ? new RulePart.Condition((uint)at) : new RulePart.Exception((uint)at);

        /// <summary>A kind picker's entries: the common kinds, then "More options" and the expert ones.</summary>
        private static List<MenuEntry> KindEntries<T>(KindMenu<T> menu, Func<T, string> word)
        {
            var entries = menu.Kinds.Select(kind => new MenuEntry(word(kind))).ToList();
            if (menu.MoreFrom is { } from)
            {
                entries.Insert(from, new MenuEntry(L10n.RulesMoreOptions(), Heading: true));
            }
            return entries;
        }

        /// <summary>The kind an entry of <see cref="KindEntries"/> picks.</summary>
        private static T KindAt<T>(KindMenu<T> menu, int entry) =>
            menu.Kinds[menu.MoreFrom is { } from && entry > from ? entry - 1 : entry];

        /// <summary>A row's frame, its number above its kind picker and the button that removes it.</summary>
        private StackPanel RowCard(string prefix, string title, DropDownButton kind, string remove, ControlState fields, Action removing)
        {
            var card = new StackPanel { Spacing = 6 };
            AutomationProperties.SetAutomationId(card, prefix);
            card.Children.Add(new TextBlock { Text = title, Opacity = 0.8 });
            var line = new Grid { ColumnSpacing = 4 };
            line.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            line.Children.Add(kind);
            var button = ControlComponents.IconButton("", remove, fields, prefix + "_Remove", removing, _hold);
            Grid.SetColumn(button, 1);
            line.Children.Add(button);
            card.Children.Add(line);
            return card;
        }

        private Border Framed(StackPanel card, string prefix)
        {
            var problems = new StackPanel { Spacing = 2 };
            _rowProblems[prefix] = problems;
            card.Children.Add(problems);
            return new Border
            {
                Child = card,
                BorderBrush = _dialog._brushes.Of(ThemePalette.ControlStroke),
                BorderThickness = new Thickness(1),
                CornerRadius = new CornerRadius(4),
                Padding = new Thickness(12),
            };
        }
    }
}
