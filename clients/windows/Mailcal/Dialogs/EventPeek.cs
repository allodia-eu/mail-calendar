// The peek (docs/event-editor.md §2): a flyout beside the event a click opened, saying when it is, how
// it repeats and where, with Join, the answer to an invitation, and Edit and Delete where the event
// can be written. On one occurrence of a series, Edit and Delete are each a menu of This event · All
// events, so the editor opens already scoped and a delete needs no second question
// (docs/calendar.md, "A repeating event is asked about, never guessed"). The expand button opens the
// detail, which says everything.
using System;
using System.Globalization;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Services;
using Allodia.Mailcal.Views;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Dialogs;

/// <summary>What the peek's buttons ask the calendar to do.</summary>
/// <param name="Expand">Open the detail.</param>
/// <param name="Edit">Open the editor for the occurrences named.</param>
/// <param name="Delete">Delete the occurrences named, or with <c>null</c>, ask first as a one-off
/// delete does.</param>
/// <param name="Answer">Answer the invitation.</param>
internal sealed record PeekActions(
    Action Expand,
    Action<EventEditScope> Edit,
    Action<EventEditScope?> Delete,
    Action<InvitationResponse> Answer);

/// <summary>The peek over one event's detail.</summary>
internal sealed class EventPeek
{
    private const double Width = 380;

    // A window of its own, so a peek is never cut off by a small window. Not in the showcase: a
    // popup window is not in its owner's PrintWindow, and the screen it composes onto cannot be
    // copied while the desktop is locked, so the meeting screenshot keeps the peek in the window.
    private readonly Flyout _flyout = new() { ShouldConstrainToRootBounds = ShowcaseMode.IsOn };
    private readonly EventDetail _detail;
    private readonly ThemeBrushes _brushes;

    internal EventPeek(MailboxModel model, EventDetail detail, PeekActions actions, Action closed)
    {
        _detail = detail;
        var panel = new StackPanel { Spacing = 10, Width = Width };
        _brushes = new ThemeBrushes(panel);

        var title = new TextBlock
        {
            Text = detail.Title.Length == 0 ? L10n.EventNoTitle() : detail.Title,
            Style = (Style)Application.Current.Resources["SubtitleTextBlockStyle"],
            TextWrapping = TextWrapping.Wrap,
        };
        AutomationProperties.SetAutomationId(title, "EventPeekTitle");
        var expand = EventDraftFields.Expand(L10n.EventOpenDetails(), "EventPeekExpand");
        expand.Click += (_, _) => Then(actions.Expand);
        var top = new Grid { ColumnSpacing = 6 };
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        top.Children.Add(title);
        Grid.SetColumn(expand, 1);
        top.Children.Add(expand);
        panel.Children.Add(top);

        var culture = CultureInfo.CurrentCulture;
        panel.Children.Add(Line(CalendarFormat.EventWhen(
            CalendarFormat.ParseWall(detail.Start),
            CalendarFormat.ParseWall(detail.End),
            detail.AllDay,
            model.Use24Hour,
            culture), "EventPeekWhen"));
        if (detail.IsRecurring)
        {
            panel.Children.Add(Dim(EventRepeatText.Summary(detail.RepeatSummary, true, culture)));
        }
        if (!string.IsNullOrWhiteSpace(detail.DisplayLocation))
        {
            panel.Children.Add(Line(detail.DisplayLocation!, "EventPeekLocation"));
        }
        if (detail.Conferences.Length > 0)
        {
            panel.Children.Add(EventConferenceSection.Build(detail.Conferences[0], 0, _brushes));
        }
        if (EventAnswer.Of(detail, model.CalendarWrite) is { } answer)
        {
            panel.Children.Add(AnswerRow(answer, actions.Answer));
        }
        if (detail.CanWrite)
        {
            panel.Children.Add(WriteRow(actions));
        }

        // The id is on the scroller: a panel has no automation peer to carry one.
        var scroller = new ScrollViewer { Content = panel, MaxHeight = 560 };
        AutomationProperties.SetAutomationId(scroller, "EventPeek");
        _flyout.Content = scroller;
        _flyout.Closed += (_, _) => closed();
    }

    /// <summary>Opens the peek at <paramref name="target"/> as <paramref name="options"/> place it.</summary>
    internal void ShowAt(FrameworkElement target, FlyoutShowOptions options) => _flyout.ShowAt(target, options);

