// Settings → Rules (docs/mail-rules.md): the page and the editor are the core's records, read again
// on every Surface.Rules and Surface.Settings signal. Opening the category asks the accounts again
// and leaving it (or Settings) says so; the editor, while the core holds one open, is drawn in place
// of the page, in this dialog's detail, since WinUI allows no ContentDialog inside another, with its
// Save and Cancel in the bar above the detail so they stay in view as the form scrolls. The page is
// drawn again only when its record moved, and never under an open list; the focus is put back on
// the control that held it, found by the rule's key rather than its place.

using System.Linq;
using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Dialogs;

public sealed partial class SettingsDialog
{
    private const string RulesTag = "rules";

    // Above the detail, the open rule editor's title, Cancel and Save; collapsed otherwise.
    private readonly StackPanel _detailBar = new() { Spacing = 8, Visibility = Visibility.Collapsed, Margin = new Thickness(0, 0, 0, 8) };

    // A confirmation that needs no reading, over the foot of the detail: it takes no room, so
    // nothing on the page moves (docs/mail-rules.md rule 21).
    private readonly InfoBar _passing = new()
    {
        IsClosable = false,
        Severity = InfoBarSeverity.Success,
        VerticalAlignment = VerticalAlignment.Bottom,
        Margin = new Thickness(8),
    };

    private DispatcherQueueTimer? _passingTimer;

    // The page's container while Rules is shown, and what it was last drawn from: the page, and
    // the browser sign-in its Sign in again started.
    private StackPanel? _rulesBody;
    private RulesPage? _rulesDrawn;
    private BrowserSignIn? _rulesBrowserDrawn;

    // Whether the core has been told the page is open since it was last left.
    private bool _rulesOpened;

    // Quick work draws nothing disabled on the page (docs/waiting.md rule 8).
    private readonly QuietHold _rulesHold = new();
    private RulesOutcomeSerials? _rulesSaid;
    private readonly RulesFocusReturn _rulesFocus = new();

    // The control owed the focus once it can take it, by automation id.
    private string? _rulesOwedFocus;

    // The rule whose deletion is being asked about inline, by its key: its id changes with each
    // listing, and a read again must not close the question.
    private string? _rulesDeleting;

    // A redraw waits while one of the page's lists is open.
    private bool _rulesWaiting;

    // The editor while the core holds one open and Rules is shown.
    private RuleEditorView? _ruleEditor;

    /// <summary>The detail column: the editor's bar above the scrolling detail, and the passing
    /// notice over the detail's foot.</summary>
    private Grid DetailColumn(ScrollViewer scroller)
    {
        var column = new Grid();
        column.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        column.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        Grid.SetColumn(column, 1);
        AutomationProperties.SetAutomationId(_detailBar, "SettingsDetailBar");
        column.Children.Add(_detailBar);
        Grid.SetRow(scroller, 1);
        column.Children.Add(scroller);
        AutomationProperties.SetAutomationId(_passing, "SettingsPassingNotice");
        Grid.SetRow(_passing, 1);
        column.Children.Add(_passing);
        return column;
    }

    private void ClearDetailBar()
    {
        _detailBar.Children.Clear();
        _detailBar.Visibility = Visibility.Collapsed;
        _passing.IsOpen = false;
    }

    /// <summary>Shows <paramref name="text"/> over the detail's foot for a few seconds, and says it.</summary>
    private void ShowPassing(string text)
    {
        _passing.Message = text;
        _passing.IsOpen = true;
        Announce(_passing, text);
        _passingTimer?.Stop();
        _passingTimer = DispatcherQueue.CreateTimer();
        _passingTimer.Interval = TimeSpan.FromSeconds(4);
        _passingTimer.IsRepeating = false;
        _passingTimer.Tick += (timer, _) =>
        {
            timer.Stop();
            _passing.IsOpen = false;
        };
        _passingTimer.Start();
    }

    /// <summary>Says <paramref name="text"/> to assistive technology once.</summary>
    private static void Announce(UIElement from, string text)
    {
        var peer = FrameworkElementAutomationPeer.FromElement(from) ?? FrameworkElementAutomationPeer.CreatePeerForElement(from);
        peer?.RaiseNotificationEvent(
            AutomationNotificationKind.Other, AutomationNotificationProcessing.ImportantMostRecent, text, "rules-outcome");
    }

    private void WatchRules()
    {
        _model.RulesChanged += OnRulesChanged;
        Closed += (_, _) => _model.RulesChanged -= OnRulesChanged;
        Closed += (_, _) => LeaveRules();
    }

