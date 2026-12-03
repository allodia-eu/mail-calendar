// The contacts pane (docs/contacts-pane.md): drawn whole from the contacts snapshot's address books
// each time they change, keeping nothing between pulls. Choosing a row asks the core to narrow the
// list; the row the core then marks is the one drawn chosen. A heading opens and shuts its group
// through the core, which remembers it per account.

using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

/// <summary>Every account's address books, beside contacts.</summary>
public sealed partial class ContactsPane : UserControl
{
    // One choice among the rows, so selecting one by UI Automation clears the rest at once.
    private const string Group = "ContactsPaneBooks";
    private const string AllId = "ContactsPaneAll";

    private MailboxModel? _model;

    /// <summary>Initialises the control.</summary>
    public ContactsPane() => this.InitializeComponent();

    /// <summary>Binds the pane to the model, whose pulls it draws.</summary>
    internal void Init(MailboxModel model)
    {
        _model = model;
        model.AddressBooksChanged += Draw;
        // A group's heading carries its account's notice mark.
        model.NoticesChanged += Draw;
        Draw();
    }

    private void Draw()
    {
        if (_model is null)
        {
            return;
        }
        // A redraw replaces every row; the one that had keyboard focus gets it back. Before the
        // pane is in a window it has no XamlRoot, and nothing in it can hold focus.
        var focused = XamlRoot is { } root
            && FocusManager.GetFocusedElement(root) is FrameworkElement element && IsWithin(element)
            ? AutomationProperties.GetAutomationId(element)
            : null;
        Rows.Children.Clear();
        var chosen = _model.ChosenAddressBook;
        Rows.Children.Add(Choice(L10n.ContactsPaneAll(), "", L10n.ContactsPaneAll(), AllId, chosen is null, readOnly: false, indent: false, () => _model.ChooseAddressBook(null)));
        foreach (var group in _model.AddressBooks)
        {
            Rows.Children.Add(Heading(group));
            if (!group.Expanded)
            {
                continue;
            }
            foreach (var book in group.Books)
            {
                var name = ContactSections.BookName(book, L10n.ContactsAddressBook());
                Rows.Children.Add(Choice(
                    name,
                    "", // Dictionary: a closed book
                    L10n.A11yContactsPaneBook(name, group.Address),
                    $"ContactsPaneBook_{book.Account}_{book.Id}",
                    book.Selected,
                    readOnly: !book.CanWrite,
                    indent: true,
                    () => _model.ChooseAddressBook(book)));
            }
        }
        if (focused is not null
            && Rows.Children.OfType<Control>().FirstOrDefault(c => AutomationProperties.GetAutomationId(c) == focused) is { } again)
        {
            again.Focus(FocusState.Keyboard);
        }
    }

    private bool IsWithin(DependencyObject element)
    {
        for (var at = element; at is not null; at = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetParent(at))
        {
            if (ReferenceEquals(at, this))
            {
                return true;
            }
        }
        return false;
    }

    // An account's heading, drawn as the folder pane draws an account row: heavier, behind a
    // disclosure chevron, with the account's notice mark beneath (rule 3).
    private Button Heading(AddressBookGroup group)
    {
        var line = new Grid { ColumnSpacing = 8 };
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var chevron = new FontIcon
        {
            Glyph = group.Expanded ? "" : "", // ChevronDown / ChevronRight
            FontSize = 12,
            Style = (Style)Resources["PaneSecondaryIconStyle"],
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetAccessibilityView(chevron, AccessibilityView.Raw);
        line.Children.Add(chevron);
        var mark = _model?.MarkOf(group.Account);
        var address = new StackPanel { Padding = new Thickness(0, 4, 0, 4), VerticalAlignment = VerticalAlignment.Center };
        address.Children.Add(new TextBlock
        {
            Text = group.Address,
            FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
            TextTrimming = TextTrimming.CharacterEllipsis,
        });
        address.Children.Add(new AccountMarkLine { Mark = mark });
        Grid.SetColumn(address, 1);
        line.Children.Add(address);

        var heading = new Button
        {
            Style = (Style)Resources["PaneFlatButtonStyle"],
            MinHeight = 36,
            Margin = new Thickness(4, 2, 4, 2),
            Padding = new Thickness(12, 0, 12, 0),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            Content = line,
        };
        ToolTipService.SetToolTip(heading, group.Address);
        AutomationProperties.SetName(heading, group.Address);
        AutomationProperties.SetAutomationId(heading, $"ContactsPaneGroup_{group.Account}");
        AutomationProperties.SetItemStatus(heading, mark?.Detail ?? string.Empty);
        heading.Click += (_, _) => _model?.SetAddressBookGroupExpanded(group.Account, !group.Expanded);
        return heading;
    }

    // A row that narrows the list: its glyph, its name and, for a book that cannot be written, a
    // lock at the trailing edge (rule 4). No count.
    private RadioButton Choice(string title, string glyph, string label, string id, bool selected, bool readOnly, bool indent, Action choose)
    {
        var line = new Grid { ColumnSpacing = 12 };
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var icon = new FontIcon { Glyph = glyph, FontSize = 16, VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);
        line.Children.Add(icon);
        var name = new TextBlock
        {
            Text = title,
            TextTrimming = TextTrimming.CharacterEllipsis,
            VerticalAlignment = VerticalAlignment.Center,
        };
        Grid.SetColumn(name, 1);
        line.Children.Add(name);
        if (readOnly)
        {
            var locked = new FontIcon
            {
                Glyph = "", // Lock
                FontSize = 12,
                Style = (Style)Resources["PaneSecondaryIconStyle"],
                VerticalAlignment = VerticalAlignment.Center,
            };
            ToolTipService.SetToolTip(locked, L10n.ContactsPaneReadOnly());
            AutomationProperties.SetAccessibilityView(locked, AccessibilityView.Raw);
            Grid.SetColumn(locked, 2);
            line.Children.Add(locked);
        }

        var row = new RadioButton
        {
            Style = (Style)Resources["PaneChoiceStyle"],
            GroupName = Group,
            IsChecked = selected,
            Content = line,
        };
        if (indent)
        {
            // Under its heading, level with the address beside the chevron.
            row.Padding = new Thickness(32, 0, 12, 0);
        }
        ToolTipService.SetToolTip(row, title);
        AutomationProperties.SetName(row, label);
        AutomationProperties.SetAutomationId(row, id);
        if (readOnly)
        {
            AutomationProperties.SetHelpText(row, L10n.ContactsPaneReadOnly());
        }
        // On the change rather than the click: UI Automation's select, which is a screen reader's,
        // checks a radio button without clicking it. Wired after IsChecked is set, so drawing the
        // core's choice does not send it back.
        row.Checked += (_, _) => choose();
        return row;
    }
}
