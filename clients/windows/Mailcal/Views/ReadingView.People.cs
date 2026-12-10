// The people in the reading header, each a target of the menu the core defines
// (docs/reading-actions.md, "People in the header").
//
// A person is a flat button in a RichTextBlock line, so the line wraps as the text did. A click,
// Enter or Space opens the menu (Flyout); a right click or the Menu key opens it too
// (ContextFlyout), so the keyboard and Narrator reach it by the button's name, "Actions for
// <person>". What the menu holds is the core's (ParticipantActions); this draws it.

using System.Collections.Generic;
using System.Linq;
using Allodia.Mailcal.Services;
using Allodia.Mailcal.ViewModels;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Media;
using uniffi.mailcal_bindings;
using Windows.ApplicationModel.DataTransfer;

namespace Allodia.Mailcal.Views;

public sealed partial class ReadingView
{
    // Sets the sender line from the body snapshot: the author as a person (with the delegate before
    // them when the header says so), replacing the carried name-only text the row gave.
    private void SetSender(ReadingBody body)
    {
        if (body.FromPerson.Address.Length == 0 || body.Pending || body.LoadError)
        {
            ShowRowSender(Opened?.From ?? string.Empty);
            return;
        }
        FromText.Visibility = Visibility.Collapsed;
        Fill(FromPeople, ReadingPeople.Sender(body.FromPerson, body.SentBy, L10n.ReadingOnBehalfOf()));
    }

    // The sender before the body arrives is the row's name alone, which has no address to act on.
    private void ShowRowSender(string from)
    {
        FromText.Text = from;
        FromText.Visibility = Visibility.Visible;
        FromPeople.Visibility = Visibility.Collapsed;
        _shownPeople.Remove(FromPeople);
    }

    // Sets the To/Cc/Bcc lines and the importance banner from the body snapshot (each collapses
    // when empty); pass null while loading / when nothing is selected to collapse them all.
    private void SetRecipients(ReadingBody? body)
    {
        SetImportance(body);
        FillRecipients(ToText, L10n.ComposeTo(), body?.ToPeople ?? []);
        FillRecipients(CcText, L10n.ComposeCc(), body?.CcPeople ?? []);
        FillRecipients(BccText, L10n.ComposeBcc(), body?.BccPeople ?? []);
    }

    // The lines the reader expanded past the core's fold; a new message folds them again.
    private readonly HashSet<RichTextBlock> _expandedPeople = [];

    private void FillRecipients(RichTextBlock block, string label, IReadOnlyList<MailPerson> people)
    {
        var hidden = _expandedPeople.Contains(block)
            ? 0
            : (int)MailcalBindingsMethods.PeopleFold((uint)people.Count).Hidden;
        Fill(block, ReadingPeople.Line(
            label, people, hidden, L10n.ReadingPeopleMore(hidden), L10n.A11yPeopleMore(hidden)));
    }

    // The sender as a printout says it: the header's own words, from the body rather than from the
    // controls, which a message not yet drawn leaves holding the one before.
    private static string PrintedSender(ReadingBody body) =>
        body.FromPerson.Address.Length == 0
            ? body.From
            : ReadingPeople.SenderText(body.FromPerson, body.SentBy, L10n.ReadingOnBehalfOf());

    // What each line shows now, so a render that changed something else leaves the line, and a menu
    // open on it, alone.
    private readonly Dictionary<RichTextBlock, IReadOnlyList<PersonPiece>> _shownPeople = [];

    private void Fill(RichTextBlock block, IReadOnlyList<PersonPiece> pieces)
    {
        if (_shownPeople.TryGetValue(block, out var shown) && shown.SequenceEqual(pieces))
        {
            return;
        }
        _shownPeople[block] = pieces;
        block.Blocks.Clear();
        block.Visibility = pieces.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
        var paragraph = new Paragraph();
        foreach (var piece in pieces)
        {
            if (piece.IsWords)
            {
                paragraph.Inlines.Add(new Run { Text = piece.Text + " " });
                continue;
            }
            paragraph.Inlines.Add(new InlineUIContainer { Child = OnBaseline(PieceControl(block, piece)) });
            paragraph.Inlines.Add(new Run { Text = " " });
        }
        block.Blocks.Add(paragraph);
    }

