// The people column of the scheduling assistant (docs/scheduling-assistant.md, rules 3, 4 and 13):
// a heading per group, a row per person or room with their avatar and what is known of them, and
// a field per group to add people in. Each band is exactly as tall as SchedulingLayout says, so
// the column lines up with the drawn timeline beside it.
//
// A row being asked about shows the control components' ring once the ask has run longer than the
// held-look threshold; a row whose server said nothing says why in words.
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Allodia.Mailcal.ViewModels;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

/// <summary>The people column.</summary>
internal sealed class SchedulingPeople
{
    internal const double Width = 300;

    private readonly MailboxModel _model;
    private readonly EventDraftEditor _state;
    private readonly ThemeBrushes _brushes;
    private readonly StackPanel _panel = new() { Width = Width };
    private readonly Dictionary<SchedulingGroup, RecipientField> _fields = [];
    private readonly Dictionary<SchedulingGroup, (StackPanel Host, TextBlock Note)> _addRows = [];
    private SchedulingRooms? _rooms;

    internal SchedulingPeople(MailboxModel model, EventDraftEditor state, ThemeBrushes brushes)
    {
        _model = model;
        _state = state;
        _brushes = brushes;
        AutomationProperties.SetAutomationId(_panel, "SchedulingPeople");
    }

    /// <summary>The column.</summary>
    internal UIElement View => _panel;

    /// <summary>Why the last address typed could not be added, or <c>null</c>.</summary>
    internal event Action<InviteeCheck?>? Refused;

    /// <summary>The Rooms field took the focus: a listing that failed is asked for again.</summary>
    internal event Action? RoomsWanted;

    /// <summary>Draws <paramref name="rows"/> in <paramref name="bands"/>. A field keeps what is
    /// typed in it and its focus across a redraw.</summary>
    internal void Draw(
        IReadOnlyList<SchedulingRow> rows,
        IReadOnlyList<SchedulingBand> bands,
        SchedulingRooms? rooms,
        bool held,
        Func<SchedulingUnknownReason, string> unknown)
    {
        _rooms = rooms;
        var focused = _fields.FirstOrDefault(pair => pair.Value.FocusState != FocusState.Unfocused).Value;
        _panel.Children.Clear();
        foreach (var band in bands)
        {
            _panel.Children.Add(band.Kind switch
            {
                SchedulingBandKind.Heading => Heading(band),
                SchedulingBandKind.Row => Row(rows[band.Row], band, held, unknown),
                _ => AddRow(band, rooms),
            });
        }
        focused?.FocusInput();
    }

    private TextBlock Heading(SchedulingBand band) => new()
    {
        Text = Group(band.Group),
        Height = band.Height,
        Padding = new Thickness(0, 8, 0, 0),
        Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"],
    };

