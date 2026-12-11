// The controls the flyout and the editor window share (docs/event-editor.md §2), each a view of the
// core's draft: the calendar it goes on, the title, the place, the video meeting and the scope
// banner. A control sends its change to the core and draws what the core's view says; what the view
// does not offer is hidden, never disabled.
using System;
using System.Linq;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Services;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Dialogs;

internal static class EventDraftFields
{
    /// <summary>The calendar the event goes on: a dot in its colour, the account's address over the
    /// calendar's name, and on a new event with a choice, a menu of the others.</summary>
    internal static FrameworkElement CalendarHeader(EventDraftEditor editor, ThemeBrushes brushes)
    {
        var dot = new Border { Width = 12, Height = 12, CornerRadius = new CornerRadius(6), VerticalAlignment = VerticalAlignment.Center };
        var address = new TextBlock { FontWeight = FontWeights.SemiBold, TextTrimming = TextTrimming.CharacterEllipsis };
        var name = new TextBlock
        {
            Style = Caption(),
            Foreground = brushes.Of(ThemePalette.SecondaryText),
            TextTrimming = TextTrimming.CharacterEllipsis,
        };
        var content = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            Spacing = 10,
            Children = { dot, new StackPanel { Children = { address, name } } },
        };
        void Draw()
        {
            if (editor.View.Calendar is not { } calendar)
            {
                return;
            }
            address.Text = calendar.AccountAddress;
            name.Text = calendar.Name;
            dot.Background = new SolidColorBrush(CalendarColors.Parse(
                (content.ActualTheme == ElementTheme.Dark ? calendar.Color.Dark : calendar.Color.Light).Background));
        }
        editor.Changed += Draw;
        content.ActualThemeChanged += (_, _) => Draw();
        Draw();
        AutomationProperties.SetAutomationId(content, "EventCalendarName");
        if (!editor.View.CanChangeCalendar)
        {
            return content;
        }
        var menu = new MenuFlyout();
        var draft = editor.Draft;
        for (var index = 0; index < draft.Calendars.Length; index++)
        {
            var calendar = draft.Calendars[index];
            var picked = (uint)index;
            var item = new MenuFlyoutItem
            {
                Text = draft.Named ? $"{calendar.AccountAddress} · {calendar.Name}" : calendar.Name,
            };
            item.Click += (_, _) => editor.Apply(new EventDraftChange.Calendar(picked));
            menu.Items.Add(item);
        }
        var button = new DropDownButton
        {
            Content = content,
            Flyout = menu,
            Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
            BorderThickness = new Thickness(0),
        };
        AutomationProperties.SetName(button, L10n.EventPickCalendar());
        AutomationProperties.SetAutomationId(button, "EventCalendar");
        return button;
    }

    /// <summary>The title. <paramref name="large"/> is the window's, which reads as a heading.</summary>
    internal static TextBox Title(EventDraftEditor editor, bool large)
    {
        var box = new TextBox { Text = editor.View.Title, PlaceholderText = L10n.EventTitlePlaceholder() };
        if (large)
        {
            box.FontSize = 20;
        }
        AutomationProperties.SetName(box, L10n.EventTitleLabel());
        AutomationProperties.SetAutomationId(box, "EventTitleBox");
        box.TextChanged += (_, _) => editor.Apply(new EventDraftChange.Title(box.Text));
        return box;
    }

    // The form's row glyphs, as docs/icons.md maps them.
    internal const string TitleGlyph = "\uE8D2";
    internal const string PeopleGlyph = "\uE716";
    internal const string TimeGlyph = "\uE917";
    internal const string RepeatGlyph = "\uE8EE";
    internal const string PlaceGlyph = "\uE707";
    internal const string MeetingGlyph = "\uE714";
    internal const string NotesGlyph = "\uE70B";

    // The glyph column and the space after it, so a line with no glyph starts where the fields do.
    private const double GlyphColumn = 20;
    private const double GlyphSpacing = 12;
    private const double GutterWidth = GlyphColumn + GlyphSpacing;
    private const double GlyphSize = 16;

    // A header's line and a standard control's height, and past which a first line counts as tall.
    private const double HeaderLine = 20;
    private const double ControlLine = 32;
    private const double TallLine = 60;

    /// <summary>
    /// One row of the form: its glyph in a gutter beside <paramref name="content"/>, centred on the
    /// content's first line as laid out (a box, a date picker, or a label such as Attendees), and
    /// hidden while the content is.
    /// </summary>
    internal static Grid Row(string glyph, UIElement content, ThemeBrushes brushes)
    {
        var row = new Grid { ColumnSpacing = GlyphSpacing };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(GlyphColumn) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var icon = new FontIcon
        {
            Glyph = glyph,
            FontSize = GlyphSize,
            Height = GlyphSize,
            Foreground = brushes.Of(ThemePalette.SecondaryText),
            VerticalAlignment = VerticalAlignment.Top,
            Margin = new Thickness(0, 8, 0, 0),
        };
        AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);
        row.Children.Add(icon);
        content.SetValue(Grid.ColumnProperty, 1);
        row.Children.Add(content);
        void Follow() => row.Visibility = content.Visibility;
        content.RegisterPropertyChangedCallback(UIElement.VisibilityProperty, (_, _) => Follow());
        Follow();
        if (content is FrameworkElement laid)
        {
            void Place()
            {
                if (FirstLine(laid) is not { ActualHeight: > 0 } first)
                {
                    return;
                }
                var top = first.TransformToVisual(laid).TransformPoint(default).Y;
                // A control with its label as a header (the repeat) is read from the header; a tall
                // first line (the notes) from its top, where its text starts.
                var height = first switch
                {
                    ComboBox { Header: not null } or TextBox { Header: not null } => HeaderLine,
                    { ActualHeight: > TallLine } => ControlLine,
                    _ => first.ActualHeight,
                };
                icon.Margin = new Thickness(0, Math.Max(0, top + ((height - GlyphSize) / 2)), 0, 0);
            }
            laid.SizeChanged += (_, _) => Place();
            laid.Loaded += (_, _) => Place();
        }
        return row;
    }

    // The first thing drawn in a row: down through its panels to their first shown child.
    private static FrameworkElement? FirstLine(FrameworkElement element)
    {
        while (element is Panel panel)
        {
            if (panel.Children.OfType<FrameworkElement>().FirstOrDefault(c => c.Visibility == Visibility.Visible) is not { } next)
            {
                return null;
            }
            element = next;
        }
        return element;
    }
    /// <summary>
    /// Puts what the text boxes hold on the draft before it is read. A box reports a change a moment
    /// after it (TextChanged is raised asynchronously), so a press straight after typing would
    /// otherwise read the draft without the last of it.
    /// </summary>
    internal static void Settle(EventDraftEditor editor, TextBox title, TextBox location, TextBox? notes = null)
    {
        var values = editor.Draft.Values;
        if (title.Text != values.Title)
        {
            editor.Apply(new EventDraftChange.Title(title.Text));
        }
        if (location.Text != values.Location)
        {
            editor.Apply(new EventDraftChange.Location(location.Text));
        }
        if (notes is not null && notes.Text != values.Notes)
        {
            editor.Apply(new EventDraftChange.Notes(notes.Text));
        }
    }

    /// <summary>The place.</summary>
    internal static TextBox Location(EventDraftEditor editor)
    {
        var box = new TextBox { Text = editor.View.Location, PlaceholderText = L10n.EventLocation() };
        AutomationProperties.SetName(box, L10n.EventLocation());
        AutomationProperties.SetAutomationId(box, "EventLocationBox");
        box.TextChanged += (_, _) => editor.Apply(new EventDraftChange.Location(box.Text));
        return box;
    }

    /// <summary>The video meeting row (docs/conferencing.md, rules 9 to 14), drawn while the view
    /// has one: the core's options, the one it shows, and whether the link is made at the save.</summary>
    internal static FrameworkElement Meeting(EventDraftEditor editor, ThemeBrushes brushes)
    {
        var box = new ComboBox { Header = L10n.EventVideoMeeting(), HorizontalAlignment = HorizontalAlignment.Stretch };
        AutomationProperties.SetAutomationId(box, "EventMeetingBox");
        var announce = new TextBlock
        {
            Text = L10n.EventMeetingAddedOnSave(),
            Style = Caption(),
            Foreground = brushes.Of(ThemePalette.SecondaryText),
            TextWrapping = TextWrapping.Wrap,
        };
        AutomationProperties.SetAutomationId(announce, "EventMeetingAddedOnSave");
        var row = new StackPanel { Spacing = 4, Children = { box, announce } };
        var key = string.Empty;
        var drawing = false;
        void Draw()
        {
            if (editor.View.Meeting is not { } meeting)
            {
                row.Visibility = Visibility.Collapsed;
                return;
            }
            drawing = true;
            row.Visibility = Visibility.Visible;
            var labels = meeting.Options.Select(Label).ToArray();
            if (string.Join('\n', labels) != key)
            {
                key = string.Join('\n', labels);
                box.Items.Clear();
                foreach (var label in labels)
                {
                    box.Items.Add(label);
                }
            }
            box.SelectedIndex = (int)meeting.Selected;
            announce.Visibility = meeting.Announces ? Visibility.Visible : Visibility.Collapsed;
            drawing = false;
        }
        box.SelectionChanged += (_, _) =>
        {
            if (!drawing && editor.View.Meeting?.Options.ElementAtOrDefault(box.SelectedIndex) is { } option)
            {
                editor.Apply(new EventDraftChange.Meeting(option.Pick));
            }
        };
        editor.Changed += Draw;
        Draw();
        return row;
    }

    /// <summary>The words an entry of the meeting row is shown by: the service's brand name, with
    /// the account it is made through, else the catalog's.</summary>
    internal static string Label(EventDraftMeetingOption option) => option switch
    {
        { Pick: DraftMeetingPick.None } => L10n.EventMeetingNone(),
        { Name: { } name, Through: { } through } => L10n.EventMeetingThrough(name, through),
        { Name: { } name } => name,
        _ => L10n.EventVideoMeeting(),
    };

    /// <summary>What a series edit is about to change: one occurrence, or every event in it.
    /// Nothing for a new event or one that does not repeat.</summary>
    internal static InfoBar? ScopeBanner(EventDraftScope scope)
    {
        var message = scope switch
        {
            EventDraftScope.Occurrence => L10n.EventScopeBannerOccurrence(),
            EventDraftScope.Series => L10n.EventSeriesNote(),
            _ => null,
        };
        if (message is null)
        {
            return null;
        }
        var banner = new InfoBar
        {
            Message = message,
            IsOpen = true,
            IsClosable = false,
            Severity = InfoBarSeverity.Informational,
            IconSource = new FontIconSource { Glyph = "" },
        };
        AutomationProperties.SetAutomationId(banner, "EventScopeBanner");
        return banner;
    }

    /// <summary>Why Save did nothing, from the first of the view's problems.</summary>
    internal static string Problem(EventDraftProblem problem) => problem == EventDraftProblem.Title
        ? L10n.EventTitleMissing()
        : L10n.EventEditorInvalid();

    /// <summary>A line saying why Save did nothing, hidden until it has something to say.</summary>
    internal static TextBlock ProblemLine(ThemeBrushes brushes)
    {
        var line = new TextBlock
        {
            Style = Caption(),
            Foreground = brushes.Of(ThemePalette.Critical),
            TextWrapping = TextWrapping.Wrap,
            Visibility = Visibility.Collapsed,
            Margin = new Thickness(GutterWidth, 0, 0, 0),
        };
        AutomationProperties.SetAutomationId(line, "EventProblem");
        return line;
    }

    /// <summary>The expand button: the flyout's way to the editor window, the peek's to the detail
    /// (docs/icons.md).</summary>
    internal static Button Expand(string name, string id)
    {
        var button = new Button
        {
            Content = new FontIcon { Glyph = "", FontSize = 14 },
            VerticalAlignment = VerticalAlignment.Top,
            Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
            BorderThickness = new Thickness(0),
        };
        AutomationProperties.SetName(button, name);
        AutomationProperties.SetAutomationId(button, id);
        ToolTipService.SetToolTip(button, name);
        return button;
    }

    /// <summary>A secondary line, as every note under a field draws it.</summary>
    internal static Func<string, UIElement> CaptionOf(ThemeBrushes brushes) => text => new TextBlock
    {
        Text = text,
        Style = Caption(),
        Foreground = brushes.Of(ThemePalette.SecondaryText),
        TextWrapping = TextWrapping.Wrap,
    };

    internal static Style Caption() => (Style)Application.Current.Resources["CaptionTextBlockStyle"];
}
