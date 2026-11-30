// Settings → Automatic replies' page as the core's AutomaticRepliesPage draws it
// (docs/automatic-replies.md rules 1 to 13): the account picker with Refresh, a lasting outcome as a
// line, the selected account's state or its form with exactly the fields the account holds, why
// Save is held, Save and Discard. Every control is the record's, drawn through the control
// components and held quietly while work is quick (docs/waiting.md rule 8); a field the record
// leaves out is not drawn.

using System.Linq;
using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;
using PageRules = Allodia.Mailcal.Services.RulesPageRules;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    private void DrawAutomaticReplies(RepliesParts parts, AutomaticRepliesPage page, AutomaticRepliesWords words)
    {
        var top = AutomaticRepliesPageRules.Top(page);
        var browser = RepliesBrowser(page);
        if (!parts.Drawn || parts.TopDrawn is not { } drawn || !PageRules.Same(top, drawn.Page) || !PageRules.Same(browser, drawn.Browser))
        {
            parts.TopDrawn = (top, browser);
            Redraw(parts.Top, slot => DrawRepliesTop(slot, page, words));
        }
        var form = page.State is AutomaticRepliesState.Read ? page.Form : null;
        parts.Form.Visibility = form is null ? Visibility.Collapsed : Visibility.Visible;
        if (form is not null)
        {
            DrawRepliesForm(parts, page.Selected, form, words);
        }
        parts.Drawn = true;
    }

    private void DrawRepliesForm(RepliesParts parts, string? account, AutomaticReplyForm form, AutomaticRepliesWords words)
    {
        var head = AutomaticRepliesPageRules.Head(form, _model.Use24Hour);
        if (!PageRules.Same(head, parts.HeadDrawn))
        {
            parts.HeadDrawn = head;
            Redraw(parts.Head, slot => slot.Children.Add(RepliesHead(form, words)));
        }
        DrawRepliesSubject(parts, account, form.Subject);
        DrawRepliesMessage(parts, form.Message);
        if (!parts.Drawn || !PageRules.Same(form.Audience, parts.AudienceDrawn))
        {
            parts.AudienceDrawn = form.Audience;
            Redraw(parts.Audience, slot =>
            {
                if (form.Audience is { } audience)
                {
                    slot.Children.Add(RepliesAudience(audience, words));
                }
            });
        }
        var actions = AutomaticRepliesPageRules.Actions(form);
        if (!PageRules.Same(actions, parts.ActionsDrawn))
        {
            parts.ActionsDrawn = actions;
            Redraw(parts.Actions, slot => DrawRepliesActions(slot, form, words));
        }
    }

    /// <summary>The picker with Refresh beside it, the outcome, and the state.</summary>
    private void DrawRepliesTop(StackPanel slot, AutomaticRepliesPage page, AutomaticRepliesWords words)
    {
        if (page.State is AutomaticRepliesState.NoAccounts)
        {
            slot.Children.Add(RulesNote(L10n.AutomaticRepliesNoAccounts(), "AutomaticRepliesNoAccounts"));
            return;
        }
        var picker = ControlComponents.ComboBox(
            L10n.AutomaticRepliesAccount(),
            page.Accounts.Select(words.Account).ToArray(),
            Array.FindIndex(page.Accounts, account => account.AccountId == page.Selected),
            page.Picker,
            "AutomaticRepliesAccount",
            at =>
            {
                var account = page.Accounts[at].AccountId;
                AfterReplyTyping(() => _model.ChangeAutomaticReplies(new AutomaticRepliesIntent.SelectAccount(account)));
            },
            _repliesHold);
        var (label, control) = TakeLabel(picker);
        var beside = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        beside.Children.Add(control);
        // Beside the account it reads again, once its reply is read; after a failed re-read its
        // Try again stands in for it.
        if (page.State is AutomaticRepliesState.Read && page.ReadFailed is null)
        {
            beside.Children.Add(ControlComponents.Button(
                L10n.AutomaticRepliesRefresh(), page.Refresh, "AutomaticRepliesRefresh",
                () => AfterReplyTyping(() => _model.ChangeAutomaticReplies(new AutomaticRepliesIntent.Refresh())), quiet: _repliesHold));
        }
        slot.Children.Add(Card("", label, null, beside));
        if (page.Outcome is { Transient: false } outcome)
        {
            slot.Children.Add(RepliesLines(
                words.Outcome(outcome), AutomaticRepliesWords.IsFailure(outcome), "AutomaticRepliesOutcome"));
        }
        switch (page.State)
        {
            case AutomaticRepliesState.Loading:
                var loading = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
                loading.Children.Add(new ProgressRing { IsActive = true, Width = 16, Height = 16 });
                loading.Children.Add(new TextBlock { Text = L10n.AutomaticRepliesLoading() });
                AutomationProperties.SetAutomationId(loading, "AutomaticRepliesLoading");
                slot.Children.Add(loading);
                break;
            case AutomaticRepliesState.NotConnected:
                slot.Children.Add(RulesNote(L10n.AutomaticRepliesNotConnected(), "AutomaticRepliesNotConnected"));
                break;
            case AutomaticRepliesState.NotOffered:
                slot.Children.Add(RulesNote(L10n.AutomaticRepliesNotOffered(), "AutomaticRepliesNotOffered"));
                break;
            case AutomaticRepliesState.Failed failed:
                var group = Group("", L10n.AutomaticRepliesReadFailed(), words.Failure(failed.Failure), RepliesFailedControls(page));
                AutomationProperties.SetAutomationId(group, "AutomaticRepliesFailed");
                slot.Children.Add(group);
                break;
            case AutomaticRepliesState.Read when page.ReadFailed is { } failure:
                // The reply as last read stays below, with what was typed on it.
                slot.Children.Add(RepliesLines([words.ReadAgainFailed(failure)], true, "AutomaticRepliesReadAgainFailed"));
                slot.Children.Add(RepliesFailedControls(page));
                break;
        }
    }

    /// <summary>Try again, and the remedy the page offers beside it where Try again cannot help.</summary>
    private StackPanel RepliesFailedControls(AutomaticRepliesPage page)
    {
        var panel = new StackPanel { Spacing = 8 };
        if (page.Remedy == AutomaticRepliesRemedy.SignInAgain && page.Selected is { } account)
        {
            panel.Children.Add(RulesNote(L10n.AutomaticRepliesSignInAgainHint(), "AutomaticRepliesSignInAgainHint"));
            // The account page's own sign-in, which replaces one still out, so a press is never
            // refused; where it waits is the line beneath, with its Cancel.
            panel.Children.Add(ControlComponents.Button(
                L10n.AutomaticRepliesSignInAgain(), new ControlState(true, false), "AutomaticRepliesSignInAgain",
                () => _model.SignIn(account, []), AccentButton()));
            if (_model.AccountsSnapshot().Accounts.FirstOrDefault(entry => entry.Id == account) is { } entry
                && BrowserWaiting(entry, RepliesBrowser(page)) is { } waiting)
            {
                panel.Children.Add(waiting);
            }
        }
        panel.Children.Add(ControlComponents.Button(
            L10n.AutomaticRepliesTryAgain(), page.Refresh, "AutomaticRepliesTryAgain",
            () => AfterReplyTyping(() => _model.ChangeAutomaticReplies(new AutomaticRepliesIntent.Refresh())),
            page.Remedy is null ? AccentButton() : null, quiet: _repliesHold));
        return panel;
    }

    /// <summary>The switch, whether the reply is being sent now, and the window's two ends.</summary>
    private Border RepliesHead(AutomaticReplyForm form, AutomaticRepliesWords words)
    {
        var panel = new StackPanel { Spacing = 12 };
        panel.Children.Add(ControlComponents.TitleSwitch(
            L10n.AutomaticRepliesSwitch(), null, form.Enabled, form.Switch, "AutomaticRepliesSwitch", "AutomaticRepliesSwitchRow",
            () => _model.ChangeAutomaticReply(new AutomaticReplyChange.SetEnabled(!form.Enabled)), _repliesHold));
        if (form.SendingNow)
        {
            panel.Children.Add(RulesNote(L10n.AutomaticRepliesSendingNow(), "AutomaticRepliesSendingNow"));
        }
        var today = DateOnly.FromDateTime(_model.WallClock());
        foreach (var (bound, moment, id) in new[]
        {
            (AutomaticReplyBound.Start, form.Start, "AutomaticRepliesStart"),
            (AutomaticReplyBound.End, form.End, "AutomaticRepliesEnd"),
        })
        {
            if (moment is not null)
            {
                panel.Children.Add(ControlComponents.Moment(
                    words.Bound(bound), moment, today, _model.Use24Hour, id,
                    day => _model.ChangeAutomaticReply(new AutomaticReplyChange.SetDate(bound, day)),
                    time => _model.ChangeAutomaticReply(new AutomaticReplyChange.SetTime(bound, time)),
                    _repliesHold));
            }
        }
        return Choice(panel);
    }

    /// <summary>The subject's field, made when the account shown gets one and followed in place
    /// after, so what is typed keeps its caret.</summary>
    private void DrawRepliesSubject(RepliesParts parts, string? account, AutomaticReplyText? subject)
    {
        if (subject is null)
        {
            parts.SubjectField = null;
            parts.Subject.Children.Clear();
            return;
        }
        if (parts.SubjectField is { } field && parts.SubjectAccount == account)
        {
            field.Follow(subject.Text);
            field.Hold(subject.Control, _repliesHold);
            return;
        }
        var live = ControlComponents.LiveTextBox(
            L10n.AutomaticRepliesSubject(), null, subject.Text, subject.Control, "AutomaticRepliesSubject",
            text => _model.ChangeAutomaticReply(new AutomaticReplyChange.SetSubject(text)), _repliesHold);
        live.Box.HorizontalAlignment = HorizontalAlignment.Stretch;
        parts.SubjectField = live;
        parts.SubjectAccount = account;
        var panel = new StackPanel { Spacing = 4 };
        panel.Children.Add(new TextBlock { Text = L10n.AutomaticRepliesSubject() });
        panel.Children.Add(Description(L10n.AutomaticRepliesSubjectHint()));
        panel.Children.Add(live.Box);
        Redraw(parts.Subject, slot => slot.Children.Add(Choice(panel)));
    }

    /// <summary>The message's editor, made with the first form and followed after; held while the
    /// message is.</summary>
    private void DrawRepliesMessage(RepliesParts parts, AutomaticReplyMessage message)
    {
        if (_replyEditor is { } editor)
        {
            editor.Follow(message);
        }
        else
        {
            editor = new AutomaticReplyEditor(
                _model, message, DispatcherQueue, _brushes.Of(ThemePalette.ControlStroke), _model.ChangeAutomaticReply);
            _replyEditor = editor;
            var panel = new StackPanel { Spacing = 8 };
            panel.Children.Add(new TextBlock { Text = L10n.AutomaticRepliesMessage() });
            panel.Children.Add(editor.View);
            parts.Message.Children.Add(Choice(panel));
        }
        editor.Hold(message.Control, _repliesHold);
    }

    private Border RepliesAudience(AutomaticReplyAudiencePicker audience, AutomaticRepliesWords words) =>
        LabelledRow(ControlComponents.ComboBox(
            L10n.AutomaticRepliesAudience(),
            audience.Offered.Select(words.Audience).ToArray(),
            Array.IndexOf(audience.Offered, audience.Selected),
            audience.Control,
            "AutomaticRepliesAudience",
            at => _model.ChangeAutomaticReply(new AutomaticReplyChange.SetAudience(audience.Offered[at])),
            _repliesHold));

    /// <summary>Why Save is held, then Discard and Save. Each sends once what was typed in the
    /// message has reached the form.</summary>
    private void DrawRepliesActions(StackPanel slot, AutomaticReplyForm form, AutomaticRepliesWords words)
    {
        if (form.Refusal is { } refusal)
        {
            slot.Children.Add(RepliesLines([words.Refusal(refusal)], true, "AutomaticRepliesRefusal"));
        }
        var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, HorizontalAlignment = HorizontalAlignment.Right };
        if (form.Discard is { } discard)
        {
            line.Children.Add(ControlComponents.Button(
                L10n.AutomaticRepliesDiscard(), discard, "AutomaticRepliesDiscard",
                () => AfterReplyTyping(() => _model.ChangeAutomaticReplies(new AutomaticRepliesIntent.Discard())),
                quiet: _repliesHold));
        }
        var save = ControlComponents.Button(
            L10n.AutomaticRepliesSave(), form.Save, "AutomaticRepliesSave",
            () => AfterReplyTyping(() => _model.ChangeAutomaticReplies(new AutomaticRepliesIntent.Save())),
            AccentButton(), quiet: _repliesHold);
        if (form.Refusal is { } held)
        {
            AutomationProperties.SetHelpText(save.Children[0], words.Refusal(held));
        }
        line.Children.Add(save);
        slot.Children.Add(line);
    }

    /// <summary>Lines of what the page says, drawn as an error where something did not go as asked.</summary>
    private StackPanel RepliesLines(IReadOnlyList<string> said, bool failed, string automationId)
    {
        var lines = new StackPanel { Spacing = 2 };
        for (var at = 0; at < said.Count; at++)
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
}