    /// <summary>The page left, or Settings closed: the core is told, and an editor open on it is
    /// closed without writing, as its Cancel would (never held: one pressed during a save closes
    /// the editor once the save ends).</summary>
    private void LeaveRules()
    {
        if (_rulesOpened)
        {
            _rulesOpened = false;
            _model.RulesPageClosed();
        }
        if (_model.RuleEditor() is not null)
        {
            _model.ChangeRules(new RulesIntent.Cancel());
        }
        _ruleEditor = null;
        _rulesBody = null;
        _rulesDrawn = null;
        _rulesDeleting = null;
        _rulesWaiting = false;
        _rulesHold.Stop();
    }

    private UIElement BuildRules()
    {
        if (!_rulesOpened)
        {
            _rulesOpened = true;
            _model.RulesPageOpened();
        }
        _rulesBody = new StackPanel { Spacing = 16 };
        AutomationProperties.SetAutomationId(_rulesBody, "RulesPage");
        FollowRules();
        return _rulesBody;
    }

    private void OnRulesChanged()
    {
        if (!_rebuilding && CurrentCategory() == RulesTag && _rulesBody is not null)
        {
            FollowRules();
        }
    }

    /// <summary>Brings the page, and the editor open on it, to the core's records.</summary>
    private void FollowRules()
    {
        if (_rulesBody is null || _model.RulesPage() is not { } page)
        {
            return;
        }
        var editor = _model.RuleEditor();
        var focus = _rulesFocus.Follow(editor is not null, page.FocusAfterEditor, page.Rules.Select(rule => rule.Key).ToArray());
        if (editor is not null)
        {
            if (_ruleEditor is null)
            {
                _rulesDeleting = null;
                _ruleEditor = OpenRuleEditor(editor);
            }
            else
            {
                _ruleEditor.Follow(editor);
            }
            return;
        }
        if (_ruleEditor is not null)
        {
            _ruleEditor = null;
            ClearDetailBar();
            _rulesDrawn = null;
            _rulesOwedFocus = focus is { Length: > 0 } key ? RuleControlId(key, "Edit") : "RulesNew";
        }
        SayRulesOutcome(page);
        if (_rulesDrawn is not null && RulesPageRules.Same(page, _rulesDrawn)
            && RulesPageRules.Same(RulesBrowser(page), _rulesBrowserDrawn))
        {
            return;
        }
        if (OpenList(_rulesBody) is { } open)
        {
            WaitForList(open);
            return;
        }
        DrawRules(page);
    }

    /// <summary>Says a new outcome once: a passing notice for a confirmation, else to assistive
    /// technology beside the line the page draws.</summary>
    private void SayRulesOutcome(RulesPage page)
    {
        _rulesSaid ??= new RulesOutcomeSerials(page.Outcome?.Serial);
        if (page.Outcome is not { } outcome || !_rulesSaid.Fresh(outcome))
        {
            return;
        }
        var said = string.Join("\n", RulesWordsNow().Outcome(outcome));
        if (outcome.Transient)
        {
            ShowPassing(said);
        }
        else if (_rulesBody is not null)
        {
            Announce(_rulesBody, said);
        }
    }

    private static RulesWords RulesWordsNow() => new(RulesCatalog.App());

    /// <summary>The browser sign-in out for the account shown, while the page offers Sign in again.</summary>
    private BrowserSignIn? RulesBrowser(RulesPage page) =>
        page.Remedy is null ? null : _model.BrowserSignInNow() is { } browser && browser.Account == page.Selected ? browser : null;

    /// <summary>Draws the page again, keeping the focus on the control that held it.</summary>
    private void DrawRules(RulesPage page)
    {
        if (_rulesBody is null)
        {
            return;
        }
        _rulesHold.Follow(RulesPageRules.Runs(page), DispatcherQueue, () =>
        {
            // Drawn held through FollowRules, which waits while a list is open.
            if (_ruleEditor is null && _rulesBody is not null)
            {
                _rulesDrawn = null;
                FollowRules();
            }
        });
        // A control of the page holding the focus is where the person put it, which outranks
        // whatever focus was still owed.
        if (PageFocus() is { } focused)
        {
            _rulesOwedFocus = focused;
        }
        _rulesBody.Children.Clear();
        DrawRulesPage(_rulesBody, page, RulesWordsNow());
        _rulesDrawn = page;
        _rulesBrowserDrawn = RulesBrowser(page);
        GiveRulesFocusBack(RulesPageRules.Runs(page));
    }