    // A control in a line stands on the baseline by its bottom edge, which lifts its text by the
    // font's descent and makes the line taller; dropped by that much, its text shares the baseline.
    private static FrameworkElement OnBaseline(FrameworkElement control)
    {
        var text = control as TextBlock ?? (control as Button)?.Content as TextBlock;
        if (text is not null)
        {
            text.SizeChanged += (_, _) =>
            {
                var drop = text.BaselineOffset - text.ActualHeight;
                if (control.Margin.Bottom != drop)
                {
                    control.Margin = new Thickness(0, 0, 0, drop);
                }
            };
        }
        return control;
    }

    // The "+N more" target expands its line in place; a person is a menu button, or plain text when
    // the core offers nothing for the address.
    private FrameworkElement PieceControl(RichTextBlock block, PersonPiece piece)
    {
        if (piece.Hidden > 0)
        {
            var label = CaptionText(piece.Text);
            // Inked as a link, so it reads as something to press among the names beside it.
            label.Foreground = PeopleBrushes().Of(ThemePalette.AccentText);
            var more = new Button
            {
                Content = label,
                Padding = new Thickness(0),
                MinHeight = 0,
                MinWidth = 0,
                BorderThickness = new Thickness(0),
                Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
            };
            AutomationProperties.SetName(more, piece.Name);
            more.Click += (_, _) =>
            {
                _expandedPeople.Add(block);
                if (BodySnapshot is { } body)
                {
                    SetRecipients(body);
                }
            };
            return more;
        }
        return MailcalBindingsMethods.ParticipantActions(piece.Address!).Length == 0
            ? CaptionText(piece.Text)
            : PersonButton(piece);
    }

    // The ink of the people, in the theme the pane is drawn in, which the appearance setting can set
    // apart from the application's (ThemePalette.cs); one brush, repainted when that theme changes,
    // since a line the header already shows is kept as drawn.
    private ThemeBrushes? _peopleBrushes;
    private Brush? _peopleInk;

    private TextBlock CaptionText(string text) => new()
    {
        Text = text,
        Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
        Foreground = _peopleInk ??= PeopleBrushes().Of(ThemePalette.SecondaryText),
    };

    private ThemeBrushes PeopleBrushes() => _peopleBrushes ??= new ThemeBrushes(this);

    private Button PersonButton(PersonPiece piece)
    {
        var address = piece.Address!;
        var text = CaptionText(piece.Text);
        var menu = PersonMenu(address);
        var button = new Button
        {
            Content = text,
            Padding = new Thickness(0),
            MinHeight = 0,
            MinWidth = 0,
            BorderThickness = new Thickness(0),
            Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
            Flyout = menu,
            ContextFlyout = menu,
        };
        AutomationProperties.SetName(button, L10n.A11yPersonActions(piece.Name));
        return button;
    }

    // The menu is whatever the core lists for the address, in its order; an address the core offers
    // nothing for gets no menu.
    private MenuFlyout PersonMenu(string address)
    {
        var menu = new MenuFlyout();
        foreach (var action in MailcalBindingsMethods.ParticipantActions(address))
        {
            var item = new MenuFlyoutItem
            {
                Text = action == ParticipantAction.CopyAddress ? L10n.ActionCopyAddress() : L10n.ActionNewMessage(),
            };
            item.Click += (_, _) => Perform(action, address);
            menu.Items.Add(item);
        }
        return menu;
    }

    private void Perform(ParticipantAction action, string address)
    {
        if (action == ParticipantAction.CopyAddress)
        {
            var package = new DataPackage();
            package.SetText(address);
            Clipboard.SetContent(package);
        }
        else if (MailcalBindingsMethods.ParticipantNewMessage(address) is { } prefill)
        {
            _actions?.NewMessage(prefill);
        }
    }
}
