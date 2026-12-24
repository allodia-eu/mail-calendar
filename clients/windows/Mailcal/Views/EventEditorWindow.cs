// The editor window (docs/event-editor.md §2), which More options and Edit open, in a window of its
// own as Outlook's is: the core's action bar at the top (EventActionBar), then the scope banner, the calendar, the title, the people, the time, the repeat, the place and the video
// meeting, and the notes filling the rest, written in the shared editor bundle.
//
// Every value is the core's draft's (EventDraftEditor). The notes are read from the bundle before
// Save and Discard read the draft; Discard and closing the window ask only when the bar's Discard
// says something would be lost, and Delete always asks.
using System;
using System.Globalization;
using System.Threading.Tasks;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Dialogs;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Windows.Graphics;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

/// <summary>One event's editor window.</summary>
internal sealed partial class EventEditorWindow : ReusableWindow
{
    private const int DefaultWidth = 760;
    private const int DefaultHeight = 820;

    // This open's: the window is kept and shown again for another event (ReusableWindow).
    private MailboxModel? _model;
    private EventDraftEditor? _editor;
    private EventInviteeSection? _people;
    private EventNotesEditor? _notes;
    private EventTimeRow? _time;
    private Action<EventDraft>? _save;
    private SchedulingSession? _session;
    private TextBox? _title;
    private TextBox? _location;
    private TextBlock? _problem;
    private Grid? _form;
    private EventActionBar? _actions;

    // Set from the press of Save until the window is put away or the save stopped, so a second
    // press sends nothing.
    private bool _saving;

    // Whether the scheduling assistant's window is open over this one.
    private bool _scheduling;

    /// <summary>Shows <paramref name="draft"/>; <paramref name="save"/> dispatches it.</summary>
    internal void Open(MailboxModel model, EventDraft draft, Action<EventDraft> save)
    {
        _model = model;
        _save = save;
        _saving = _scheduling = false;
        var editor = new EventDraftEditor(draft);
        _editor = editor;
        var root = new Grid { RowSpacing = 0 };
        var brushes = new ThemeBrushes(root);
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        root.Children.Add(Bar(editor, brushes));

        _people = new EventInviteeSection(model, editor, brushes, EventDraftFields.CaptionOf(brushes));
        _time = new EventTimeRow(editor, model.Use24Hour, compact: false);
        _title = EventDraftFields.Title(editor, large: true);
        _problem = EventDraftFields.ProblemLine(brushes);
        _location = EventDraftFields.Location(editor);
        _notes = new EventNotesEditor(model, editor.View.Notes, brushes.Of(ThemePalette.ControlStroke));

        var fields = new StackPanel { Spacing = 14 };
        if (EventDraftFields.ScopeBanner(editor.View.Scope) is { } banner)
        {
            fields.Children.Add(banner);
        }
        fields.Children.Add(EventDraftFields.CalendarHeader(editor, brushes));
        fields.Children.Add(EventDraftFields.Row(EventDraftFields.TitleGlyph, _title, brushes));
        fields.Children.Add(EventDraftFields.Row(EventDraftFields.PeopleGlyph, _people.View, brushes));
        fields.Children.Add(EventDraftFields.Row(EventDraftFields.TimeGlyph, _time.View, brushes));
        if (Repeat(editor, brushes) is FrameworkElement repeat)
        {
            fields.Children.Add(EventDraftFields.Row(EventDraftFields.RepeatGlyph, repeat, brushes));
        }
        fields.Children.Add(EventDraftFields.Row(EventDraftFields.PlaceGlyph, _location, brushes));
        fields.Children.Add(EventDraftFields.Row(EventDraftFields.MeetingGlyph, EventDraftFields.Meeting(editor, brushes), brushes));
        fields.Children.Add(_problem);

        // The notes take what the fields leave of the window, and the whole form scrolls once the
        // fields alone fill it.
        var form = new Grid { RowSpacing = 14, Padding = new Thickness(24, 12, 24, 20) };
        form.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        form.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        form.Children.Add(fields);
        var notesRow = EventDraftFields.Row(EventDraftFields.NotesGlyph, _notes.View, brushes);
        Grid.SetRow(notesRow, 1);
        form.Children.Add(notesRow);
        _form = form;
        var scroller = new ScrollViewer { Content = form };
        void Fit() => _notes.View.Height = Math.Max(200, scroller.ViewportHeight - fields.ActualHeight - 46);
        scroller.SizeChanged += (_, _) => Fit();
        fields.SizeChanged += (_, _) => Fit();
        Grid.SetRow(scroller, 1);
        root.Children.Add(scroller);

        // The id is on a control holding the form: a panel has no automation peer to carry one.
        var holder = new Form
        {
            Content = root,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            VerticalContentAlignment = VerticalAlignment.Stretch,
            IsTabStop = false,
        };
        AutomationProperties.SetAutomationId(holder, "EventEditor");
        Fill(holder, editor.IsEdit ? L10n.EventEditTitle() : L10n.EventNewTitle(), new SizeInt32(DefaultWidth, DefaultHeight));
        AppearanceApplied(App.Shell?.Painted.Current ?? model.CurrentAppearance);
        // A new event opens with the caret in its title; an edit does not take it, since the dates
        // are usually what it was opened to change (docs/calendar.md §11).
        if (!editor.IsEdit)
        {
            _title.Loaded += FocusTitle;
        }
        // The scheduling screenshot shows the assistant over the meeting it opened.
        if (ShowcaseMode.OpensAssistant)
        {
            OpenScheduling();
        }
    }