    /// <summary>Once the page is laid out, gives the owed control the focus, or its rule's Edit
    /// where the control is gone or stays held once the work has ended (Down on the last rule);
    /// still owed while it is drawn held.</summary>
    private void GiveRulesFocusBack(bool runs)
    {
        if (_rulesOwedFocus is not { } owed)
        {
            return;
        }
        _ = DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () =>
        {
            if (_rulesBody is null || _rulesOwedFocus != owed)
            {
                return;
            }
            if (PageFocus() is { } moved && moved != owed)
            {
                _rulesOwedFocus = null;
                return;
            }
            var target = Find(_rulesBody, owed);
            if (target is null || (!runs && !target.IsHitTestVisible))
            {
                target = Find(_rulesBody, RuleEditIdOf(owed)) ?? Find(_rulesBody, "RulesNew");
            }
            // A running or quietly held control takes the focus: it refuses presses itself.
            if (target is { IsEnabled: true } control)
            {
                control.StartBringIntoView();
                control.Focus(FocusState.Programmatic);
                _rulesOwedFocus = null;
            }
        });
    }

    /// <summary>The automation id of <paramref name="control"/> on the rule keyed <paramref name="key"/>.</summary>
    private static string RuleControlId(string key, string control) => $"Rule_{key}_{control}";

    /// <summary>The Edit button of the rule another control of <paramref name="id"/> sits on.</summary>
    private static string RuleEditIdOf(string id) =>
        id.LastIndexOf('_') is > 5 and var end ? id[..end] + "_Edit" : id;

    /// <summary>The control of the Rules page holding the focus, by its automation id: a rule's
    /// (<c>Rule_…</c>) or the page's own (<c>Rules…</c>), never the editor's.</summary>
    private string? PageFocus() =>
        FocusedId() is { } id && (id.StartsWith("Rule_", StringComparison.Ordinal) || id.StartsWith("Rules", StringComparison.Ordinal))
            ? id
            : null;

    private string? FocusedId() =>
        XamlRoot is { } root && FocusManager.GetFocusedElement(root) is FrameworkElement element
            ? AutomationProperties.GetAutomationId(element)
            : null;

    /// <summary>The control under <paramref name="root"/> named <paramref name="id"/>.</summary>
    private static Control? Find(DependencyObject root, string id)
    {
        var pending = new Stack<DependencyObject>([root]);
        while (pending.TryPop(out var node))
        {
            if (node is Control control && AutomationProperties.GetAutomationId(control) == id)
            {
                return control;
            }
            for (var i = 0; i < VisualTreeHelper.GetChildrenCount(node); i++)
            {
                pending.Push(VisualTreeHelper.GetChild(node, i));
            }
        }
        return null;
    }

    /// <summary>A list open under <paramref name="root"/> (a picker's drop-down or a menu button's
    /// menu, which a redraw would close under the pointer), as what tells when it closes.</summary>
    private static Action<Action>? OpenList(DependencyObject root)
    {
        var pending = new Stack<DependencyObject>([root]);
        while (pending.TryPop(out var node))
        {
            switch (node)
            {
                case ComboBox { IsDropDownOpen: true } box:
                    return closed =>
                    {
                        void Once(object? sender, object e)
                        {
                            box.DropDownClosed -= Once;
                            closed();
                        }
                        box.DropDownClosed += Once;
                    };
                case DropDownButton { Flyout: { IsOpen: true } menu }:
                    return closed =>
                    {
                        void Once(object? sender, object e)
                        {
                            menu.Closed -= Once;
                            closed();
                        }
                        menu.Closed += Once;
                    };
            }
            for (var i = 0; i < VisualTreeHelper.GetChildrenCount(node); i++)
            {
                pending.Push(VisualTreeHelper.GetChild(node, i));
            }
        }
        return null;
    }

    /// <summary>Follows again once the open list closes, once however many signals arrive
    /// meanwhile.</summary>
    private void WaitForList(Action<Action> whenClosed)
    {
        if (_rulesWaiting)
        {
            return;
        }
        _rulesWaiting = true;
        whenClosed(() =>
        {
            _rulesWaiting = false;
            _ = DispatcherQueue.TryEnqueue(() =>
            {
                if (CurrentCategory() == RulesTag)
                {
                    FollowRules();
                }
            });
        });
    }
}
