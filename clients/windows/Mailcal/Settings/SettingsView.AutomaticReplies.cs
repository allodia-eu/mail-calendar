// Settings → Automatic replies (docs/automatic-replies.md): the core's page, read again on every
// Surface.AutomaticReplies and Surface.Settings signal. Opening the category asks every account
// again. The page is drawn in parts, each drawn again only when its part of the record moved, so a
// field being typed in keeps its caret and the message's editor is never rebuilt: it is made once
// a form is first drawn and lives until the page is left, sending what was typed before it goes.

using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    private const string AutomaticRepliesTag = "automatic-replies";

    // The page's parts while it is shown, top to bottom, and what each was last drawn from.
    private RepliesParts? _replies;

    // Quick work draws nothing disabled on the page (docs/waiting.md rule 8).
    private readonly QuietHold _repliesHold = new();
    private RulesOutcomeSerials? _repliesSaid;

    // A redraw waits while one of the page's lists is open.
    private bool _repliesWaiting;

    // The message's editor, from the first form drawn until the page is left.
    private AutomaticReplyEditor? _replyEditor;

    private void WatchAutomaticReplies()
    {
        _model.AutomaticRepliesChanged += OnAutomaticRepliesChanged;
        Closed += (_, _) => _model.AutomaticRepliesChanged -= OnAutomaticRepliesChanged;
        Closed += (_, _) => LeaveAutomaticReplies();
    }

    /// <summary>Whether the page holds the message's editor, which a closing window waits for.</summary>
    internal bool HoldsReplyEditor => _replyEditor is not null;

    /// <summary>Sends what was typed in the message's editor to the form; done once it is there.</summary>
    internal Task FlushReplyEditorAsync() => _replyEditor?.FlushAsync() ?? Task.CompletedTask;

    /// <summary>The page left, or Settings closed: the editor sends what was typed, then goes.</summary>
    private void LeaveAutomaticReplies()
    {
        _ = _replyEditor?.CloseAsync();
        _replyEditor = null;
        _replies = null;
        _repliesWaiting = false;
        _repliesHold.Stop();
    }

    private UIElement BuildAutomaticReplies()
    {
        _model.AutomaticRepliesPageOpened();
        var parts = new RepliesParts();
        AutomationProperties.SetAutomationId(parts.Body, "AutomaticRepliesPage");
        _replies = parts;
        FollowAutomaticReplies();
        return parts.Body;
    }

    private void OnAutomaticRepliesChanged()
    {
        if (!_rebuilding && CurrentCategory() == AutomaticRepliesTag && _replies is not null)
        {
            FollowAutomaticReplies();
        }
    }

    /// <summary>Brings the page to the core's record, part by part.</summary>
    private void FollowAutomaticReplies()
    {
        if (_replies is not { } parts || _model.AutomaticRepliesPage() is not { } page)
        {
            return;
        }
        SayRepliesOutcome(page);
        if (OpenList(parts.Body) is { } open)
        {
            WaitForRepliesList(open);
            return;
        }
        _repliesHold.Follow(AutomaticRepliesPageRules.Runs(page), DispatcherQueue, () =>
        {
            // Drawn held through FollowAutomaticReplies, which waits while a list is open.
            if (_replies is { } shown)
            {
                shown.Forget();
                FollowAutomaticReplies();
            }
        });
        DrawAutomaticReplies(parts, page, new AutomaticRepliesWords(AutomaticRepliesCatalog.App()));
    }

    /// <summary>Says a new outcome once: a passing notice for a confirmation, else to assistive
    /// technology beside the line the page draws.</summary>
    private void SayRepliesOutcome(AutomaticRepliesPage page)
    {
        _repliesSaid ??= new RulesOutcomeSerials(page.Outcome?.Serial);
        if (page.Outcome is not { } outcome || !_repliesSaid.FreshReply(outcome))
        {
            return;
        }
        var said = string.Join("\n", new AutomaticRepliesWords(AutomaticRepliesCatalog.App()).Outcome(outcome));
        if (outcome.Transient)
        {
            ShowPassing(said);
        }
        else if (_replies is { } parts)
        {
            Announce(parts.Body, said);
        }
    }

    /// <summary>The browser sign-in out for the account shown, while the page offers Sign in again.</summary>
    private BrowserSignIn? RepliesBrowser(AutomaticRepliesPage page) =>
        page.Remedy is null ? null : _model.BrowserSignInNow() is { } browser && browser.Account == page.Selected ? browser : null;

    /// <summary>Runs <paramref name="send"/> once what was typed in the message has reached the
    /// form: Save writes it, and another account, Discard or a read bringing other words would
    /// leave it behind.</summary>
    private void AfterReplyTyping(Action send)
    {
        if (_replyEditor is { } editor)
        {
            editor.FlushThen(send);
        }
        else
        {
            send();
        }
    }

    /// <summary>Draws <paramref name="slot"/> again with <paramref name="draw"/>, the focus kept on
    /// the control in it that held it.</summary>
    private void Redraw(StackPanel slot, Action<StackPanel> draw)
    {
        var focused = FocusedId() is { } id && Find(slot, id) is not null ? id : null;
        slot.Children.Clear();
        draw(slot);
        if (focused is null)
        {
            return;
        }
        _ = DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () =>
        {
            if (Find(slot, focused) is { IsEnabled: true } control)
            {
                control.Focus(FocusState.Programmatic);
            }
        });
    }

    /// <summary>Follows again once the open list closes, once however many signals arrive
    /// meanwhile.</summary>
    private void WaitForRepliesList(Action<Action> whenClosed)
    {
        if (_repliesWaiting)
        {
            return;
        }
        _repliesWaiting = true;
        whenClosed(() =>
        {
            _repliesWaiting = false;
            _ = DispatcherQueue.TryEnqueue(() =>
            {
                if (CurrentCategory() == AutomaticRepliesTag)
                {
                    FollowAutomaticReplies();
                }
            });
        });
    }

    /// <summary>The page's parts, top to bottom, and what each was last drawn from.</summary>
    private sealed class RepliesParts
    {
        internal StackPanel Body { get; } = new() { Spacing = 16 };

        /// <summary>The picker, Refresh, the outcome and the state.</summary>
        internal StackPanel Top { get; } = new() { Spacing = 16 };

        /// <summary>The form, while there is one.</summary>
        internal StackPanel Form { get; } = new() { Spacing = CardSpacing, Visibility = Visibility.Collapsed };

        internal StackPanel Head { get; } = new() { Spacing = CardSpacing };

        internal StackPanel Subject { get; } = new() { Spacing = CardSpacing };

        /// <summary>The message: its heading and the editor, which is never drawn again.</summary>
        internal StackPanel Message { get; } = new() { Spacing = 8 };

        internal StackPanel Audience { get; } = new() { Spacing = CardSpacing };

        internal StackPanel Actions { get; } = new() { Spacing = 8 };

        internal (AutomaticRepliesPage Page, BrowserSignIn? Browser)? TopDrawn { get; set; }

        internal FormHead? HeadDrawn { get; set; }

        /// <summary>The subject's field while it is drawn; it follows what is typed in place.</summary>
        internal LiveText? SubjectField { get; set; }

        /// <summary>The account the subject's field was made for.</summary>
        internal string? SubjectAccount { get; set; }

        internal AutomaticReplyAudiencePicker? AudienceDrawn { get; set; }

        internal FormActions? ActionsDrawn { get; set; }

        internal bool Drawn { get; set; }

        internal RepliesParts()
        {
            Form.Children.Add(Head);
            Form.Children.Add(Subject);
            Form.Children.Add(Message);
            Form.Children.Add(Audience);
            Form.Children.Add(Actions);
            Body.Children.Add(Top);
            Body.Children.Add(Form);
        }

        /// <summary>Every part is drawn again on the next follow: the held look has turned.</summary>
        internal void Forget()
        {
            Drawn = false;
            HeadDrawn = null;
            AudienceDrawn = null;
            ActionsDrawn = null;
        }
    }
}
