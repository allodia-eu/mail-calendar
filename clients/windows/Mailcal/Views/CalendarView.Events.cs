// The calendar's event writes and reads (docs/event-editor.md): the flyout a drawn slot, the New
// event button or a day of the month opens; the peek a click on an event opens; the editor window
// More options and Edit open; and the detail, delete and answer that follow from the peek. Split out
// of CalendarView.xaml.cs to keep each file under the 500-line cap; it is the same partial class.
//
// Every write goes through the core's draft or its own intent and settles through the
// CalendarWriteStatus surface (Saving, then Saved, NotSaved or Unconfirmed).
using System;
using System.Globalization;
using System.Threading.Tasks;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Dialogs;
using Allodia.Mailcal.Services;
using Allodia.Mailcal.ViewModels;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Windows.Foundation;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

public sealed partial class CalendarView
{
    // The New event button: the flyout under it, at the next whole hour.
    private void OnNewEvent(object sender, RoutedEventArgs e)
    {
        if (Model is null || sender is not FrameworkElement button)
        {
            return;
        }
        var now = Model.WallClock();
        var at = new EventDraftAt.Now(EventDraftEditor.Day(now), (uint)((now.Hour * 60) + now.Minute));
        ShowFlyout(at, button, new FlyoutShowOptions { Placement = FlyoutPlacementMode.BottomEdgeAlignedRight }, null);
    }

