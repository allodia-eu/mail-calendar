// Settings → Labels (docs/labels.md rules 13 to 20): the page is the core's record, read again on
// every Surface.Labels and Surface.Settings signal. Opening the category asks every account again
// and leaving it (or Settings) says so. The page is drawn again only when its record moved, and
// never under an open list or while a name is being asked for; a confirmation is said in passing,
// anything else on a line of the page.

using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    private const string LabelsTag = "labels";

    private StackPanel? _labelsBody;
    private LabelsPage? _labelsDrawn;
    private bool _labelsOpened;
    private readonly QuietHold _labelsHold = new();
    private RulesOutcomeSerials? _labelsSaid;

    // The label whose deletion is being asked about, by id, so a redraw asks it again.
    private string? _labelsDeleting;

    // A redraw waits while a list is open or a name is being asked for.
    private bool _labelsWaiting;
    private bool _labelsNaming;

    private void WatchLabels()
    {
        _model.LabelsChanged += OnLabelsChanged;
        Closed += (_, _) => _model.LabelsChanged -= OnLabelsChanged;
        Closed += (_, _) => LeaveLabels();
    }

    /// <summary>The page left, or Settings closed: the core is told.</summary>
    private void LeaveLabels()
    {
        if (_labelsOpened)
        {
            _labelsOpened = false;
            _model.LabelsPageClosed();
        }
        _labelsBody = null;
        _labelsDrawn = null;
        _labelsDeleting = null;
        _labelsWaiting = false;
        _labelsHold.Stop();
    }

    private UIElement BuildLabels()
    {
        if (!_labelsOpened)
        {
            _labelsOpened = true;
            _model.LabelsPageOpened();
        }
        _labelsBody = new StackPanel { Spacing = 16 };
        AutomationProperties.SetAutomationId(_labelsBody, "LabelsPage");
        // What the picker's New label… came to before the page opened was said there.
        _labelsSaid = new RulesOutcomeSerials(_model.LabelsPage()?.Outcome?.Serial);
        FollowLabels();
        return _labelsBody;
    }

    private void OnLabelsChanged()
    {
        if (!_rebuilding && CurrentCategory() == LabelsTag && _labelsBody is not null)
        {
            FollowLabels();
        }
    }

    /// <summary>Brings the page to the core's record.</summary>
    private void FollowLabels()
    {
        if (_labelsBody is null || _model.LabelsPage() is not { } page)
        {
            return;
        }
        SayLabelsOutcome(page);
        if (RulesPageRules.Same(page, _labelsDrawn) || _labelsNaming)
        {
            return;
        }
        if (OpenList(_labelsBody) is { } open)
        {
            WaitForLabelsList(open);
            return;
        }
        _questions.Redraw(() => DrawLabels(page));
    }

    private void SayLabelsOutcome(LabelsPage page)
    {
        _labelsSaid ??= new RulesOutcomeSerials(page.Outcome?.Serial);
        if (page.Outcome is not { } outcome || !_labelsSaid.FreshLabels(outcome))
        {
            return;
        }
        var said = LabelsWordsNow().Outcome(outcome);
        if (outcome.Transient)
        {
            ShowPassing(said);
        }
        else if (_labelsBody is not null)
        {
            Announce(_labelsBody, said);
        }
    }

    private static LabelsWords LabelsWordsNow() => new(LabelsCatalog.App());

    private void DrawLabels(LabelsPage page)
    {
        if (_labelsBody is null)
        {
            return;
        }
        _labelsHold.Follow(LabelsPageRules.Runs(page), DispatcherQueue, () =>
        {
            if (_labelsBody is not null)
            {
                _labelsDrawn = null;
                FollowLabels();
            }
        });
        var focused = FocusedId() is { } id && id.StartsWith("Label", StringComparison.Ordinal) ? id : null;
        _labelsBody.Children.Clear();
        DrawLabelsPage(_labelsBody, page, LabelsWordsNow());
        _labelsDrawn = page;
        if (focused is not null)
        {
            _ = DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () =>
            {
                if (_labelsBody is not null && FocusedId() is null && Find(_labelsBody, focused) is { IsEnabled: true } control)
                {
                    control.Focus(FocusState.Programmatic);
                }
            });
        }
    }

    private void WaitForLabelsList(Action<Action> whenClosed)
    {
        if (_labelsWaiting)
        {
            return;
        }
        _labelsWaiting = true;
        whenClosed(() =>
        {
            _labelsWaiting = false;
            _ = DispatcherQueue.TryEnqueue(() =>
            {
                if (CurrentCategory() == LabelsTag)
                {
                    FollowLabels();
                }
            });
        });
    }

    /// <summary>Asks for a name with the page's live check, holding redraws while it is open:
    /// a redraw would take the control it was raised from out from under it.</summary>
    private async Task<string?> AskLabelNameAsync(string title, string confirm, string initial, string account, string? renaming)
    {
        if (XamlRoot is not { } root)
        {
            return null;
        }
        _labelsNaming = true;
        try
        {
            var words = LabelsWordsNow();
            return await Dialogs.LabelDialogs.AskNameAsync(
                root, _model, title, confirm, initial,
                typed => words.Name(_model.LabelNameCheck(account, typed, renaming)));
        }
        finally
        {
            _labelsNaming = false;
            _labelsDrawn = null;
            FollowLabels();
        }
    }
}