    private Grid Row(SchedulingRow row, SchedulingBand band, bool held, Func<SchedulingUnknownReason, string> unknown)
    {
        var who = string.IsNullOrEmpty(row.Name) ? row.Address : row.Name!;
        var line = new Grid { Height = band.Height, ColumnSpacing = 8 };
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        line.Children.Add(row.Group == SchedulingGroup.Rooms ? RoomMark() : new AvatarView
        {
            Avatar = AvatarItem.From(row.Avatar),
            Diameter = 28,
            VerticalAlignment = VerticalAlignment.Center,
        });

        var said = row.State switch
        {
            SchedulingRowState.Unknown u => unknown(u.Reason),
            _ => who == row.Address ? string.Empty : row.Address,
        };
        var text = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        text.Children.Add(new TextBlock { Text = who, TextTrimming = TextTrimming.CharacterEllipsis });
        if (said.Length > 0)
        {
            var second = Secondary(said);
            if (row.State is SchedulingRowState.Unknown)
            {
                AutomationProperties.SetAutomationId(second, $"SchedulingUnknown:{row.Address}");
            }
            text.Children.Add(second);
        }
        Grid.SetColumn(text, 1);
        line.Children.Add(text);

        // Running only once the ask has outlasted the held-look threshold, so a quick answer
        // never flashes a ring (docs/waiting.md).
        if (row.State is SchedulingRowState.Loading loading)
        {
            var ring = ControlComponents.Running(
                held ? loading.Control : loading.Control with { Running = false },
                $"SchedulingLoading:{row.Address}");
            ring.VerticalAlignment = VerticalAlignment.Center;
            ring.Margin = new Thickness(0);
            AutomationProperties.SetName(ring, L10n.SchedulingLoading());
            Grid.SetColumn(ring, 2);
            line.Children.Add(ring);
        }

        if (_state.View.OffersInvitees && row.Group != SchedulingGroup.Organiser && _state.Roster.CanRemove(row.Address))
        {
            var label = L10n.EventInviteeRemove(who);
            var remove = new Button
            {
                Content = new FontIcon { Glyph = "", FontSize = 12 },
                VerticalAlignment = VerticalAlignment.Center,
            };
            AutomationProperties.SetName(remove, label);
            AutomationProperties.SetAutomationId(remove, $"SchedulingRemove:{row.Address}");
            ToolTipService.SetToolTip(remove, label);
            remove.Click += (_, _) => _state.Roster.Remove(row.Address);
            Grid.SetColumn(remove, 3);
            line.Children.Add(remove);
        }

        AutomationProperties.SetAutomationId(line, $"SchedulingPerson:{row.Address}");
        AutomationProperties.SetName(line, said.Length > 0 ? $"{who}, {said}" : who);
        return line;
    }

    // A room has no face or initials: its mark is a place (docs/icons.md), in the avatar's circle.
    private Border RoomMark()
    {
        var mark = new Border
        {
            Width = 28,
            Height = 28,
            CornerRadius = new CornerRadius(14),
            Background = _brushes.Of(ThemePalette.CardBackground),
            BorderBrush = _brushes.Of(ThemePalette.ControlStroke),
            BorderThickness = new Thickness(1),
            VerticalAlignment = VerticalAlignment.Center,
            Child = new FontIcon
            {
                Glyph = "\uE707",
                FontSize = 14,
                Foreground = _brushes.Of(ThemePalette.SecondaryText),
            },
        };
        AutomationProperties.SetAccessibilityView(mark, AccessibilityView.Raw);
        return mark;
    }

    // A group's field and the note under it, kept across redraws as one element: the field keeps
    // what is typed in it, and an element is never moved between two parents.
    private StackPanel AddRow(SchedulingBand band, SchedulingRooms? rooms)
    {
        if (!_addRows.TryGetValue(band.Group, out var row))
        {
            var note = Secondary(string.Empty);
            note.TextWrapping = TextWrapping.Wrap;
            note.TextTrimming = TextTrimming.None;
            AutomationProperties.SetAutomationId(note, "SchedulingRoomsNote");
            row = (new StackPanel { Spacing = 2, Children = { Field(band.Group), note } }, note);
            _addRows[band.Group] = row;
        }
        var said = band.Group == SchedulingGroup.Rooms ? RoomsNote(rooms) : null;
        row.Note.Text = said ?? string.Empty;
        row.Note.Visibility = said is null ? Visibility.Collapsed : Visibility.Visible;
        row.Host.Height = band.Height;
        return row.Host;
    }

    /// <summary>What the Rooms group says about the listing, or <c>null</c> when it is complete
    /// or not yet asked for.</summary>
    internal static string? RoomsNote(SchedulingRooms? rooms) => rooms switch
    {
        null or { State: SchedulingRoomsState.NotAsked } => null,
        { State: SchedulingRoomsState.Loading } => L10n.SchedulingRoomsLoading(),
        { State: SchedulingRoomsState.Failed } => L10n.SchedulingRoomsFailed(),
        { State: SchedulingRoomsState.NotOffered } => L10n.SchedulingRoomsNone(),
        { Coverage: SchedulingRoomsCoverage.NotListed } => L10n.SchedulingRoomsNotListed(),
        { Coverage: SchedulingRoomsCoverage.VisibleOnly } => L10n.SchedulingRoomsVisibleOnly(),
        _ => null,
    };

