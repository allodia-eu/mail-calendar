// The rule editor's rows (docs/mail-rules.md rules 13 to 17): a condition or exception with its
// kind, operator, header field and values, and an action with its kind, folder and addresses. What
// a row takes (a folder picker, addresses, a size in KB) is the record's to say, never the kind's.

using System.Linq;
using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    private sealed partial class RuleEditorView
    {
        private void ConditionRows(
            RuleConditionList list, RuleConditionRow[] rows, RuleEditor record, ControlState fields, RulesWords words)
        {
            var kinds = list == RuleConditionList.Conditions ? record.ConditionKinds : record.ExceptionKinds;
            var menu = RulesPageRules.Menu(kinds, record.ExpertConditionKinds);
            for (var at = 0; at < rows.Length; at++)
            {
                _form.Children.Add(ConditionRow(list, at, rows[at], menu, record, fields, words));
            }
        }

        private Border ConditionRow(
            RuleConditionList list, int index, RuleConditionRow row, KindMenu<RuleConditionKind> menu, RuleEditor record,
            ControlState fields, RulesWords words)
        {
            var prefix = ConditionId(list, index);
            var at = (uint)index;
            var part = ConditionPart(list, index);
            var title = words.Part(part);
            var kind = ControlComponents.MenuButton(
                title, words.ConditionKind(row.Kind), KindEntries(menu, words.ConditionKind), fields, prefix + "_Kind",
                entry => Change(new RuleEditorChange.SetConditionKind(list, at, KindAt(menu, entry))), _hold);
            var remove = list == RuleConditionList.Conditions
                ? L10n.RulesRemoveCondition(RulesWords.Counted(at))
                : L10n.RulesRemoveException(RulesWords.Counted(at));
            var card = RowCard(prefix, title, kind, remove, fields, () => Change(new RuleEditorChange.RemoveCondition(list, at)));
            if (row.Operators.Length >= 2)
            {
                var operators = row.Operators;
                card.Children.Add(ControlComponents.MenuButton(
                    title,
                    row.Operator is { } op ? words.Operator(op) : words.Operator(operators[0]),
                    operators.Select(each => new MenuEntry(words.Operator(each))).ToArray(),
                    fields,
                    prefix + "_Operator",
                    pick => Change(new RuleEditorChange.SetOperator(list, at, operators[pick])),
                    _hold));
            }
            else if (row.Operator is { } only)
            {
                card.Children.Add(new TextBlock { Text = words.Operator(only) });
            }
            if (row.Header is { } header)
            {
                card.Children.Add(Field(prefix + "_Header", L10n.RulesHeaderName(), header.Text, header.Refusal, fields, words,
                    text => Change(new RuleEditorChange.SetHeader(list, at, text))));
            }
            var label = row.SizeUnit is null ? L10n.RulesValue() : L10n.RulesSize();
            for (var value = 0; value < row.Values.Length; value++)
            {
                var number = (uint)value;
                card.Children.Add(Field(
                    $"{prefix}_Value_{value}", label, row.Values[value].Text, row.Values[value].Refusal, fields, words,
                    text => Change(new RuleEditorChange.SetValue(list, at, number, text)),
                    row.CanRemoveValue ? L10n.RulesRemoveValue(RulesWords.Counted(number)) : null,
                    () => Change(new RuleEditorChange.RemoveValue(list, at, number))));
            }
            if (row.SizeUnit is { } unit)
            {
                card.Children.Add(ControlComponents.MenuButton(
                    L10n.RulesSizeUnit(),
                    words.SizeUnit(unit),
                    RulesWords.SizeUnits.Select(each => new MenuEntry(words.SizeUnit(each))).ToArray(),
                    fields,
                    prefix + "_Unit",
                    pick => Change(new RuleEditorChange.SetSizeUnit(list, at, RulesWords.SizeUnits[pick])),
                    _hold));
            }
            if (row.CanAddValue)
            {
                var count = row.Values.Length;
                card.Children.Add(Add(L10n.RulesAddValue(), fields, prefix + "_AddValue", () =>
                {
                    _owedField = $"{prefix}_Value_{count}";
                    Change(new RuleEditorChange.AddValue(list, at));
                }));
            }
            var framed = Framed(card, prefix);
            DrawProblems(prefix, RulesPageRules.Of(record.Problems, part), words);
            return framed;
        }

        private Border ActionRow(
            int index, RuleActionRow row, KindMenu<RuleActionKind> menu, RuleEditor record, ControlState fields, RulesWords words)
        {
            var prefix = $"RuleAction_{index}";
            var at = (uint)index;
            var part = new RulePart.Action(at);
            var title = words.Part(part);
            var kind = ControlComponents.MenuButton(
                title, words.ActionKind(row.Kind), KindEntries(menu, words.ActionKind), fields, prefix + "_Kind",
                entry => Change(new RuleEditorChange.SetActionKind(at, KindAt(menu, entry))), _hold);
            var card = RowCard(prefix, title, kind, L10n.RulesRemoveAction(RulesWords.Counted(at)), fields,
                () => Change(new RuleEditorChange.RemoveAction(at)));
            if (row.Destructive)
            {
                card.Children.Add(_dialog.RulesWarning(L10n.RulesActionDeleteWarning(), prefix + "_DeleteWarning"));
            }
            if (row.TakesFolder)
            {
                var folders = record.Folders;
                var chosen = folders.FirstOrDefault(folder => folder.Key == row.Folder);
                // Only the folders are picks: "Choose a folder" is what the picker shows while none
                // is chosen, never a pick that would show no folder while the core keeps one.
                card.Children.Add(ControlComponents.MenuButton(
                    title,
                    chosen is null ? words.UnchosenFolder(row) : words.FolderPath(chosen),
                    folders.Select(folder => new MenuEntry(words.Folder(folder), Indent: (int)folder.Depth)).ToArray(),
                    fields,
                    prefix + "_Folder",
                    pick => Change(new RuleEditorChange.SetFolder(at, folders[pick].Key)),
                    _hold));
                var needs = Error(L10n.RulesNeedsFolder(), prefix + "_NeedsFolder");
                needs.Visibility = row.NeedsFolder ? Visibility.Visible : Visibility.Collapsed;
                _needsFolder[index] = needs;
                card.Children.Add(needs);
            }
            if (row.TakesLabels)
            {
                LabelPickers(card, prefix, at, title, row, record.Labels, fields);
            }
            for (var address = 0; address < row.Addresses.Length; address++)
            {
                var number = (uint)address;
                card.Children.Add(Field(
                    $"{prefix}_Address_{address}", L10n.RulesAddress(), row.Addresses[address].Text, row.Addresses[address].Refusal,
                    fields, words,
                    text => Change(new RuleEditorChange.SetAddress(at, number, text)),
                    row.CanRemoveAddress ? L10n.RulesRemoveAddress(RulesWords.Counted(number)) : null,
                    () => Change(new RuleEditorChange.RemoveAddress(at, number))));
            }
            if (row.CanAddAddress)
            {
                var count = row.Addresses.Length;
                card.Children.Add(Add(L10n.RulesAddAddress(), fields, prefix + "_AddAddress", () =>
                {
                    _owedField = $"{prefix}_Address_{count}";
                    Change(new RuleEditorChange.AddAddress(at));
                }));
            }
            var framed = Framed(card, prefix);
            DrawProblems(prefix, RulesPageRules.Of(record.Problems, part), words);
            return framed;
        }

        /// <summary>Apply label's labels (docs/mail-rules.md): a picker each, offering the labels the
        /// account's rules may apply, with Remove where the row has more than one, then Add label.
        /// A row still to choose one says so beneath; the account's own refusal beside Archive is
        /// among the row's problems.</summary>
        private void LabelPickers(
            StackPanel card, string prefix, uint at, string title, RuleActionRow row, RuleLabel[] offered, ControlState fields)
        {
            var entries = offered.Select(label => new MenuEntry(label.Name)).ToArray();
            for (var index = 0; index < row.Labels.Length; index++)
            {
                var number = (uint)index;
                var label = row.Labels[index];
                var picker = ControlComponents.MenuButton(
                    title, label.Chosen ? label.Name : L10n.RulesChooseLabel(), entries, fields, $"{prefix}_Label_{index}",
                    pick => Change(new RuleEditorChange.SetLabel(at, number, offered[pick].Id)), _hold);
                if (!row.CanRemoveLabel)
                {
                    card.Children.Add(picker);
                    continue;
                }
                var line = new Grid { ColumnSpacing = 4 };
                line.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                line.Children.Add(picker);
                var remove = ControlComponents.IconButton(
                    "\uE711", L10n.RulesRemoveLabel(RulesWords.Counted(number)), fields, $"{prefix}_Label_{index}_Remove",
                    () => Change(new RuleEditorChange.RemoveLabel(at, number)), _hold);
                Grid.SetColumn(remove, 1);
                line.Children.Add(remove);
                card.Children.Add(line);
            }
            if (row.NeedsLabel)
            {
                card.Children.Add(Error(L10n.RulesNeedsLabel(), prefix + "_NeedsLabel"));
            }
            if (row.CanAddLabel)
            {
                card.Children.Add(Add(L10n.RulesAddLabel(), fields, prefix + "_AddLabel", () => Change(new RuleEditorChange.AddLabel(at))));
            }
        }
    }
}