    /// <summary>A slot drawn out on the grid: the flyout beside it, the slot held until it closes.</summary>
    private void OnCreateAt(CreateSlot slot, Rect drawn)
    {
        var at = new EventDraftAt.Slot(
            slot.Date.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture), (uint)slot.StartMinutes, (uint)slot.EndMinutes);
        ShowFlyout(at, _grid, Beside(drawn), _grid.ReleaseHeld);
    }

    // Beside what the grid drew, never over it.
    private static FlyoutShowOptions Beside(Rect drawn) => new()
    {
        Position = new Point(drawn.Right, drawn.Top + Math.Min(drawn.Height / 2, 40)),
        ExclusionRect = drawn,
        Placement = FlyoutPlacementMode.Auto,
    };

    // A press on a month day's own space: the focus moves there, and the flyout offers a whole-day
    // event on it.
    private void OnMonthDayPicked(DateOnly date, FrameworkElement cell)
    {
        if (_focus is null)
        {
            return;
        }
        Log.Info("cal: focus a day in the month");
        _focus.Set(date);
        RefreshMonth();
        var at = new EventDraftAt.Day(date.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture));
        ShowFlyout(at, cell, new FlyoutShowOptions { Placement = FlyoutPlacementMode.Auto }, null);
    }

    private void ShowFlyout(EventDraftAt at, FrameworkElement target, FlyoutShowOptions options, Action? closed)
    {
        if (Model is not { NewEventEnabled: true } model || model.EventDraftNew(at) is not { } draft)
        {
            closed?.Invoke();
            return;
        }
        var flyout = new EventFlyout(
            model,
            draft,
            moreOptions: OpenEditorWindow,
            save: model.SaveEventDraft,
            closed: () => closed?.Invoke());
        flyout.ShowAt(target, options);
    }

    private void OpenEditorWindow(EventDraft draft)
    {
        if (Model is { } model)
        {
            App.Shell?.OpenEventEditorWindow(draft, model.SaveEventDraft);
        }
    }

    /// <summary>
    /// An event dragged somewhere new on the grid: written, once the user has said which occurrences
    /// a drag on a repeating event meant. A drag has no menu before it starts, so it asks when it is
    /// dropped; cancelling the question writes nothing (docs/calendar.md §10).
    /// </summary>
    private async void OnMoveDropped(CalendarDragState drag)
    {
        if (Model is null)
        {
            return;
        }
        var thisOccurrenceOnly = false;
        if (drag.AsksAboutTheSeries)
        {
            var scope = await DialogHelper.ScopeAsync(this.XamlRoot, L10n.EventSeriesScopeTitle());
            if (scope == ContentDialogResult.None)
            {
                return;
            }
            thisOccurrenceOnly = scope == ContentDialogResult.Primary;
        }
        if (drag.MoveArgs(thisOccurrenceOnly) is { } args)
        {
            Model.MoveEvent(args);
        }
    }

    /// <summary>The colour a slot being drawn wears: the calendar a new event goes on, or none when
    /// there is nowhere it could go.</summary>
    private string? NewEventHex()
    {
        if (Model is not { NewEventEnabled: true } model)
        {
            return null;
        }
        var row = Array.Find(model.Calendars(), c => c.IsDefault && c.CanWrite);
        if (row is null && model.NewEventCalendars()?.Groups is [{ Calendars: [var first, ..] }, ..])
        {
            row = first;
        }
        return row?.Color.Hex ?? CalendarColors.FallbackHex;
    }

    /// <summary>Opens an event's peek beside its block once the grid draws it: the meeting
    /// screenshot's way in.</summary>
    internal void PeekWhenDrawn(EventOpen open)
    {
        _unfocusedPeek = true;
        _grid.PeekWhenDrawn(open.Account, open.Key);
    }

    // The screenshot's peek, which no pointer opened: it would take focus as if from the keyboard
    // and ring its first button. A click's peek takes focus, so Escape closes it.
    private bool _unfocusedPeek;

    // A tap on the grid: the peek opens beside what was tapped, never over it.
    private void OnGridEvent(EventOpen open, Rect shown)
    {
        var options = Beside(shown);
        if (_unfocusedPeek)
        {
            _unfocusedPeek = false;
            options.ShowMode = FlyoutShowMode.Transient;
        }
        ShowPeek(open, _grid, options);
    }

    private void OnMonthEvent(EventOpen open, FrameworkElement chip) =>
        ShowPeek(open, chip, new FlyoutShowOptions { Placement = FlyoutPlacementMode.Auto });

    private void OnAgendaEventClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is EventItem item)
        {
            // An agenda row *is* the series, one row per event, not per occurrence, so there is
            // no single day to name and a write from here is a series write.
            var row = AgendaList.ContainerFromItem(item) as FrameworkElement ?? AgendaList;
            ShowPeek(new EventOpen(item.Account, item.Key, string.Empty), row, new FlyoutShowOptions { Placement = FlyoutPlacementMode.Auto });
        }
    }

    private void ShowPeek(EventOpen open, FrameworkElement target, FlyoutShowOptions options)
    {
        if (Model?.EventDetail(open.Account, open.Key, open.Occurrence) is not { } detail)
        {
            // The event is gone, the store changed under a stale page. Nothing to open.
            return;
        }
        Log.Info($"cal: open peek id={open.Key}");
        var actions = new PeekActions(
            Expand: () => _ = ShowDetail(detail),
            Edit: scope => OpenEditor(detail, scope),
            Delete: scope => _ = Delete(detail, scope),
            Answer: response => _ = Answer(detail, response));
        new EventPeek(Model, detail, actions, closed: () => { }).ShowAt(target, options);
    }

    // The editor window over the stored event, already scoped: Save asks nothing more.
    private void OpenEditor(EventDetail detail, EventEditScope scope)
    {
        if (Model?.EventDraftEdit(detail.Account, detail.Key, detail.OccurrenceStart, scope) is { } draft)
        {
            OpenEditorWindow(draft);
        }
    }

    // The detail the peek expands into. A loop, because a decline is asked about once the detail has
    // closed (WinUI shows one dialog at a time), and backing out of the question reopens the detail.
    private async Task ShowDetail(EventDetail detail)
    {
        while (Model is { } model)
        {
            var dialog = new EventDetailDialog(detail, model) { XamlRoot = this.XamlRoot };
            var result = await DialogHelper.ShowAsync(dialog);
            // The detail re-reads the event while it is open, so act on what it last showed.
            detail = dialog.Detail;
            if (dialog.Declining)
            {
                if (await ConfirmDecline(detail))
                {
                    return;
                }
                continue;
            }
            switch (result)
            {
                case ContentDialogResult.Primary:
                    await EditFromDetail(detail);
                    break;
                case ContentDialogResult.Secondary:
                    await DeleteFromDetail(detail);
                    break;
            }
            return;
        }
    }

    // The detail's Edit and Delete ask This event · All events on one occurrence before anything
    // happens, as the peek's menus do; a dialog cannot hold a menu. Null is a backed-out question.
    private async Task<EventEditScope?> AskScope(string title) =>
        await DialogHelper.ScopeAsync(this.XamlRoot, title) switch
        {
            ContentDialogResult.Primary => EventEditScope.ThisEvent,
            ContentDialogResult.Secondary => EventEditScope.AllEvents,
            _ => null,
        };

    private async Task EditFromDetail(EventDetail detail)
    {
        if (!IsOccurrence(detail))
        {
            OpenEditor(detail, EventEditScope.AllEvents);
        }
        else if (await AskScope(L10n.EventSeriesScopeTitle()) is { } scope)
        {
            OpenEditor(detail, scope);
        }
    }

    private async Task DeleteFromDetail(EventDetail detail)
    {
        if (!IsOccurrence(detail))
        {
            await Delete(detail, null);
        }
        else if (await AskScope(L10n.EventSeriesScopeDeleteTitle()) is { } scope)
        {
            await Delete(detail, scope);
        }
    }
    // Which occurrence is read off the detail, not off the reference that opened it: the detail
    // names what the core resolved, so a stale token asks nothing and the write is the series'.
    private static bool IsOccurrence(EventDetail detail) =>
        detail.IsRecurring && !string.IsNullOrEmpty(detail.OccurrenceStart);

    // A delete. The answer to This event · All events is the only question it asks; a write that
    // names no occurrence (a one-off event, the agenda's series row) asks the ordinary confirmation.
    private async Task Delete(EventDetail detail, EventEditScope? scope)
    {
        if (Model is not { } model)
        {
            return;
        }
        switch (scope)
        {
            case EventEditScope.ThisEvent:
                model.DeleteEvent(detail.Account, detail.Key, detail.OccurrenceStart);
                return;
            case EventEditScope.AllEvents:
                model.DeleteEvent(detail.Account, detail.Key);
                return;
        }
        var content = detail.IsRecurring ? L10n.EventSeriesNote() : string.Empty;
        var result = await DialogHelper.ConfirmAsync(
            this.XamlRoot, L10n.EventDeleteConfirm(), content, L10n.ActionDelete(), automationId: "EventDeleteConfirm");
        if (result == ContentDialogResult.Primary)
        {
            model.DeleteEvent(detail.Account, detail.Key);
        }
    }

    // An answer from the peek: Accept and Maybe go at once, Decline asks first.
    private async Task Answer(EventDetail detail, InvitationResponse response)
    {
        if (response == InvitationResponse.Decline)
        {
            await ConfirmDecline(detail);
            return;
        }
        Model?.RespondToEvent(detail.Account, detail.Key, response, InvitationText.ReplySubject(response, detail.Title));
    }

    // "Decline this meeting?", and the answer on a yes. A declined meeting is hidden from every
    // calendar surface (docs/calendar.md, "Answering from the calendar"), so the detail stays closed.
    private async Task<bool> ConfirmDecline(EventDetail detail)
    {
        if (Model is null)
        {
            return true;
        }
        var answer = await DialogHelper.ConfirmAsync(
            this.XamlRoot,
            L10n.EventDeclineConfirmTitle(),
            L10n.EventDeclineConfirmBody(),
            L10n.InvitationDecline(),
            automationId: "EventDeclineConfirm");
        if (answer != ContentDialogResult.Primary)
        {
            return false;
        }
        // Asked again on the event as it is now: the question was up long enough for a write to
        // start or a sync to change the meeting, and a decline that is no longer offered, or would
        // race a write still saving, goes back to the detail instead.
        const InvitationResponse response = InvitationResponse.Decline;
        var now = Model.EventDetail(detail.Account, detail.Key, detail.OccurrenceStart);
        if (now is null || EventAnswer.Of(now, Model.CalendarWrite)?.CanPress() != true)
        {
            return now is null;
        }
        Model.RespondToEvent(now.Account, now.Key, response, InvitationText.ReplySubject(response, now.Title));
        return true;
    }

    private void OnDeleteEvent(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.Tag is EventItem item)
        {
            Model?.DeleteEvent(item.Account, item.Key);
        }
    }
}
