// The event editor's way into the scheduling assistant (docs/scheduling-assistant.md, rule 14). A
// dialog cannot hold the timeline, so the assistant opens in a window of its own over the editor's
// own state. The editor is held while it is open, so the two cannot be edited at once, and shows
// what was chosen there once it closes. The session lives as long as the editor: closing the editor
// closes the session and the window.
using System;
using Allodia.Mailcal.Calendar;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Allodia.Mailcal.Dialogs;

public sealed partial class EventEditorDialog
{
    private SchedulingSession? _session;
    private bool _scheduling;

    // Set while the pickers are written from the state, so their change events write nothing back.
    private bool _seeding;

    private Button SchedulingButton()
    {
        var button = new Button { Content = L10n.SchedulingTitle() };
        AutomationProperties.SetAutomationId(button, "EventSchedulingAssistant");
        button.Click += (_, _) => OpenScheduling();
        return button;
    }

    private void OpenScheduling()
    {
        if (App.Shell is not { } shell || _state.Calendar is null || _scheduling)
        {
            return;
        }
        // What is typed and not yet added is meant to be on the list the assistant asks about.
        _invitees.TakeTyped();
        _session ??= new SchedulingSession(_model.Schedule);
        _session.Begin(_state, _model.ActiveZone);
        _session.ListRooms();
        _scheduling = true;
        Hold(true);
        shell.OpenSchedulingWindow(_state, _session, SchedulingClosed);
    }

    private void SchedulingClosed()
    {
        _scheduling = false;
        Hold(false);
        Reseed();
    }

    // The form and Save are held while the assistant edits the same state; Cancel stays, and
    // closes both.
    private void Hold(bool held)
    {
        if (Content is Control form)
        {
            form.IsEnabled = !held;
        }
        IsPrimaryButtonEnabled = !held && _state.IsValid;
    }

    private void Reseed()
    {
        _seeding = true;
        SeedDate(_startDate, _startTime, _state.Start);
        SeedDate(_endDate, _endTime, _state.End);
        _allDay.IsOn = _state.AllDay;
        _startTime.Visibility = _endTime.Visibility = _state.AllDay ? Visibility.Collapsed : Visibility.Visible;
        _seeding = false;
        Revalidate();
    }

    // The editor closed: the assistant has nothing left to edit.
    private void EndScheduling()
    {
        _session?.End();
        if (_scheduling)
        {
            App.Shell?.CloseSchedulingWindow();
        }
    }
}
