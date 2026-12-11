// The quick-create flyout (docs/event-editor.md §2): beside the slot drawn on the grid, under the New
// event button, or over a day of the month, holding what most events need. More options and the
// expand button hand the draft as it stands to the editor window, an address half typed into the
// people included; Discard and a click outside drop it.
using System;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Dialogs;

/// <summary>The flyout over one new event's draft.</summary>
internal sealed class EventFlyout
{
    /// <summary>The flyout's width: room for the start and end with their durations.</summary>
    private const double Width = 492;

    private readonly EventDraftEditor _editor;
    private readonly Flyout _flyout = new() { ShouldConstrainToRootBounds = false };
    private readonly ThemeBrushes _brushes;
    private readonly EventInviteeSection _people;
    private readonly TextBox _title;
    private readonly TextBlock _problem;
    private readonly TextBox _location;
    private readonly TextBox _notes;

    // Set once Save or More options has taken the draft, so neither runs twice.
    private bool _taken;

    /// <param name="moreOptions">Opens the editor window over the draft as it stands.</param>
    /// <param name="save">Dispatches the draft.</param>
    /// <param name="closed">Runs when the flyout has closed, for whatever reason.</param>
    internal EventFlyout(
        MailboxModel model,
        EventDraft draft,
        Action<EventDraft> moreOptions,
        Action<EventDraft> save,
        Action closed)
    {
        _editor = new EventDraftEditor(draft);
        var panel = new StackPanel { Spacing = 12, Width = Width };
        _brushes = new ThemeBrushes(panel);
        _people = new EventInviteeSection(model, _editor, _brushes, EventDraftFields.CaptionOf(_brushes));
        _title = EventDraftFields.Title(_editor, large: false);
        _problem = EventDraftFields.ProblemLine(_brushes);
        _location = EventDraftFields.Location(_editor);
        _notes = Notes();

        var expand = EventDraftFields.Expand(L10n.EventMoreOptions(), "EventFlyoutExpand");
        expand.Click += (_, _) => Take(moreOptions);
        var top = new Grid { ColumnSpacing = 6 };
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        top.Children.Add(EventDraftFields.CalendarHeader(_editor, _brushes));
        Grid.SetColumn(expand, 1);
        top.Children.Add(expand);

        panel.Children.Add(top);
        panel.Children.Add(EventDraftFields.Row(EventDraftFields.TitleGlyph, _title, _brushes));
        panel.Children.Add(EventDraftFields.Row(EventDraftFields.PeopleGlyph, People(), _brushes));
        panel.Children.Add(EventDraftFields.Row(EventDraftFields.TimeGlyph, new EventTimeRow(_editor, model.Use24Hour, compact: true).View, _brushes));
        panel.Children.Add(EventDraftFields.Row(EventDraftFields.MeetingGlyph, EventDraftFields.Meeting(_editor, _brushes), _brushes));
        panel.Children.Add(EventDraftFields.Row(EventDraftFields.PlaceGlyph, _location, _brushes));
        panel.Children.Add(EventDraftFields.Row(EventDraftFields.NotesGlyph, _notes, _brushes));
        panel.Children.Add(_problem);
        panel.Children.Add(Footer(moreOptions, save));

        // The id is on the scroller: a panel has no automation peer to carry one.
        var scroller = new ScrollViewer { Content = panel, MaxHeight = 640 };
        AutomationProperties.SetAutomationId(scroller, "EventFlyout");
        _flyout.Content = scroller;
        _flyout.FlyoutPresenterStyle = PresenterStyle();
        _flyout.Opened += (_, _) => _title.Focus(FocusState.Programmatic);
        _flyout.Closed += (_, _) =>
        {
            _people.Detach();
            closed();
        };
    }

    /// <summary>Opens the flyout at <paramref name="target"/> as <paramref name="options"/> place it.</summary>
    internal void ShowAt(FrameworkElement target, FlyoutShowOptions options) => _flyout.ShowAt(target, options);