    /// <summary>Repaints this window when the app's appearance changes under it.</summary>
    internal void AppearanceApplied(Appearance appearance)
    {
        if (Content is FrameworkElement root)
        {
            root.RequestedTheme = MainWindow.Theme(appearance);
        }
    }

    protected override async Task<bool> MayLeaveAsync() => !_saving && await MayDiscardAsync();

    protected override void OnParked()
    {
        App.Shell?.ForgetEventEditorWindow(this);
        _session?.End();
        if (_scheduling)
        {
            App.Shell?.CloseSchedulingWindow();
        }
        _people?.Detach();
        _time?.Detach();
        _notes?.Close();
        _session = null;
        _editor = null;
        _people = null;
        _time = null;
        _notes = null;
        _save = null;
    }

    private void FocusTitle(object sender, RoutedEventArgs e)
    {
        if (sender is TextBox title)
        {
            title.Loaded -= FocusTitle;
            title.Focus(FocusState.Programmatic);
        }
    }

    // The core's action bar, full width under the title bar, with a line under it.
    private Border Bar(EventDraftEditor editor, ThemeBrushes brushes)
    {
        var actions = new EventActionBar(action =>
        {
            switch (action)
            {
                case EventDraftAction.Save:
                    _ = SaveAsync();
                    break;
                case EventDraftAction.Discard:
                    _ = DiscardAsync();
                    break;
                case EventDraftAction.Delete:
                    _ = DeleteAsync();
                    break;
                default:
                    ToggleScheduling();
                    break;
            }
        });
        _actions = actions;
        editor.Changed += () => actions.Draw(editor.View.Actions);
        actions.Draw(editor.View.Actions);
        return new Border
        {
            Child = actions.View,
            Padding = new Thickness(16, 4, 16, 4),
            BorderThickness = new Thickness(0, 0, 0, 1),
            BorderBrush = brushes.Of(ThemePalette.ControlStroke),
        };
    }

    // The repeat controls where the draft offers them; a series whose rule no control here can
    // state shows the rule as a sentence. Nothing on one occurrence: a rule belongs to the series.
    private static FrameworkElement? Repeat(EventDraftEditor editor, ThemeBrushes brushes)
    {
        var caption = EventDraftFields.CaptionOf(brushes);
        if (editor.View.OffersRepeat)
        {
            return EventRepeatEditor.Build(editor, caption);
        }
        if (editor.View.Scope != EventDraftScope.Series)
        {
            return null;
        }
        var sentence = new TextBlock
        {
            Text = EventRepeatText.Summary(editor.Draft.Origin?.RepeatSummary, true, CultureInfo.CurrentCulture),
            TextWrapping = TextWrapping.Wrap,
        };
        AutomationProperties.SetAutomationId(sentence, "EventRepeatValue");
        return new StackPanel
        {
            Spacing = 2,
            Children = { new TextBlock { Text = L10n.EventRepeat(), Style = EventDraftFields.Caption() }, sentence, caption(L10n.EventRepeatLocked()) },
        };
    }