    // One field per group, made once, so what is typed in it survives every redraw.
    private RecipientField Field(SchedulingGroup group)
    {
        if (_fields.TryGetValue(group, out var made))
        {
            return made;
        }
        var rooms = group == SchedulingGroup.Rooms;
        var field = new RecipientField
        {
            Placeholder = rooms ? L10n.SchedulingRoomsTitle() : L10n.EventInviteeField(),
            InputAutomationId = $"SchedulingAdd:{group}",
            SuggestionsFor = rooms ? RoomSuggestions : _model.RecipientSuggestionsAsync,
            Margin = new Thickness(0, 4, 0, 0),
        };
        var role = group == SchedulingGroup.Optional ? MeetingInviteeRole.Optional : MeetingInviteeRole.Required;
        MeetingInviteeKind? kind = rooms ? MeetingInviteeKind.Room : null;
        field.RecipientsChanged += (_, _) =>
        {
            if (RecipientTokens.Committed(field.Text).Count > 0)
            {
                Take(field, role, kind, RecipientTokens.CurrentToken(field.Text));
            }
        };
        field.Submitted += (_, _) => Take(field, role, kind, string.Empty);
        if (rooms)
        {
            field.GotFocus += (_, _) =>
            {
                if (_rooms?.State == SchedulingRoomsState.Failed)
                {
                    RoomsWanted?.Invoke();
                }
            };
        }
        _fields[group] = field;
        return field;
    }

    // Invites what the field holds; the token still being typed after a comma stays in it.
    private void Take(RecipientField field, MeetingInviteeRole role, MeetingInviteeKind? kind, string token)
    {
        var text = token.Length == 0
            ? field.Text
            : RecipientTokens.FieldText(RecipientTokens.Committed(field.Text), string.Empty);
        var single = RecipientTokens.Committed(text).Concat([RecipientTokens.CurrentToken(text)])
            .Where(address => address.Length > 0).ToList();
        var name = kind is null || single.Count != 1
            ? null
            : _rooms?.Rooms.FirstOrDefault(room =>
                string.Equals(room.Address, single[0], StringComparison.OrdinalIgnoreCase))?.Name;
        var (refusal, left) = _state.Roster.Invite(text, role, kind, name);
        field.Text = refusal is null ? token : left;
        Refused?.Invoke(refusal);
        field.FocusInput();
    }

    // The account's rooms as suggestions: a failed listing is asked for again by typing.
    private Task<RecipientSuggestions> RoomSuggestions(string query)
    {
        var rooms = _rooms?.Rooms ?? [];
        RecipientMatch[] matches = rooms
            .Where(room => room.Address.Contains(query, StringComparison.OrdinalIgnoreCase)
                || (room.Name?.Contains(query, StringComparison.OrdinalIgnoreCase) ?? false))
            .Select(room => new RecipientMatch(
                room.Address,
                room.Capacity is { } seats
                    ? $"{room.Name ?? room.Address} · {L10n.SchedulingRoomCapacity((int)seats)}"
                    : room.Name ?? string.Empty,
                false))
            .ToArray();
        return Task.FromResult(MailcalBindingsMethods.SuggestionsFor(query, matches));
    }

    private TextBlock Secondary(string text) => new()
    {
        Text = text,
        Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
        Foreground = _brushes.Of(ThemePalette.SecondaryText),
        TextTrimming = TextTrimming.CharacterEllipsis,
    };

    internal static string Group(SchedulingGroup group) => group switch
    {
        SchedulingGroup.Organiser => L10n.SchedulingGroupOrganiser(),
        SchedulingGroup.Required => L10n.SchedulingGroupRequired(),
        SchedulingGroup.Optional => L10n.SchedulingGroupOptional(),
        _ => L10n.SchedulingGroupRooms(),
    };
}