    // The people, behind a link until asked for, and only where the draft can invite.
    private StackPanel People()
    {
        var add = new HyperlinkButton { Content = L10n.EventAddAttendees(), Padding = new Thickness(0) };
        AutomationProperties.SetAutomationId(add, "EventAddAttendees");
        var section = _people.View;
        section.Visibility = Visibility.Collapsed;
        add.Click += (_, _) =>
        {
            add.Visibility = Visibility.Collapsed;
            section.Visibility = Visibility.Visible;
        };
        var row = new StackPanel { Spacing = 4, Children = { add, section } };
        void Follow() => row.Visibility = _editor.View.OffersInvitees ? Visibility.Visible : Visibility.Collapsed;
        _editor.Changed += Follow;
        Follow();
        return row;
    }

    // A few lines of notes; the window's editor takes longer ones.
    private TextBox Notes()
    {
        var box = new TextBox
        {
            Text = _editor.View.Notes,
            PlaceholderText = L10n.EventNotesPlaceholder(),
            AcceptsReturn = true,
            TextWrapping = TextWrapping.Wrap,
            MinHeight = 56,
            MaxHeight = 120,
        };
        ScrollViewer.SetVerticalScrollBarVisibility(box, ScrollBarVisibility.Auto);
        AutomationProperties.SetName(box, L10n.EventNotes());
        AutomationProperties.SetAutomationId(box, "EventNotesBox");
        box.TextChanged += (_, _) => _editor.Apply(new EventDraftChange.Notes(box.Text));
        return box;
    }

    private Grid Footer(Action<EventDraft> moreOptions, Action<EventDraft> save)
    {
        var more = new HyperlinkButton { Content = L10n.EventMoreOptions() };
        AutomationProperties.SetAutomationId(more, "EventMoreOptions");
        more.Click += (_, _) => Take(moreOptions);
        var discard = new Button { Content = L10n.ActionDiscard() };
        AutomationProperties.SetAutomationId(discard, "EventDiscard");
        discard.Click += (_, _) => _flyout.Hide();
        var saveButton = new Button
        {
            Content = L10n.ActionSave(),
            Style = (Style)Application.Current.Resources["AccentButtonStyle"],
        };
        AutomationProperties.SetAutomationId(saveButton, "EventSave");
        saveButton.Click += (_, _) => Save(save);

        var footer = new Grid { ColumnSpacing = 8 };
        footer.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        footer.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        footer.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        footer.Children.Add(more);
        Grid.SetColumn(discard, 1);
        footer.Children.Add(discard);
        Grid.SetColumn(saveButton, 2);
        footer.Children.Add(saveButton);
        return footer;
    }

    // An address typed and not added goes with the draft, as Save takes it; one that cannot be
    // invited keeps the flyout open with the field saying why.
    private void Take(Action<EventDraft> then)
    {
        EventDraftFields.Settle(_editor, _title, _location, _notes);
        if (_taken || !_people.TakeTyped())
        {
            return;
        }
        _taken = true;
        then(_editor.Draft);
        _flyout.Hide();
    }

    private void Save(Action<EventDraft> save)
    {
        EventDraftFields.Settle(_editor, _title, _location, _notes);
        if (_taken || !_people.TakeTyped())
        {
            return;
        }
        if (_editor.View.Problems is [var problem, ..])
        {
            _problem.Text = EventDraftFields.Problem(problem);
            _problem.Visibility = Visibility.Visible;
            if (problem == EventDraftProblem.Title)
            {
                _title.Focus(FocusState.Programmatic);
            }
            return;
        }
        Take(save);
    }

    private static Style PresenterStyle()
    {
        var style = new Style(typeof(FlyoutPresenter));
        style.Setters.Add(new Setter(FrameworkElement.MaxWidthProperty, Width + 48));
        style.Setters.Add(new Setter(FrameworkElement.MaxHeightProperty, 720d));
        return style;
    }
}