    // The peek closes first, so what the press opens is not drawn under it.
    private void Then(Action action)
    {
        _flyout.Hide();
        action();
    }

    private static TextBlock Line(string text, string id)
    {
        var line = new TextBlock { Text = text, TextWrapping = TextWrapping.Wrap };
        AutomationProperties.SetAutomationId(line, id);
        return line;
    }

    private TextBlock Dim(string text) => new()
    {
        Text = text,
        TextWrapping = TextWrapping.Wrap,
        Foreground = _brushes.Of(ThemePalette.SecondaryText),
    };

    // Accept and Maybe go at once; Decline is asked about by the calendar, once the peek has closed.
    private StackPanel AnswerRow(EventAnswer answer, Action<InvitationResponse> send)
    {
        var line = new TextBlock
        {
            Text = InvitationText.Response(answer.Current),
            Style = EventDraftFields.Caption(),
            Foreground = _brushes.Of(ThemePalette.AccentText),
            TextWrapping = TextWrapping.Wrap,
        };
        AutomationProperties.SetAutomationId(line, "EventAnswerLine");
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        foreach (var response in EventAnswer.Choices)
        {
            var (words, spoken, id) = response switch
            {
                InvitationResponse.Accept => (L10n.InvitationAccept(), L10n.A11yInvitationAccept(), "EventAnswerAccept"),
                InvitationResponse.Tentative =>
                    (L10n.InvitationTentative(), L10n.A11yInvitationTentative(), "EventAnswerTentative"),
                _ => (L10n.InvitationDecline(), L10n.A11yInvitationDecline(), "EventAnswerDecline"),
            };
            var button = InvitationAnswerButton.Create(words, spoken, answer.IsCurrent(response));
            button.IsEnabled = answer.CanPress();
            AutomationProperties.SetAutomationId(button, id);
            var pressed = response;
            button.Click += (_, _) =>
            {
                if (answer.Press(pressed) != AnswerStep.None)
                {
                    Then(() => send(pressed));
                }
            };
            buttons.Children.Add(button);
        }
        return new StackPanel { Spacing = 6, Children = { line, buttons } };
    }

    // Edit and Delete. On one occurrence of a series each is a menu of This event · All events;
    // otherwise Edit opens the editor and Delete asks first, as every one-off delete does.
    private StackPanel WriteRow(PeekActions actions)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, HorizontalAlignment = HorizontalAlignment.Right };
        var scoped = _detail.IsRecurring && !string.IsNullOrEmpty(_detail.OccurrenceStart);
        if (scoped)
        {
            row.Children.Add(ScopeMenu(L10n.ActionEdit(), "EventPeekEdit", scope => actions.Edit(scope)));
            row.Children.Add(ScopeMenu(L10n.ActionDelete(), "EventPeekDelete", scope => actions.Delete(scope)));
            return row;
        }
        var edit = new Button { Content = L10n.ActionEdit(), Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
        AutomationProperties.SetAutomationId(edit, "EventPeekEdit");
        edit.Click += (_, _) => Then(() => actions.Edit(EventEditScope.AllEvents));
        var delete = new Button { Content = L10n.ActionDelete() };
        AutomationProperties.SetAutomationId(delete, "EventPeekDelete");
        delete.Click += (_, _) => Then(() => actions.Delete(null));
        row.Children.Add(edit);
        row.Children.Add(delete);
        return row;
    }

    private DropDownButton ScopeMenu(string label, string id, Action<EventEditScope> picked)
    {
        var menu = new MenuFlyout { Placement = FlyoutPlacementMode.BottomEdgeAlignedRight };
        foreach (var (words, scope, itemId) in new[]
        {
            (L10n.EventSeriesScopeThis(), EventEditScope.ThisEvent, "EventScopeThis"),
            (L10n.EventSeriesScopeAll(), EventEditScope.AllEvents, "EventScopeAll"),
        })
        {
            var item = new MenuFlyoutItem { Text = words };
            AutomationProperties.SetAutomationId(item, itemId);
            item.Click += (_, _) => Then(() => picked(scope));
            menu.Items.Add(item);
        }
        var button = new DropDownButton { Content = label, Flyout = menu };
        AutomationProperties.SetName(button, label);
        AutomationProperties.SetAutomationId(button, id);
        return button;
    }
}