    // The text boxes and the notes go to the draft before anything reads it.
    private async Task TakeNotesAsync()
    {
        if (_editor is { } settled && _title is { } title && _location is { } location)
        {
            EventDraftFields.Settle(settled, title, location);
        }
        if (_notes is { } notes && _editor is { } editor)
        {
            var text = await notes.ReadAsync();
            if (text != editor.Draft.Values.Notes)
            {
                editor.Apply(new EventDraftChange.Notes(text));
            }
        }
    }

    private async Task<bool> MayDiscardAsync()
    {
        await TakeNotesAsync();
        if (_actions?.Item(EventDraftAction.Discard) is not { Confirm: true }
            || Content is not FrameworkElement { XamlRoot: { } root })
        {
            return true;
        }
        var answer = await DialogHelper.ConfirmAsync(
            root, L10n.EventDiscardTitle(), L10n.EventDiscardBody(), L10n.ActionDiscard(), automationId: "EventDiscardConfirm");
        return answer == ContentDialogResult.Primary;
    }

    private async Task DiscardAsync()
    {
        if (!_saving && await MayDiscardAsync())
        {
            Park();
        }
    }

    // What the window edits goes, in the scope chosen at Edit, once the person says so.
    private async Task DeleteAsync()
    {
        if (_saving || _editor is not { } editor || _model is not { } model
            || Content is not FrameworkElement { XamlRoot: { } root })
        {
            return;
        }
        var message = editor.View.Scope switch
        {
            EventDraftScope.Occurrence => L10n.EventDeleteOccurrence(),
            EventDraftScope.Series => L10n.EventDeleteSeries(),
            _ => L10n.EventDeleteConfirm(),
        };
        var answer = await DialogHelper.ConfirmAsync(
            root, L10n.ActionDeleteEvent(), message, L10n.ActionDelete(), automationId: "EventWindowDeleteConfirm");
        if (answer == ContentDialogResult.Primary && _editor == editor)
        {
            model.DeleteEventDraft(editor.Draft);
            Park();
        }
    }

    private async Task SaveAsync()
    {
        // An address typed and not added is meant to be on the list; one that cannot be invited
        // keeps the window open, with the field saying why.
        if (_saving || _scheduling || _editor is not { } editor || _people?.TakeTyped() != true)
        {
            return;
        }
        _saving = true;
        try
        {
            await TakeNotesAsync();
            if (editor.View.Problems is [var problem, ..])
            {
                _problem!.Text = EventDraftFields.Problem(problem);
                _problem.Visibility = Visibility.Visible;
                if (problem == EventDraftProblem.Title)
                {
                    _title!.Focus(FocusState.Programmatic);
                }
                return;
            }
            var draft = editor.Draft;
            // What a series save costs the occurrences changed on their own goes first, when there
            // is anything to say.
            if (SeriesWarningText.For(_model?.EventDraftSeriesWarning(draft)) is { } warning
                && Content is FrameworkElement { XamlRoot: { } root }
                && await DialogHelper.ConfirmAsync(root, L10n.EventSeriesWarningTitle(), warning, L10n.ActionSave())
                    != ContentDialogResult.Primary)
            {
                return;
            }
            _save?.Invoke(draft);
            Park();
        }
        finally
        {
            _saving = false;
        }
    }

    // The bar's item opens the assistant, and while it shows goes back to the form.
    private void ToggleScheduling()
    {
        if (_scheduling)
        {
            App.Shell?.CloseSchedulingWindow();
            return;
        }
        OpenScheduling();
    }

    // The assistant opens in a window of its own over the same draft; this form is held while it
    // is open, so the two are never edited at once.
    private void OpenScheduling()
    {
        if (App.Shell is not { } shell || _model is not { } model || _editor is not { } editor || _scheduling)
        {
            return;
        }
        _people?.TakeTyped();
        _session ??= new SchedulingSession(model.Schedule);
        _session.Begin(editor, model.ActiveZone);
        _session.ListRooms();
        Hold(true);
        shell.OpenSchedulingWindow(editor, _session, () => Hold(false));
    }

    private void Hold(bool held)
    {
        _scheduling = held;
        if (_form is { } form)
        {
            form.IsHitTestVisible = !held;
            form.Opacity = held ? 0.6 : 1;
        }
        _actions?.Hold(held);
    }

    // The form's holder, with an automation peer of its own: a panel or a plain content control has
    // none, so an id set on it names nothing.
    private sealed partial class Form : ContentControl
    {
        protected override AutomationPeer OnCreateAutomationPeer() => new FrameworkElementAutomationPeer(this);
    }
}