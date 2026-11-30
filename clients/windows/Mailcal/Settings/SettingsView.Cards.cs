// The rows Settings pages are drawn with: a section heading over a run of cards, each card an icon,
// a title, a one-line description and its control on the right, as in Windows' own Settings. A
// setting that holds more than one control, or a list of radio choices, is an expander. A row that
// opens a sub-page is a clickable card with a chevron. The icons are Segoe Fluent Icons code points
// (docs/icons.md, Inside Settings and setup).
//
// The cards only lay a setting out. The control inside keeps its own AutomationId and
// AutomationProperties.Name, and a control the core gives a state is still drawn through
// Controls/ControlComponents: a card never sets IsEnabled from outside those files.

using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using CommunityToolkit.WinUI.Controls;
using Microsoft.UI.Xaml;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    // The gap between cards in a run. A heading earns the larger gap above it, and nothing else.
    private const double CardSpacing = 4;
    private const double SectionSpacing = 24;

    // Marks a Border drawn as a card, and a StackPanel drawn as a section, so neither is boxed again.
    private const string CardTag = "card";
    private const string SectionTag = "section";

    // A page: cards and sections one above another, close together.
    private static StackPanel PagePanel() => new() { Spacing = CardSpacing };

    // A section: its bold heading, then its cards close together. A heading of null draws the
    // cards alone, for a page with one section the title already names.
    private static StackPanel Section(string? heading, params UIElement[] cards) => Section(heading, null, cards);

    // The same with a one-line hint under the heading.
    private static StackPanel Section(string? heading, string? hint, IEnumerable<UIElement> cards)
    {
        var section = new StackPanel { Spacing = CardSpacing, Tag = SectionTag };
        if (heading is not null)
        {
            section.Margin = new Thickness(0, SectionSpacing, 0, 0);
            section.Children.Add(new TextBlock
            {
                Text = heading,
                Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"],
                Margin = new Thickness(1, 0, 0, hint is null ? 4 : 0),
            });
        }
        if (hint is not null)
        {
            var line = Description(hint);
            line.Margin = new Thickness(1, 0, 0, 4);
            section.Children.Add(line);
        }
        foreach (var card in cards)
        {
            section.Children.Add(card);
        }
        return section;
    }

    // One setting with its control on the right. A description the catalog has no string for is
    // left null rather than invented.
    private static SettingsCard Card(string? glyph, string header, string? description, object? control = null)
    {
        var card = new SettingsCard { Header = header };
        if (glyph is not null)
        {
            card.HeaderIcon = new FontIcon { Glyph = glyph };
        }
        if (description is not null)
        {
            card.Description = description;
        }
        if (control is not null)
        {
            card.Content = control;
        }
        return card;
    }

    // A setting that holds several controls, or a list of choices. Each item is a card of its own
    // inside; a radio list is [Choices]. The control on the header's right is optional.
    private static SettingsExpander Expander(
        string glyph, string header, string? description, IEnumerable<UIElement> items, object? control = null)
    {
        var expander = new SettingsExpander { Header = header, HeaderIcon = new FontIcon { Glyph = glyph } };
        if (description is not null)
        {
            expander.Description = description;
        }
        if (control is not null)
        {
            expander.Content = control;
        }
        foreach (var item in items)
        {
            expander.Items.Add(item);
        }
        return expander;
    }

    // A layout of its own, held in a card's chrome: for what is not one control beside a title (a
    // rule's row, a labelled picker). The toolkit's card sizes its content to what it holds, so a
    // row that spreads across the width needs this instead.
    private Border Choice(UIElement control) => new()
    {
        Tag = CardTag,
        Background = _brushes.Of(ThemePalette.LayerFill),
        BorderBrush = _brushes.Of(ThemePalette.ControlStroke),
        BorderThickness = new Thickness(1),
        CornerRadius = new CornerRadius(4),
        Padding = new Thickness(16, 12, 16, 12),
        Child = control,
    };

    // One setting as a title with its description under it, and its control at the right; what
    // belongs under both (a note, a question) spans the card beneath them.
    private static Grid Row(string label, string? description, UIElement? control, UIElement? below = null)
    {
        var grid = new Grid { ColumnSpacing = 16, RowSpacing = 8 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        var text = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        text.Children.Add(new TextBlock { Text = label, TextWrapping = TextWrapping.Wrap });
        if (description is not null)
        {
            text.Children.Add(Description(description));
        }
        grid.Children.Add(text);
        if (control is FrameworkElement beside)
        {
            beside.VerticalAlignment = VerticalAlignment.Center;
            beside.HorizontalAlignment = HorizontalAlignment.Right;
            Grid.SetColumn(beside, 1);
            grid.Children.Add(beside);
        }
        if (below is not null)
        {
            grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            Grid.SetRow((FrameworkElement)below, 1);
            Grid.SetColumnSpan((FrameworkElement)below, 2);
            grid.Children.Add(below);
        }
        return grid;
    }

    // A card of a title, its description and one control at the right, with room for what goes
    // beneath them. For a control a component drew, whose own label becomes the title.
    private Border RowCard(string label, string? description, UIElement? control, UIElement? below = null) =>
        Choice(Row(label, description, control, below));

    private Border RowCard(ControlToggle toggle, UIElement? below = null) =>
        RowCard(toggle.Label, toggle.Note, toggle.Line, below);

    // The label a component drew over its control moves to the card's title; the control keeps the
    // same name for assistive technology.
    private static (string Label, UIElement Control) TakeLabel(UIElement component)
    {
        if (component is StackPanel { Children.Count: > 0 } line)
        {
            switch (line.Children[0])
            {
                case ComboBox { Header: string header } box:
                    NameFrom(box, header);
                    box.Header = null;
                    return (header, line);
                case CheckBox { Content: string content } check:
                    NameFrom(check, content);
                    check.Content = null;
                    return (content, line);
                case TextBox box when AutomationProperties.GetName(box) is { Length: > 0 } name:
                    return (name, line);
            }
        }
        throw new ArgumentException("not a labelled control", nameof(component));
    }

    private static void NameFrom(DependencyObject control, string label)
    {
        if (string.IsNullOrEmpty(AutomationProperties.GetName(control)))
        {
            AutomationProperties.SetName(control, label);
        }
    }

    private Border LabelledRow(UIElement component, string? description = null, UIElement? below = null)
    {
        var (label, control) = TakeLabel(component);
        return RowCard(label, description, control, below);
    }

    // The same as a card of the toolkit's, for an expander's item or a run of them.
    private static SettingsCard LabelledCard(string? glyph, UIElement component, string? description = null)
    {
        var (label, control) = TakeLabel(component);
        return Card(glyph, label, description, control);
    }

    // An item inside an expander, which only draws cards: the control at the left, as a list entry.
    // The expander realises its items as they scroll into view, so what a test or a person must be
    // able to reach whatever the scroll position (a form) is drawn by FormCard instead.
    private static SettingsCard Item(UIElement control) =>
        new() { ContentAlignment = ContentAlignment.Left, Content = control };

    // A group of settings that is a form rather than one control: the icon, title and description
    // as a card's header, and the controls beneath it, in the card.
    private Border FormCard(string glyph, string heading, string? description, UIElement content)
    {
        var text = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        text.Children.Add(new TextBlock { Text = heading, TextWrapping = TextWrapping.Wrap });
        if (description is not null)
        {
            text.Children.Add(Description(description));
        }
        var header = new Grid { ColumnSpacing = 16 };
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var icon = new FontIcon { Glyph = glyph, VerticalAlignment = VerticalAlignment.Center };
        header.Children.Add(icon);
        Grid.SetColumn(text, 1);
        header.Children.Add(text);
        var body = new StackPanel { Spacing = 12 };
        body.Children.Add(header);
        body.Children.Add(new Border { Padding = new Thickness(36, 0, 0, 0), Child = content });
        return Choice(body);
    }

    // The radios of one choice, as expander items.
    private static IEnumerable<UIElement> Choices(IEnumerable<UIElement> radios) => radios.Select(Item);

    // A radio list as an expander whose header shows the checked choice's own label, kept in step
    // with every pick, programmatic ones included.
    private static SettingsExpander ChoiceExpander(
        string glyph, string header, string? description, IReadOnlyList<RadioButton> radios)
    {
        var value = ValueText();
        void Show() => value.Text = radios.FirstOrDefault(radio => radio.IsChecked == true)?.Content as string ?? string.Empty;
        foreach (var radio in radios)
        {
            radio.Checked += (_, _) => Show();
        }
        Show();
        return Expander(glyph, header, description, Choices(radios), value);
    }

    // The current value an expander's header carries.
    private static TextBlock ValueText() => new()
    {
        Opacity = 0.7,
        VerticalAlignment = VerticalAlignment.Center,
        TextTrimming = TextTrimming.CharacterEllipsis,
    };

    // A labelled group of settings: a card for one compact control, an expander for a radio list
    // (showing the choice) and an expander held open for anything larger, so what it holds is
    // there to see and reach.
    private UIElement Group(string glyph, string heading, string? description, UIElement content)
    {
        if (content is StackPanel { Children.Count: > 0 } list && list.Children.All(child => child is RadioButton))
        {
            return ChoiceExpander(glyph, heading, description, [.. list.Children.Cast<RadioButton>()]);
        }
        if (content is ComboBox or ToggleSwitch or Button or TextBox or CheckBox)
        {
            return Card(glyph, heading, description, content);
        }
        return FormCard(glyph, heading, description, content);
    }

    // A group's one-line explanation, under its heading, in the secondary colour.
    private static TextBlock Description(string text) =>
        new() { Text = text, TextWrapping = TextWrapping.Wrap, Opacity = 0.7 };

    // A semibold heading inside a row that is not a card of its own.
    private static TextBlock Heading(string text) => new() { Text = text, FontWeight = FontWeights.SemiBold };

    // A section an account's page drew in its own layout, as a card; one already a card is left.
    private UIElement AsCard(UIElement section) =>
        section is SettingsCard or SettingsExpander or Border { Tag: CardTag } or StackPanel { Tag: SectionTag }
            ? section
            : Choice(section);

    // A row that opens a sub-page: the whole card is the target, drawn with a chevron.
    private static NavigationCard LinkCard(
        string glyph, string header, string? description, Action open, object? control = null)
    {
        var card = new NavigationCard(open) { Header = header, HeaderIcon = new FontIcon { Glyph = glyph } };
        if (description is not null)
        {
            card.Description = description;
        }
        if (control is not null)
        {
            card.Content = control;
        }
        return card;
    }
}
